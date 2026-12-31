use super::*;
use crate::infrastructure::database::{Database, account_session};
use tauri::{AppHandle, Manager, State};

fn local_device(app: &AppHandle) -> Result<Device, String> {
    match app.config().identifier.as_str() {
        "app.bilimusic.large" => Ok(Device::Car),
        "app.bilimusic.tv" => Ok(Device::Tv),
        "app.bilimusic.mobile" => Ok(Device::Phone),
        #[cfg(target_os = "windows")]
        "app.resonance.desktop" => Ok(Device::Windows),
        _ => Err("此设备无法使用局域网同步".into()),
    }
}

fn check_account(database: &Database, expected: &str) -> Result<(), String> {
    let conn = database.0.lock().map_err(|_| "数据库正忙")?;
    if account_session(&conn).map_err(|_| "无法确认当前账号")? != expected {
        return Err("账号已切换，请重新配对".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn lan_sync_start(
    app: AppHandle,
    state: State<'_, LanSync>,
    database: State<'_, Database>,
    expected_epoch: String,
) -> Result<ReceivePairing, String> {
    let device = local_device(&app)?;
    check_account(&database, &expected_epoch)?;
    let (session, info) = open_session(device, addresses()?, expected_epoch).await?;
    check_account(&database, &session.epoch)?;
    *state.0.lock().map_err(|_| "无法开启接收")? = Some(session);
    Ok(info)
}

fn active(slot: &mut Option<Session>, id: Uuid) -> Result<&Session, String> {
    let Some(session) = slot.as_ref().filter(|session| session.id == id) else {
        return Err("接收已关闭，请重新配对".into());
    };
    if Instant::now() >= session.deadline {
        slot.take();
        return Err("配对已过期，请重新开启接收".into());
    }
    slot.as_ref().ok_or_else(|| "接收已关闭，请重新配对".into())
}

#[tauri::command]
pub fn lan_sync_poll(
    state: State<'_, LanSync>,
    database: State<'_, Database>,
    id: Uuid,
) -> Result<ReceiveStatus, String> {
    let mut slot = state.0.lock().map_err(|_| "无法查看接收状态")?;
    let session = active(&mut slot, id)?;
    if let Err(error) = check_account(&database, &session.epoch) {
        slot.take();
        return Err(error);
    }
    let inbox = session.inbox.lock().map_err(|_| "无法读取收到的资料")?;
    match &*inbox {
        Inbox::Waiting => Ok(ReceiveStatus::Waiting {
            request: session.discovery.pending(),
        }),
        Inbox::Received(received) => Ok(ReceiveStatus::Received {
            preview: received.manifest.clone().into(),
        }),
        Inbox::Used => Err("接收已结束，请重新配对".into()),
    }
}

#[tauri::command]
pub fn lan_sync_cancel(state: State<'_, LanSync>, id: Uuid) {
    if let Ok(mut slot) = state.0.lock()
        && slot.as_ref().is_some_and(|session| session.id == id)
    {
        slot.take();
    }
}

#[tauri::command]
pub async fn lan_sync_import(
    app: AppHandle,
    state: State<'_, LanSync>,
    id: Uuid,
    mode: ImportMode,
    expected_sha256: String,
) -> Result<ImportResult, String> {
    local_device(&app)?;
    let (received, epoch) = {
        let mut slot = state.0.lock().map_err(|_| "无法读取接收状态")?;
        let session = active(&mut slot, id)?;
        let mut inbox = session.inbox.lock().map_err(|_| "无法读取收到的资料")?;
        match &*inbox {
            Inbox::Received(received) if received.manifest.backup_sha256 == expected_sha256 => {}
            _ => return Err("当前接收资料已变更，请重新配对".into()),
        }
        let Inbox::Received(received) = std::mem::replace(&mut *inbox, Inbox::Used) else {
            return Err("当前接收资料已变更，请重新配对".into());
        };
        let epoch = session.epoch.clone();
        drop(inbox);
        slot.take();
        (received, epoch)
    };
    spawn_blocking(move || restore(&app.state::<Database>(), received.library, mode, &epoch))
        .await
        .map_err(|_| "导入任务中断".to_string())?
}

#[tauri::command]
pub fn lan_sync_pair(app: AppHandle, code: String) -> Result<PairedDevice, String> {
    local_device(&app)?;
    let pairing = decode_pairing(&code)?;
    Ok(PairedDevice {
        device: pairing.device,
        address: pairing.addresses[0],
    })
}

#[tauri::command]
pub async fn lan_sync_request_pairing(
    app: AppHandle,
    offer: String,
    device_name: String,
    expected_epoch: String,
    on_verification: tauri::ipc::Channel<String>,
) -> Result<String, String> {
    local_device(&app)?;
    check_account(&app.state::<Database>(), &expected_epoch)?;
    let code = discovery::request_code(discovery::decode_offer(&offer)?, &device_name, |code| {
        on_verification
            .send(code)
            .map_err(|_| "已取消连接请求".into())
    })
    .await?;
    check_account(&app.state::<Database>(), &expected_epoch)?;
    Ok(code)
}

#[tauri::command]
pub fn lan_sync_answer_pairing(
    state: State<'_, LanSync>,
    database: State<'_, Database>,
    id: Uuid,
    request_id: Uuid,
    accept: bool,
) -> Result<(), String> {
    let mut slot = state.0.lock().map_err(|_| "无法处理连接请求")?;
    let session = active(&mut slot, id)?;
    check_account(&database, &session.epoch)?;
    if !matches!(
        *session.inbox.lock().map_err(|_| "无法检查接收进度")?,
        Inbox::Waiting
    ) {
        return Err("设备已收到资料，请重新开启接收".into());
    }
    session.discovery.answer(request_id, accept)
}

#[tauri::command]
pub async fn lan_sync_send(
    app: AppHandle,
    codes: Vec<String>,
    expected_epoch: String,
) -> Result<Vec<Delivery>, String> {
    local_device(&app)?;
    if codes.is_empty() || codes.len() > MAX_DEVICES {
        return Err("请选择一到两台接收设备".into());
    }
    let targets = codes
        .iter()
        .map(|code| decode_pairing(code))
        .collect::<Result<Vec<_>, _>>()?;
    if let [first, second] = targets.as_slice()
        && (first.token == second.token
            || (first.fingerprint == second.fingerprint && first.port == second.port))
    {
        return Err("请勿重复选择同一台设备".into());
    }
    let source = app.clone();
    let epoch = expected_epoch.clone();
    let payload =
        spawn_blocking(move || build(&source.state::<Database>(), &epoch).map(encode_payload))
            .await
            .map_err(|_| "创建同步备份中断".to_string())??;
    check_account(&app.state::<Database>(), &expected_epoch)?;
    let deliveries = futures_util::future::join_all(targets.into_iter().map(|target| {
        let payload = payload.clone();
        async move {
            Delivery {
                error: upload(target, payload).await.err(),
            }
        }
    }))
    .await;
    Ok(deliveries)
}
