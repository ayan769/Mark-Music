//! An expiring, explicitly paired HTTPS transfer of one portable backup.
#[cfg(any(target_os = "android", target_os = "windows"))]
use super::{ImportMode, ImportResult, build, restore};
use super::{files, library};
use axum::{
    body::{Body, Bytes, to_bytes},
    http::{Request, StatusCode, header},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use hyper::{body::Incoming, server::conn::http1, service::service_fn};
use hyper_util::rt::{TokioIo, TokioTimer};
use rustls::pki_types::PrivatePkcs8KeyDer;
use serde::{Deserialize, Serialize};
use std::{
    convert::Infallible,
    net::{Ipv4Addr, SocketAddr, SocketAddrV4},
    sync::{Arc, Mutex},
    time::Duration,
};
use subtle::ConstantTimeEq;
use tokio::{
    net::TcpListener,
    task::{JoinHandle, JoinSet, spawn_blocking},
    time::{Instant, timeout, timeout_at},
};
use tokio_rustls::TlsAcceptor;
use uuid::Uuid;

const HOST: &str = "mark-music-sync.local";
const PATH: &str = "/backup";
const PREFIX: &str = "mark-music-sync:3:";
const JSON_PREFIX: &str = "mark-music-sync:2:";
const LEGACY_PREFIX: &str = "mark-music-sync:1:";
const WINDOW: Duration = Duration::from_secs(300);
const TRANSFER: Duration = Duration::from_secs(60);
const MAX_PAYLOAD: usize = 4 + files::MAX_MANIFEST + files::MAX_BACKUP;
const MAX_DEVICES: usize = 2;

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Device {
    Car,
    Tv,
    Phone,
    Windows,
}

#[derive(Clone)]
struct Pairing {
    device: Device,
    addresses: Vec<Ipv4Addr>,
    port: u16,
    fingerprint: [u8; 32],
    token: Uuid,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct LegacyPairing {
    device: Device,
    addresses: Vec<Ipv4Addr>,
    port: u16,
    cert: String,
    token: Uuid,
}

fn local_address(ip: Ipv4Addr) -> bool {
    ip.is_private() || ip.is_link_local()
}

fn decode_pairing(code: &str) -> Result<Pairing, String> {
    let code = code.trim();
    let invalid = || "配对信息无效，请扫描接收设备上显示的二维码".to_string();
    if code.len() > 4096 {
        return Err(invalid());
    }
    let pairing = if let Some(encoded) = code.strip_prefix(PREFIX) {
        let data = URL_SAFE_NO_PAD.decode(encoded).map_err(|_| invalid())?;
        decode_compact_pairing(&data).ok_or_else(invalid)?
    } else {
        decode_legacy_pairing(code).ok_or_else(invalid)?
    };
    if !valid_route(&pairing) || pairing.token.is_nil() {
        return Err(invalid());
    }
    Ok(pairing)
}

fn valid_route(pairing: &Pairing) -> bool {
    pairing.port >= 1024
        && (1..=4).contains(&pairing.addresses.len())
        && pairing.addresses.iter().all(|ip| local_address(*ip))
}

fn decode_legacy_pairing(code: &str) -> Option<Pairing> {
    let old: LegacyPairing = if let Some(json) = code.strip_prefix(JSON_PREFIX) {
        serde_json::from_str(json).ok()?
    } else {
        let json = URL_SAFE_NO_PAD
            .decode(code.strip_prefix(LEGACY_PREFIX)?)
            .ok()?;
        serde_json::from_slice(&json).ok()?
    };
    if old.cert.is_empty() || old.cert.len() > 2048 {
        return None;
    }
    let der = URL_SAFE_NO_PAD.decode(old.cert).ok()?;
    reqwest::Certificate::from_der(&der).ok()?;
    Some(Pairing {
        device: old.device,
        addresses: old.addresses,
        port: old.port,
        fingerprint: tls::fingerprint(&der),
        token: old.token,
    })
}

fn decode_compact_pairing(data: &[u8]) -> Option<Pairing> {
    let (&device, rest) = data.split_first()?;
    let device = match device {
        0 => Device::Car,
        1 => Device::Tv,
        2 => Device::Phone,
        3 => Device::Windows,
        _ => return None,
    };
    let (port, rest) = rest.split_first_chunk::<2>()?;
    let (token, rest) = rest.split_first_chunk::<16>()?;
    let (fingerprint, rest) = rest.split_first_chunk::<32>()?;
    let (addresses, remainder) = rest.as_chunks::<4>();
    if !(1..=4).contains(&addresses.len()) || !remainder.is_empty() {
        return None;
    }
    Some(Pairing {
        device,
        addresses: addresses.iter().copied().map(Ipv4Addr::from).collect(),
        port: u16::from_be_bytes(*port),
        fingerprint: *fingerprint,
        token: Uuid::from_bytes(*token),
    })
}

fn encode_pairing(pairing: &Pairing) -> String {
    let mut data = Vec::with_capacity(51 + pairing.addresses.len() * 4);
    data.push(match pairing.device {
        Device::Car => 0,
        Device::Tv => 1,
        Device::Phone => 2,
        Device::Windows => 3,
    });
    data.extend_from_slice(&pairing.port.to_be_bytes());
    data.extend_from_slice(pairing.token.as_bytes());
    data.extend_from_slice(&pairing.fingerprint);
    for address in &pairing.addresses {
        data.extend_from_slice(&address.octets());
    }
    format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(data))
}

#[cfg(target_os = "android")]
fn addresses() -> Result<Vec<Ipv4Addr>, String> {
    use std::ffi::CStr;

    let mut interfaces = std::ptr::null_mut();
    // getifaddrs returns a linked list owned by the caller until freeifaddrs.
    if unsafe { libc::getifaddrs(&mut interfaces) } != 0 {
        return Err("无法读取车机或电视的网络地址".into());
    }
    let mut selected = Vec::new();
    let mut current = interfaces;
    while let Some(interface) = unsafe { current.as_ref() } {
        current = interface.ifa_next;
        let flags = interface.ifa_flags as libc::c_int;
        if flags & libc::IFF_UP == 0
            || flags & (libc::IFF_LOOPBACK | libc::IFF_POINTOPOINT) != 0
            || interface.ifa_addr.is_null()
            || interface.ifa_name.is_null()
            || unsafe { (*interface.ifa_addr).sa_family as libc::c_int } != libc::AF_INET
        {
            continue;
        }
        let name = unsafe { CStr::from_ptr(interface.ifa_name) }.to_string_lossy();
        if ["rmnet", "ccmni", "pdp", "tun", "v4-", "clat"]
            .iter()
            .any(|prefix| name.starts_with(prefix))
        {
            continue;
        }
        let address = unsafe { &*interface.ifa_addr.cast::<libc::sockaddr_in>() };
        let ip = Ipv4Addr::from(address.sin_addr.s_addr.to_ne_bytes());
        let preferred = ["wlan", "swlan", "eth", "ap", "mlan", "en", "br", "usb"]
            .iter()
            .any(|prefix| name.starts_with(prefix));
        if local_address(ip) && !selected.iter().any(|&(other, _)| other == ip) {
            selected.push((ip, if preferred { 0 } else { 1 }));
        }
    }
    unsafe { libc::freeifaddrs(interfaces) };
    selected.sort_by_key(|&(_, priority)| priority);
    let selected: Vec<_> = selected.into_iter().take(4).map(|(ip, _)| ip).collect();
    if selected.is_empty() {
        return Err("未找到局域网地址，请连接 Wi‑Fi、网线或手机热点后重试".into());
    }
    Ok(selected)
}

struct Received {
    manifest: files::Manifest,
    library: library::Library,
}

enum Inbox {
    Waiting,
    Received(Received),
    Used,
}

struct Session {
    id: Uuid,
    epoch: String,
    deadline: Instant,
    inbox: Arc<Mutex<Inbox>>,
    discovery: Arc<discovery::PairRequests>,
    listener: JoinHandle<()>,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.listener.abort();
    }
}

