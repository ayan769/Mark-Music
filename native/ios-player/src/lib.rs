use tauri::{
    Manager, Runtime,
    plugin::{Builder, TauriPlugin},
};

tauri::ios_plugin_binding!(init_plugin_ios_player);
struct NativePlayer<R: Runtime>(tauri::plugin::PluginHandle<R>);


pub async fn diagnostic_environment<R: Runtime>(
    app: &tauri::AppHandle<R>,
) -> Option<serde_json::Value> {
    app.state::<NativePlayer<R>>()
        .0
        .run_mobile_plugin_async("diagnostic_environment", serde_json::json!({}))
        .await
        .ok()
}


pub async fn export_download<R: Runtime>(
    app: &tauri::AppHandle<R>,
    paths: &[std::path::PathBuf],
) -> Result<(), String> {
    let _: serde_json::Value = app
        .state::<NativePlayer<R>>()
        .0
        .run_mobile_plugin_async("export_download", serde_json::json!({ "paths": paths }))
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}



pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("ios-player")
        .setup(|app, api| {
            app.manage(NativePlayer(
                api.register_ios_plugin(init_plugin_ios_player)?,
            ));
            Ok(())
        })
        .build()
}
