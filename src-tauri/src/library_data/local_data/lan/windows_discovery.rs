use super::{Device, Instant, LanSync, discovery, local_address};
use mdns_sd::{DaemonEvent, Receiver, ResolvedService, ServiceDaemon, ServiceEvent, ServiceInfo};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    net::{IpAddr, Ipv4Addr},
    sync::Mutex,
    time::Duration,
};
use tauri::{AppHandle, Manager, State, async_runtime};
use uuid::Uuid;

const SERVICE_TYPE: &str = "_markmusic._tcp.local.";
const MAX_DEVICES: usize = 24;
const BROWSE_ERROR: &str = "无法搜索设备，请使用二维码配对";
const ADVERTISE_ERROR: &str = "无法发布设备，请使用二维码配对";

#[derive(Default)]
pub(crate) struct WindowsDiscovery(Mutex<Option<DiscoverySession>>);

struct DiscoverySession {
    id: String,
    daemon: ServiceDaemon,
    mode: Mode,
}

enum Mode {
    Browse {
        events: Receiver<ServiceEvent>,
        devices: BTreeMap<String, NearbyDevice>,
    },
    Advertise {
        fullname: String,
        events: Receiver<DaemonEvent>,
        started: Instant,
        announced: bool,
        expiry: async_runtime::JoinHandle<()>,
    },
}

impl Drop for DiscoverySession {
    fn drop(&mut self) {
        match &self.mode {
            Mode::Browse { .. } => {
                let _ = self.daemon.stop_browse(SERVICE_TYPE);
            }
            Mode::Advertise {
                fullname, expiry, ..
            } => {
                expiry.abort();
                let _ = self.daemon.unregister(fullname);
            }
        }
        let _ = self.daemon.shutdown();
    }
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase")]
pub(crate) enum DiscoveryRequest {
    Name,
    Browse { id: String },
    Advertise { id: Uuid, port: u16, offer: String },
    Poll { id: String },
    Stop { id: String },
}

#[derive(Clone, Serialize)]
struct NearbyDevice {
    id: String,
    name: String,
    offer: String,
}

#[derive(Serialize)]
pub(crate) struct Snapshot {
    status: &'static str,
    devices: Vec<NearbyDevice>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<&'static str>,
}

impl Snapshot {
    fn empty(status: &'static str) -> Self {
        Self {
            status,
            devices: vec![],
            error: None,
        }
    }

