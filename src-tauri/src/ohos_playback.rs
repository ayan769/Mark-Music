// Native playback callbacks use the shared Rust library.
static APP: std::sync::Mutex<Option<tauri::AppHandle>> = std::sync::Mutex::new(None);

pub fn initialize(app: tauri::AppHandle) {
    *APP.lock().unwrap() = Some(app);
}

#[napi_derive_ohos::napi]
pub fn bilimusic_ohos_state(payload: String) {
    tauri_plugin_ohos_player::publish_state(payload);
}

#[napi_derive_ohos::napi]
pub fn bilimusic_ohos_listening(payload: String) {
    tauri_plugin_ohos_player::publish_listening(payload);
}

#[napi_derive_ohos::napi]
pub fn bilimusic_ohos_resume_checkpoint(payload: String) -> String {
    APP.lock()
        .ok()
        .and_then(|handle| handle.clone())
        .zip(serde_json::from_str(&payload).ok())
        .map(|(app, payload)| crate::interface::playback::native_resume_checkpoint(&app, payload))
        .unwrap_or(serde_json::Value::Null)
        .to_string()
}

static RESOLVE_REQUEST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
#[napi_derive_ohos::napi]
pub fn bilimusic_ohos_cancel_resolve() {
    RESOLVE_REQUEST.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
}
#[napi_derive_ohos::napi]
pub fn bilimusic_ohos_resolve(request: u32, payload: String) {
    use std::sync::atomic::Ordering;
    let token = RESOLVE_REQUEST
        .fetch_add(1, Ordering::SeqCst)
        .wrapping_add(1);
    let Some(app) = APP.lock().unwrap().clone() else {
        return;
    };
    tauri::async_runtime::spawn(async move {
        let payload = serde_json::from_str::<serde_json::Value>(&payload);
        let result = match &payload {
            Ok(payload) => {
                crate::native_playback::resolve_with_guard(&app, payload.clone(), || {
                    RESOLVE_REQUEST.load(Ordering::SeqCst) == token
                })
                .await
            }
            Err(_) => Err(crate::interface::error::CommandError::validation(
                "无效的后台播放请求",
            )),
        };
        if RESOLVE_REQUEST.load(Ordering::SeqCst) != token {
            return;
        }
        let data = crate::native_playback::resolution_response(result);
        let _ = tauri_plugin_ohos_player::resolved(&app, request, data.to_string()).await;
        if let Ok(payload) = payload {
            if let Some(lyrics) =
                crate::native_playback::lyrics::follow_up(&app, &payload, &data).await
            {
                if RESOLVE_REQUEST.load(Ordering::SeqCst) == token {
                    let _ =
                        tauri_plugin_ohos_player::resolved(&app, request, lyrics.to_string()).await;
                }
            }
        }
    });
}

#[napi_derive_ohos::napi]
pub fn bilimusic_ohos_diagnostic(payload: String) {
    if let (Some(app), Ok(event)) = (
        APP.lock().ok().and_then(|handle| handle.clone()),
        serde_json::from_str::<serde_json::Value>(&payload),
    ) {
        tauri::async_runtime::spawn_blocking(move || {
            crate::native_playback::record_diagnostic(&app, &event);
        });
    }
}
