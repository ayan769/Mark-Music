use super::*;
use axum::http::{Method, Response};
use ring::rand::{SecureRandom, SystemRandom};
use tokio::sync::oneshot;

pub(super) const PATH: &str = "/pair";
pub(super) const CHALLENGE_PATH: &str = "/pair/challenge";
const OFFER_PREFIX: &str = "mark-music-receiver:2:";
const CHALLENGE_WINDOW: Duration = Duration::from_secs(7);
const APPROVAL_WINDOW: Duration = Duration::from_secs(30);
const MAX_ATTEMPTS: u8 = 5;
const MAX_NAME: usize = 48;
const MAX_REQUEST: usize = 512;
const MAX_CODE: usize = 256;

pub(super) fn encode_offer(pairing: &Pairing) -> String {
    let public = Pairing {
        token: Uuid::nil(),
        ..pairing.clone()
    };
    encode_pairing(&public).replacen(PREFIX, OFFER_PREFIX, 1)
}

pub(super) fn decode_offer(code: &str) -> Result<Pairing, String> {
    let invalid = || "发现的设备信息无效，请重新搜索或使用二维码".to_string();
    if code.len() > MAX_CODE {
        return Err(invalid());
    }
    let encoded = code.strip_prefix(OFFER_PREFIX).ok_or_else(invalid)?;
    let data = URL_SAFE_NO_PAD.decode(encoded).map_err(|_| invalid())?;
    let pairing = decode_compact_pairing(&data).ok_or_else(invalid)?;
    if !valid_route(&pairing) || !pairing.token.is_nil() {
        return Err(invalid());
    }
    Ok(pairing)
}

fn random_nonce() -> Result<[u8; 16], ring::error::Unspecified> {
    let mut nonce = [0; 16];
    SystemRandom::new().fill(&mut nonce)?;
    Ok(nonce)
}

fn commitment(fingerprint: &[u8; 32], nonce: &[u8; 16]) -> [u8; 32] {
    let mut hash = ring::digest::Context::new(&ring::digest::SHA256);
    hash.update(b"Mark Music LAN commitment v1");
    hash.update(fingerprint);
    hash.update(nonce);
    hash.finish().as_ref().try_into().expect("SHA-256 digest")
}