#[derive(Default)]
pub(crate) struct LanSync(Mutex<Option<Session>>);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReceivePairing {
    id: Uuid,
    code: String,
    discovery_code: String,
    port: u16,
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub(crate) enum ReceiveStatus {
    Waiting {
        request: Option<discovery::RequestDetails>,
    },
    Received {
        preview: files::Preview,
    },
}

#[derive(Serialize)]
pub(crate) struct PairedDevice {
    device: Device,
    address: Ipv4Addr,
}

#[derive(Serialize)]
pub(crate) struct Delivery {
    error: Option<String>,
}

async fn receive(
    request: Request<Incoming>,
    token: String,
    inbox: Arc<Mutex<Inbox>>,
) -> Result<(), StatusCode> {
    if request.method() != axum::http::Method::POST || request.uri().path() != PATH {
        return Err(StatusCode::NOT_FOUND);
    }
    if !request
        .headers()
        .get(header::AUTHORIZATION)
        .is_some_and(|value| bool::from(value.as_bytes().ct_eq(token.as_bytes())))
    {
        return Err(StatusCode::UNAUTHORIZED);
    }
    if !matches!(
        *inbox
            .lock()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?,
        Inbox::Waiting
    ) {
        return Err(StatusCode::CONFLICT);
    }
    let size = request
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok()?.parse::<usize>().ok())
        .filter(|size| (4..=MAX_PAYLOAD).contains(size))
        .ok_or(StatusCode::PAYLOAD_TOO_LARGE)?;
    let body = to_bytes(Body::new(request.into_body()), size)
        .await
        .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?;
    let received = spawn_blocking(move || parse_payload(&body))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
    let mut inbox = inbox
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if !matches!(*inbox, Inbox::Waiting) {
        return Err(StatusCode::CONFLICT);
    }
    *inbox = Inbox::Received(received);
    Ok(())
}

