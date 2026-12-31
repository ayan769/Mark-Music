package app.bilimusic.player

import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import app.tauri.plugin.JSObject
import org.json.JSONArray

private const val SERVICE_TYPE = "_markmusic._tcp."
private const val RECEIVER_PREFIX = "mark-music-receiver:2:"
private const val MAX_DEVICES = 24
private const val RECEIVE_WINDOW_MS = 300_000L

// All state transitions run on the main thread, including the older NSD callbacks.
@Suppress("DEPRECATION")
internal class LanDiscovery(private val context: Context) {
    private val nsd = requireNotNull(context.getSystemService(NsdManager::class.java))
    private val main = Handler(Looper.getMainLooper())
    private var active: Session? = null
    private var resolving = false

    private class Session(val id: String) {
        var error: String? = null
        var browser: NsdManager.DiscoveryListener? = null
        var browsing = false
        var registration: NsdManager.RegistrationListener? = null
        var registered = false
        var expiry: Runnable? = null
        val found = mutableSetOf<String>()
        val pending = ArrayDeque<NsdServiceInfo>()
        val devices = linkedMapOf<String, JSObject>()
    }

    fun name(): String =
        runCatching { Settings.Global.getString(context.contentResolver, "device_name") }
            .getOrNull()?.trim()?.takeIf { it.isNotEmpty() }?.take(48)
            ?: Build.MODEL.trim().takeIf { it.isNotEmpty() }?.take(48)
            ?: "Mark Music"

    fun stop(id: String) {
        val session = active?.takeIf { it.id == id } ?: return
        active = null
        session.expiry?.let(main::removeCallbacks)
        if (session.browsing) session.browser?.let { runCatching { nsd.stopServiceDiscovery(it) } }
        if (session.registered) session.registration?.let { runCatching { nsd.unregisterService(it) } }
    }

    fun snapshot(id: String): JSObject {
        val session = active?.takeIf { it.id == id }
            ?: return JSObject().put("status", "stopped").put("devices", JSONArray())
        val status = when {
            session.error != null -> "error"
            session.browsing || session.registered -> "active"
            else -> "starting"
        }
        return JSObject()
            .put("status", status)
            .put("devices", JSONArray(session.devices.values.toList()))
            .put("error", session.error)
    }

    private fun session(id: String): Session {
        require(id.isNotBlank() && id.length <= 64)
        active?.let { stop(it.id) }
        return Session(id).also { active = it }
    }

    fun advertise(id: String, port: Int, offer: String) {
        require(port in 1024..65535 && offer.startsWith(RECEIVER_PREFIX) && offer.length <= 160)
        val session = session(id)
        val info = NsdServiceInfo().apply {
            serviceName = "MarkMusic-" + id.take(12)
            serviceType = SERVICE_TYPE
            this.port = port
            setAttribute("offer", offer)
            setAttribute("name", name())
        }
        val listener = object : NsdManager.RegistrationListener {
            override fun onServiceRegistered(info: NsdServiceInfo) {
                main.post {
                    if (active === session) session.registered = true
                    else runCatching { nsd.unregisterService(this) }
                }
            }
            override fun onRegistrationFailed(info: NsdServiceInfo, code: Int) {
                main.post { if (active === session) session.error = "无法发布设备，请使用二维码配对" }
            }
            override fun onServiceUnregistered(info: NsdServiceInfo) = Unit
            override fun onUnregistrationFailed(info: NsdServiceInfo, code: Int) = Unit
        }
        session.registration = listener
        session.expiry = Runnable { stop(id) }.also { main.postDelayed(it, RECEIVE_WINDOW_MS) }
        runCatching { nsd.registerService(info, NsdManager.PROTOCOL_DNS_SD, listener) }
            .onFailure { session.error = "无法发布设备，请使用二维码配对" }
    }

    fun browse(id: String) {
        val session = session(id)
        val listener = object : NsdManager.DiscoveryListener {
            override fun onDiscoveryStarted(type: String) {
                main.post {
                    if (active === session) session.browsing = true
                    else runCatching { nsd.stopServiceDiscovery(this) }
                }
            }
            override fun onStartDiscoveryFailed(type: String, code: Int) {
                main.post { if (active === session) session.error = "无法搜索设备，请使用二维码配对" }
            }
            override fun onServiceFound(info: NsdServiceInfo) {
                main.post {
                    if (active === session && session.found.size < MAX_DEVICES && session.found.add(info.serviceName)) {
                        session.pending.add(info)
                        resolveNext(session)
                    }
                }
            }
            override fun onServiceLost(info: NsdServiceInfo) {
                main.post {
                    session.found.remove(info.serviceName)
                    session.pending.removeAll { it.serviceName == info.serviceName }
                    session.devices.remove(info.serviceName)
                }
            }
            override fun onDiscoveryStopped(type: String) {
                main.post { session.browsing = false }
            }
            override fun onStopDiscoveryFailed(type: String, code: Int) = Unit
        }
        session.browser = listener
        runCatching { nsd.discoverServices(SERVICE_TYPE, NsdManager.PROTOCOL_DNS_SD, listener) }
            .onFailure { session.error = "无法搜索设备，请使用二维码配对" }
    }

    private fun resolveNext(session: Session) {
        if (active !== session || resolving) return
        val service = session.pending.removeFirstOrNull() ?: return
        resolving = true
        fun done(info: NsdServiceInfo?) {
            resolving = false
            val key = service.serviceName
            if (info != null && active === session && key in session.found) {
                val offer = info.attributes["offer"]?.decodeToString()
                val name = info.attributes["name"]?.decodeToString()?.trim()?.take(48)
                if (offer != null && offer.length <= 160 && offer.startsWith(RECEIVER_PREFIX)) {
                    session.devices[key] = JSObject().put("id", key).put("offer", offer)
                        .put("name", name?.takeIf { it.isNotEmpty() } ?: "Mark Music")
                }
            }
            active?.let(::resolveNext)
        }
        runCatching {
            nsd.resolveService(service, object : NsdManager.ResolveListener {
                override fun onServiceResolved(info: NsdServiceInfo) { main.post { done(info) } }
                override fun onResolveFailed(info: NsdServiceInfo, code: Int) { main.post { done(null) } }
            })
        }.onFailure { done(null) }
    }
}