    fn failed(error: &'static str) -> Self {
        Self {
            error: Some(error),
            ..Self::empty("error")
        }
    }
}

#[derive(Serialize)]
#[serde(untagged)]
pub(crate) enum DiscoveryReply {
    Name { name: String },
    Status(Snapshot),
}

fn computer_name() -> String {
    let name = std::env::var("COMPUTERNAME").unwrap_or_default();
    discovery::device_name(if name.trim().is_empty() {
        "Windows 电脑"
    } else {
        &name
    })
}

pub(super) fn addresses() -> Result<Vec<Ipv4Addr>, String> {
    let interfaces = if_addrs::get_if_addrs().map_err(|_| "无法读取电脑的网络地址")?;
    let mut addresses = Vec::new();
    for interface in interfaces {
        if let IpAddr::V4(ip) = interface.ip()
            && interface.is_oper_up()
            && !interface.is_p2p()
            && local_address(ip)
            && !addresses.contains(&ip)
        {
            addresses.push(ip);
        }
    }
    addresses.sort_by_key(Ipv4Addr::is_link_local);
    addresses.truncate(4);
    if addresses.is_empty() {
        return Err("未找到局域网地址，请连接 Wi‑Fi、网线或手机热点后重试".into());
    }
    Ok(addresses)
}

fn advertised_service(id: Uuid, port: u16, offer: &str) -> Result<ServiceInfo, String> {
    let pairing = discovery::decode_offer(offer)?;
    if pairing.device != Device::Windows || pairing.port != port {
        return Err(ADVERTISE_ERROR.into());
    }
    let id = id.simple().to_string();
    let ips: Vec<_> = pairing.addresses.into_iter().map(IpAddr::V4).collect();
    let mut service = ServiceInfo::new(
        SERVICE_TYPE,
        &format!("MarkMusic-{}", &id[..12]),
        &format!("markmusic-{id}.local."),
        ips.as_slice(),
        port,
        [("name", computer_name().as_str()), ("offer", offer)].as_slice(),
    )
    .map_err(|_| ADVERTISE_ERROR)?;
    // A crashed app or disconnected adapter cannot send a goodbye announcement.
    service.set_other_ttl(30).map_err(|_| ADVERTISE_ERROR)?;
    service.set_host_ttl(30).map_err(|_| ADVERTISE_ERROR)?;
    Ok(service)
}

fn nearby_service(service: &ResolvedService) -> Option<NearbyDevice> {
    let offer = service.get_property_val_str("offer")?;
    if discovery::decode_offer(offer).ok()?.port != service.get_port() {
        return None;
    }
    Some(NearbyDevice {
        id: service.get_fullname().to_ascii_lowercase(),
        name: discovery::device_name(service.get_property_val_str("name").unwrap_or_default()),
        offer: offer.into(),
    })
}

impl DiscoverySession {
    fn snapshot(&mut self) -> Snapshot {
        match &mut self.mode {
            Mode::Browse { events, devices } => {
                for event in events.drain() {
                    match event {
                        ServiceEvent::ServiceResolved(service) => {
                            if let Some(device) = nearby_service(&service)
                                && (devices.len() < MAX_DEVICES || devices.contains_key(&device.id))
                            {
                                devices.insert(device.id.clone(), device);
                            }
                        }
                        ServiceEvent::ServiceRemoved(_, id) => {
                            devices.remove(&id.to_ascii_lowercase());
                        }
                        _ => {}
                    }
                }
                if events.is_disconnected() {
                    return Snapshot::failed(BROWSE_ERROR);
                }
                Snapshot {
                    devices: devices.values().cloned().collect(),
                    ..Snapshot::empty("active")
                }
            }
            Mode::Advertise {
                events,
                started,
                announced,
                ..
            } => {
                *announced |= events
                    .drain()
                    .any(|event| matches!(event, DaemonEvent::Announce(..)));
                if events.is_disconnected()
                    || (!*announced && started.elapsed() > Duration::from_secs(5))
                {
                    Snapshot::failed(ADVERTISE_ERROR)
                } else if *announced {
                    Snapshot::empty("active")
                } else {
                    Snapshot::empty("starting")
                }
            }
        }
    }
}

fn start_discovery<T>(
    error: &'static str,
    start: impl FnOnce(&ServiceDaemon) -> mdns_sd::Result<T>,
) -> Result<(ServiceDaemon, T), String> {
    let daemon = ServiceDaemon::new().map_err(|_| error)?;
    match start(&daemon) {
        Ok(value) => Ok((daemon, value)),
        Err(_) => {
            let _ = daemon.shutdown();
            Err(error.into())
        }
    }
}

fn stop_matching(slot: &mut Option<DiscoverySession>, id: &str) {
    if slot.as_ref().is_some_and(|session| session.id == id) {
        slot.take();
    }
}

#[tauri::command]
pub(crate) fn lan_sync_discovery(
    app: AppHandle,
    state: State<'_, WindowsDiscovery>,
    receiver: State<'_, LanSync>,
    request: DiscoveryRequest,
) -> Result<DiscoveryReply, String> {
    let mut slot = state.0.lock().map_err(|_| "无法读取设备发现状态")?;
    let snapshot = match request {
        DiscoveryRequest::Name => {
            return Ok(DiscoveryReply::Name {
                name: computer_name(),
            });
        }
        DiscoveryRequest::Browse { id } => {
            if id.is_empty() || id.len() > 64 {
                return Err(BROWSE_ERROR.into());
            }
            slot.take();
            let (daemon, events) =
                start_discovery(BROWSE_ERROR, |daemon| daemon.browse(SERVICE_TYPE))?;
            *slot = Some(DiscoverySession {
                id,
                daemon,
                mode: Mode::Browse {
                    events,
                    devices: BTreeMap::new(),
                },
            });
            Snapshot::empty("starting")
        }
        DiscoveryRequest::Advertise { id, port, offer } => {
            let receiver = receiver.0.lock().map_err(|_| ADVERTISE_ERROR)?;
            let deadline = receiver
                .as_ref()
                .filter(|session| session.id == id && session.deadline > Instant::now())
                .map(|session| session.deadline)
                .ok_or(ADVERTISE_ERROR)?;
            let service = advertised_service(id, port, &offer)?;
            let fullname = service.get_fullname().to_owned();
            let id = id.to_string();
            if let Some(session) = slot.as_mut().filter(|session| session.id == id) {
                return Ok(DiscoveryReply::Status(session.snapshot()));
            }
            slot.take();
            let (daemon, events) = start_discovery(ADVERTISE_ERROR, |daemon| {
                let events = daemon.monitor()?;
                daemon.register(service)?;
                Ok(events)
            })?;
            let expiry_id = id.clone();
            let expiry = async_runtime::spawn(async move {
                tokio::time::sleep_until(deadline).await;
                let discovery = app.state::<WindowsDiscovery>();
                if let Ok(mut slot) = discovery.0.lock() {
                    stop_matching(&mut slot, &expiry_id);
                }
            });
            *slot = Some(DiscoverySession {
                id,
                daemon,
                mode: Mode::Advertise {
                    fullname,
                    events,
                    started: Instant::now(),
                    announced: false,
                    expiry,
                },
            });
            Snapshot::empty("starting")
        }
        DiscoveryRequest::Poll { id } => slot
            .as_mut()
            .filter(|session| session.id == id)
            .map_or_else(|| Snapshot::empty("stopped"), DiscoverySession::snapshot),
        DiscoveryRequest::Stop { id } => {
            stop_matching(&mut slot, &id);
            Snapshot::empty("stopped")
        }
    };
    Ok(DiscoveryReply::Status(snapshot))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library_data::local_data::lan::{Pairing, encode_pairing};

    #[test]
    fn windows_advertisement_uses_android_fields_without_the_backup_token() {
        let pairing = Pairing {
            device: Device::Windows,
            addresses: vec![Ipv4Addr::new(192, 168, 1, 3)],
            port: 5050,
            fingerprint: [42; 32],
            token: Uuid::new_v4(),
        };
        let offer = discovery::encode_offer(&pairing);
        let id = Uuid::new_v4();
        let service = advertised_service(id, pairing.port, &offer).unwrap();
        assert!(service.get_fullname().ends_with("._markmusic._tcp.local."));
        assert_eq!(service.get_property_val_str("offer"), Some(offer.as_str()));
        assert_eq!(
            service.get_property_val_str("name"),
            Some(computer_name().as_str())
        );
        let public = discovery::decode_offer(&offer).unwrap();
        assert!(public.device == Device::Windows && public.token.is_nil());
        assert_eq!(public.addresses, pairing.addresses);
        assert!(advertised_service(id, pairing.port, &encode_pairing(&pairing)).is_err());
        assert!(advertised_service(id, pairing.port + 1, &offer).is_err());
    }
}