fn parse_payload(bytes: &[u8]) -> Result<Received, String> {
    let (size, payload) = bytes.split_first_chunk::<4>().ok_or("备份数据不完整")?;
    let size = u32::from_be_bytes(*size) as usize;
    if size > files::MAX_MANIFEST || size > payload.len() {
        return Err("备份清单大小无效".into());
    }
    let (manifest, backup) = payload.split_at(size);
    let (manifest, library) = files::parse(
        std::str::from_utf8(manifest).map_err(|_| "备份清单不是 UTF-8")?,
        std::str::from_utf8(backup).map_err(|_| "备份数据不是 UTF-8")?,
    )?;
    Ok(Received { manifest, library })
}

fn encode_payload(bundle: files::Bundle) -> Bytes {
    let mut body = Vec::with_capacity(4 + bundle.manifest_json.len() + bundle.backup_json.len());
    body.extend_from_slice(&(bundle.manifest_json.len() as u32).to_be_bytes());
    body.extend_from_slice(bundle.manifest_json.as_bytes());
    body.extend_from_slice(bundle.backup_json.as_bytes());
    body.into()
}

async fn listen(
    listener: TcpListener,
    acceptor: TlsAcceptor,
    token: Uuid,
    inbox: Arc<Mutex<Inbox>>,
    discovery: Arc<discovery::PairRequests>,
    deadline: Instant,
) {
    let token = format!("Bearer {token}");
    let mut connections = JoinSet::new();
    let _ = timeout_at(deadline, async {
        loop {
            tokio::select! {
                _ = connections.join_next(), if !connections.is_empty() => {}
                connection = listener.accept(), if connections.len() < 8 => {
                    let Ok((stream, peer)) = connection else { break };
                    if !matches!(peer.ip(), std::net::IpAddr::V4(ip) if local_address(ip) || cfg!(test) && ip.is_loopback()) {
                        continue;
                    }
                    let acceptor = acceptor.clone();
                    let token = token.clone();
                    let inbox = inbox.clone();
                    let discovery = discovery.clone();
                    connections.spawn(async move {
                        let _ = timeout(TRANSFER, async {
                            let Ok(Ok(stream)) = timeout(Duration::from_secs(5), acceptor.accept(stream)).await else {
                                return;
                            };
                            let service = service_fn(move |request| {
                                let token = token.clone();
                                let inbox = inbox.clone();
                                let discovery = discovery.clone();
                                async move {
                                    if matches!(request.uri().path(), discovery::PATH | discovery::CHALLENGE_PATH) {
                                        let waiting = inbox.lock().is_ok_and(|inbox| matches!(*inbox, Inbox::Waiting));
                                        if !waiting {
                                            let mut response = axum::http::Response::new(Body::empty());
                                            *response.status_mut() = StatusCode::CONFLICT;
                                            return Ok(response);
                                        }
                                        return Ok::<_, Infallible>(discovery.handle(request).await);
                                    }
                                    let status = receive(request, token, inbox).await.err().unwrap_or(StatusCode::ACCEPTED);
                                    Ok::<_, Infallible>(axum::http::Response::builder().status(status).body(Body::empty()).expect("valid response"))
                                }
                            });
                            let _ = http1::Builder::new()
                                .keep_alive(false)
                                .max_headers(24)
                                .max_buf_size(8192)
                                .timer(TokioTimer::new())
                                .header_read_timeout(Duration::from_secs(5))
                                .serve_connection(TokioIo::new(stream), service).await;
                        }).await;
                    });
                }
            }
        }
    }).await;
    if let Ok(mut inbox) = inbox.lock() {
        *inbox = Inbox::Used;
    }
}