fn verification(fingerprint: &[u8; 32], sender: &[u8; 16], receiver: &[u8; 16]) -> String {
    let mut hash = ring::digest::Context::new(&ring::digest::SHA256);
    hash.update(b"Mark Music LAN verification v1");
    hash.update(fingerprint);
    hash.update(sender);
    hash.update(receiver);
    let digest = hash.finish();
    let value = u64::from_be_bytes(digest.as_ref()[..8].try_into().expect("SHA-256 prefix"));
    format!("{:06}", value % 1_000_000)
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RequestDetails {
    id: Uuid,
    device_name: String,
    verification: String,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StartRequest {
    device_name: String,
    commitment: [u8; 32],
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Challenge {
    id: Uuid,
    nonce: [u8; 16],
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PairProof {
    id: Uuid,
    nonce: [u8; 16],
}

struct PendingChallenge {
    challenge: Challenge,
    request: StartRequest,
    expires: Instant,
}

struct PendingRequest {
    details: RequestDetails,
    expires: Instant,
    reply: oneshot::Sender<bool>,
}

#[derive(Default)]
struct PairingState {
    attempts: u8,
    challenge: Option<PendingChallenge>,
    request: Option<PendingRequest>,
}

pub(super) struct PairRequests {
    state: Mutex<PairingState>,
    fingerprint: [u8; 32],
    code: String,
}

pub(super) fn device_name(name: &str) -> String {
    let name: String = name
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME)
        .collect();
    if name.is_empty() {
        "Mark Music 设备".into()
    } else {
        name
    }
}

impl PairRequests {
    pub(super) fn new(fingerprint: [u8; 32], code: String) -> Self {
        Self {
            state: Mutex::new(PairingState::default()),
            fingerprint,
            code,
        }
    }

    pub(super) fn pending(&self) -> Option<RequestDetails> {
        self.state
            .lock()
            .ok()?
            .request
            .as_ref()
            .filter(|request| Instant::now() < request.expires && !request.reply.is_closed())
            .map(|request| request.details.clone())
    }

    pub(super) fn answer(&self, id: Uuid, accept: bool) -> Result<(), String> {
        let expired = || "连接请求已失效，请在发送设备上重新选择".to_string();
        let mut state = self.state.lock().map_err(|_| expired())?;
        if !state
            .request
            .as_ref()
            .is_some_and(|request| request.details.id == id && Instant::now() < request.expires)
        {
            return Err(expired());
        }
        state
            .request
            .take()
            .ok_or_else(expired)?
            .reply
            .send(accept)
            .map_err(|_| expired())
    }

    pub(super) async fn handle(&self, request: Request<Incoming>) -> Response<Body> {
        let (status, body) = match self.respond(request).await {
            Ok(body) => (StatusCode::OK, body),
            Err(status) => (status, Body::empty()),
        };
        let mut response = Response::new(body);
        *response.status_mut() = status;
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            axum::http::HeaderValue::from_static("no-store"),
        );
        response
    }

    async fn respond(&self, request: Request<Incoming>) -> Result<Body, StatusCode> {
        if request.method() != Method::POST {
            return Err(StatusCode::METHOD_NOT_ALLOWED);
        }
        let start = request.uri().path() == CHALLENGE_PATH;
        let body = to_bytes(Body::new(request.into_body()), MAX_REQUEST)
            .await
            .map_err(|_| StatusCode::BAD_REQUEST)?;
        if start {
            let request = serde_json::from_slice(&body).map_err(|_| StatusCode::BAD_REQUEST)?;
            let challenge = self.begin(request)?;
            let json =
                serde_json::to_vec(&challenge).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            Ok(Body::from(json))
        } else {
            let proof = serde_json::from_slice(&body).map_err(|_| StatusCode::BAD_REQUEST)?;
            self.authorize(proof).await?;
            Ok(Body::from(self.code.clone()))
        }
    }

    fn begin(&self, request: StartRequest) -> Result<Challenge, StatusCode> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let now = Instant::now();
        if state
            .challenge
            .as_ref()
            .is_some_and(|item| now < item.expires)
            || state
                .request
                .as_ref()
                .is_some_and(|item| now < item.expires && !item.reply.is_closed())
        {
            return Err(StatusCode::CONFLICT);
        }
        // A short comparison code permits only a bounded number of fresh exchanges.
        if state.attempts >= MAX_ATTEMPTS {
            return Err(StatusCode::TOO_MANY_REQUESTS);
        }
        let nonce = random_nonce().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let id = Uuid::new_v4();
        state.attempts += 1;
        state.challenge = Some(PendingChallenge {
            challenge: Challenge { id, nonce },
            request,
            expires: now + CHALLENGE_WINDOW,
        });
        Ok(Challenge { id, nonce })
    }

    async fn authorize(&self, proof: PairProof) -> Result<(), StatusCode> {
        let (reply, answer) = oneshot::channel();
        let expires = Instant::now() + APPROVAL_WINDOW;
        {
            let mut state = self
                .state
                .lock()
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            if !state
                .challenge
                .as_ref()
                .is_some_and(|item| proof.id == item.challenge.id && Instant::now() < item.expires)
            {
                return Err(StatusCode::REQUEST_TIMEOUT);
            }
            let item = state.challenge.take().ok_or(StatusCode::REQUEST_TIMEOUT)?;
            let digest = commitment(&self.fingerprint, &proof.nonce);
            if !bool::from(digest.ct_eq(&item.request.commitment)) {
                return Err(StatusCode::BAD_REQUEST);
            }
            state.request = Some(PendingRequest {
                details: RequestDetails {
                    id: proof.id,
                    device_name: device_name(&item.request.device_name),
                    verification: verification(
                        &self.fingerprint,
                        &proof.nonce,
                        &item.challenge.nonce,
                    ),
                },
                expires,
                reply,
            });
        }
        let status = timeout_at(expires, answer).await;
        if let Ok(mut state) = self.state.lock()
            && state
                .request
                .as_ref()
                .is_some_and(|request| request.details.id == proof.id)
        {
            state.request.take();
        }
        match status {
            Ok(Ok(true)) => Ok(()),
            Ok(Ok(false)) => Err(StatusCode::FORBIDDEN),
            _ => Err(StatusCode::REQUEST_TIMEOUT),
        }
    }
}

fn check_status(status: StatusCode) -> Result<(), String> {
    match status {
        StatusCode::OK => Ok(()),
        StatusCode::FORBIDDEN => Err("接收设备拒绝了连接".into()),
        StatusCode::CONFLICT => Err("接收设备正在处理另一条请求，请稍后重试".into()),
        StatusCode::REQUEST_TIMEOUT => Err("连接请求已过期，请重试".into()),
        StatusCode::TOO_MANY_REQUESTS => {
            Err("本次接收的连接次数已用完，请重新开启接收或扫描二维码".into())
        }
        _ => Err("接收设备无法处理连接请求，请使用二维码".into()),
    }
}

async fn read_reply(mut response: reqwest::Response) -> Result<Vec<u8>, String> {
    check_status(response.status())?;
    let invalid = || "接收设备返回的配对信息无效".to_string();
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| invalid())? {
        if chunk.len() > MAX_CODE - body.len() {
            return Err(invalid());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

pub(super) async fn request_code(
    offer: Pairing,
    name: &str,
    on_verification: impl FnOnce(String) -> Result<(), String>,
) -> Result<String, String> {
    let tls = tls::client_config(offer.fingerprint)?;
    let origin = format!("https://{HOST}:{}", offer.port);
    let sender = random_nonce().map_err(|_| "无法生成连接验证码")?;
    let request = StartRequest {
        device_name: device_name(name),
        commitment: commitment(&offer.fingerprint, &sender),
    };
    let mut last_error = "连接不到接收设备，请检查 Wi‑Fi 或使用二维码";
    for address in offer.addresses.iter().copied() {
        let client = local_client(tls.clone(), address, offer.port)?;
        let response = match client
            .post(format!("{origin}{CHALLENGE_PATH}"))
            .json(&request)
            .timeout(CHALLENGE_WINDOW)
            .send()
            .await
        {
            Ok(response) => response,
            Err(error) if tls::fingerprint_mismatch(&error) => {
                last_error = "设备身份已变化，请重新打开接收页";
                continue;
            }
            Err(error) if error.is_connect() => continue,
            Err(_) => return Err("连接请求中断，请重试".into()),
        };
        let challenge: Challenge = serde_json::from_slice(&read_reply(response).await?)
            .map_err(|_| "接收设备返回的连接验证码无效")?;
        on_verification(verification(&offer.fingerprint, &sender, &challenge.nonce))?;
        let proof = PairProof {
            id: challenge.id,
            nonce: sender,
        };
        let response = client
            .post(format!("{origin}{PATH}"))
            .json(&proof)
            .timeout(APPROVAL_WINDOW + Duration::from_secs(5))
            .send()
            .await
            .map_err(|_| "连接请求中断，请重试")?;
        let code = String::from_utf8(read_reply(response).await?)
            .map_err(|_| "接收设备返回的配对信息无效")?;
        let pairing = decode_pairing(&code)?;
        if pairing.fingerprint != offer.fingerprint
            || pairing.port != offer.port
            || pairing.device != offer.device
            || pairing.addresses != offer.addresses
        {
            return Err("接收设备返回的配对信息无效".into());
        }
        return Ok(code);
    }
    Err(last_error.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn both_devices_compare_six_digits_before_approving_discovery() {
        let (session, info) = open_session(
            Device::Phone,
            vec![Ipv4Addr::new(192, 168, 1, 3)],
            String::new(),
        )
        .await
        .unwrap();
        let offer = decode_offer(&info.discovery_code).unwrap();
        assert!(offer.token.is_nil());
        assert!(decode_pairing(&info.discovery_code).is_err());
        let client = local_client(
            tls::client_config(offer.fingerprint).unwrap(),
            Ipv4Addr::LOCALHOST,
            offer.port,
        )
        .unwrap();
        let origin = format!("https://{HOST}:{}", offer.port);
        let start = |sender| {
            client
                .post(format!("{origin}{CHALLENGE_PATH}"))
                .json(&StartRequest {
                    device_name: "测试手机".into(),
                    commitment: commitment(&offer.fingerprint, &sender),
                })
        };
        let prove = |id, nonce| {
            client
                .post(format!("{origin}{PATH}"))
                .json(&PairProof { id, nonce })
        };

        for allow in [false, true] {
            let sender = random_nonce().unwrap();
            let challenge: Challenge = start(sender)
                .send()
                .await
                .unwrap()
                .error_for_status()
                .unwrap()
                .json()
                .await
                .unwrap();
            assert!(session.discovery.pending().is_none());
            let digits = verification(&offer.fingerprint, &sender, &challenge.nonce);
            assert_eq!(digits.len(), 6);
            assert!(digits.bytes().all(|byte| byte.is_ascii_digit()));

            let response = tokio::spawn(prove(challenge.id, sender).send());
            let request = timeout(Duration::from_secs(3), async {
                loop {
                    if let Some(request) = session.discovery.pending() {
                        return request;
                    }
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .unwrap();
            assert!(!response.is_finished());
            assert_eq!(request.verification, digits);
            assert_eq!(request.device_name, "测试手机");
            session.discovery.answer(request.id, allow).unwrap();
            let response = response.await.unwrap().unwrap();
            let status = response.status();
            let body = response.text().await.unwrap();
            if allow {
                assert_eq!(status, StatusCode::OK);
                assert_eq!(body, info.code);
            } else {
                assert_eq!(status, StatusCode::FORBIDDEN);
                assert!(body.is_empty());
            }
        }

        let sender = random_nonce().unwrap();
        let challenge: Challenge = start(sender)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        let mut altered = sender;
        altered[0] ^= 1;
        assert_eq!(
            prove(challenge.id, altered).send().await.unwrap().status(),
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            prove(challenge.id, sender).send().await.unwrap().status(),
            StatusCode::REQUEST_TIMEOUT
        );
        assert!(session.discovery.pending().is_none());
    }
}
