fn main() {
    tauri_plugin::Builder::new(&[
        "export_local_backup_to_directory", "pick_local_backup_from_directory", "lyrics",
        "play",
        "queue",
        "control",
        "snapshot",
        "register_listener",
        "remove_listener",
        "recognize_voice_input",
        "allow_local_network",
        "lan_discovery",
    ])
    .android_path("android")
    .build();
}