async fn open_session(
    device: Device,
    addresses: Vec<Ipv4Addr>,
    epoch: String,
) -> Result<(Session, ReceivePairing), String> {
    let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0))
        .await
        .map_err(|_| "无法开启局域网接收，请检查网络")?;
    let port = listener
        .local_addr()
        .map_err(|_| "无法读取接收端口")?
        .port();
    let identity = rcgen::generate_simple_self_signed(vec![HOST.to_string()])
        .map_err(|_| "无法创建临时配对证书")?;
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|_| "无法初始化局域网加密")?
    .with_no_client_auth()
    .with_single_cert(
        vec![identity.cert.der().clone()],
        PrivatePkcs8KeyDer::from(identity.signing_key.serialize_der()).into(),
    )
    .map_err(|_| "无法加载临时配对证书")?;
    let pairing = Pairing {
        device,
        addresses,
        port,
        fingerprint: tls::fingerprint(identity.cert.der()),
        token: Uuid::new_v4(),
    };
    let id = Uuid::new_v4();
    let inbox = Arc::new(Mutex::new(Inbox::Waiting));
    let code = encode_pairing(&pairing);
    let discovery = Arc::new(discovery::PairRequests::new(
        pairing.fingerprint,
        code.clone(),
    ));
    let deadline = Instant::now() + WINDOW;
    let listener = tokio::spawn(listen(
        listener,
        TlsAcceptor::from(Arc::new(config)),
        pairing.token,
        inbox.clone(),
        discovery.clone(),
        deadline,
    ));
    Ok((
        Session {
            id,
            epoch,
            deadline,
            inbox,
            discovery,
            listener,
        },
        ReceivePairing {
            id,
            code,
            discovery_code: discovery::encode_offer(&pairing),
            port,
        },
    ))
}

async fn upload(pairing: Pairing, body: Bytes) -> Result<(), String> {
    let tls = tls::client_config(pairing.fingerprint)?;
    let url = format!("https://{HOST}:{}{PATH}", pairing.port);
    let mut last_error = "连不上接收设备，请确认两端在同一 Wi‑Fi 或手机热点下";
    for ip in pairing.addresses {
        let client = local_client(tls.clone(), ip, pairing.port)?;
        match client
            .post(&url)
            .bearer_auth(pairing.token)
            .body(body.clone())
            .send()
            .await
        {
            Ok(response) => {
                return match response.status() {
                    StatusCode::ACCEPTED => Ok(()),
                    StatusCode::CONFLICT => {
                        Err("该设备已收到资料，请在设备上确认导入或重新配对".into())
                    }
                    StatusCode::UNAUTHORIZED => Err("配对已失效，请重新扫码".into()),
                    StatusCode::UNPROCESSABLE_ENTITY => Err("接收端无法读取这份备份".into()),
                    _ => Err("接收端拒绝了这次同步，请重新配对后重试".into()),
                };
            }
            Err(error) if tls::fingerprint_mismatch(&error) => {
                last_error = "接收设备的证书与配对码不一致，请在设备上重新开启接收并扫码";
            }
            Err(error) if error.is_connect() => {}
            Err(_) => {
                last_error = "传输中断，请检查接收端是否已收到资料，再重新配对";
                break;
            }
        }
    }
    Err(last_error.into())
}

fn local_client(
    tls: rustls::ClientConfig,
    ip: Ipv4Addr,
    port: u16,
) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .http1_only()
        .use_preconfigured_tls(tls)
        .resolve(HOST, SocketAddr::V4(SocketAddrV4::new(ip, port)))
        .connect_timeout(Duration::from_secs(3))
        .timeout(TRANSFER)
        .build()
        .map_err(|_| "无法初始化局域网连接".into())
}

mod discovery;
mod tls;

#[cfg(any(target_os = "android", target_os = "windows"))]
pub use commands::*;
#[cfg(any(target_os = "android", target_os = "windows"))]
mod commands;

#[cfg(target_os = "windows")]
mod windows_discovery;
#[cfg(target_os = "windows")]
pub(crate) use windows_discovery::*;
#[cfg(target_os = "windows")]
use windows_discovery::addresses;

#[cfg(test)]
mod tests;
