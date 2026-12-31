#[cfg(target_os = "android")]
mod android_playback;
#[cfg(desktop)]
mod desktop_media;
mod domain;
#[cfg(desktop)]
mod floating_lyrics;
mod global_shortcuts;
mod infrastructure;
mod interface;
#[cfg(target_os = "ios")]
mod ios_playback;
mod library_data;
#[cfg(desktop)]
mod mini_player;
#[cfg(any(target_os = "ios", target_os = "android", target_env = "ohos", test))]
mod native_playback;
#[cfg(target_env = "ohos")]
mod ohos_playback;
#[cfg(desktop)]
mod tray_player;
mod window_lifecycle;
#[cfg(target_os = "windows")]
mod windows_taskbar;

use infrastructure::database::Database;
use infrastructure::media_proxy::MediaProxy;
use infrastructure::providers::bilibili::BilibiliProvider;
use infrastructure::providers::lrclib::LrclibProvider;
use infrastructure::providers::music_catalog::MusicCatalogProvider;
use infrastructure::repositories::auth::AuthRepository;
use tauri::Manager;

#[cfg(desktop)]
fn show_main_window(app: &tauri::AppHandle) {
    #[cfg(target_os = "macos")]
    let _ = app.show();
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(desktop)]
    let builder = builder
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_denylist(&[
                    "floating-lyrics",
                    "floating-lyrics-unlock",
                    tray_player::LABEL,
                ])
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::SIZE
                        | tauri_plugin_window_state::StateFlags::POSITION
                        | tauri_plugin_window_state::StateFlags::MAXIMIZED,
                )
                .build(),
        )
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app);
        }));
    #[cfg(target_os = "android")]
    let builder = builder.plugin(tauri_plugin_android_player::init());
    #[cfg(target_os = "ios")]
    let builder = builder.plugin(tauri_plugin_ios_player::init());
    #[cfg(target_env = "ohos")]
    let builder = builder.plugin(tauri_plugin_ohos_player::init());
    #[cfg(not(target_env = "ohos"))]
    let builder = builder.plugin(tauri_plugin_dialog::init()).plugin(
        tauri_plugin_opener::Builder::new()
            .open_js_links_on_click(false)
            .build(),
    );
    let builder = builder.plugin(tauri_plugin_store::Builder::default().build());

    builder
        .setup(|app| {
            use infrastructure::diagnostics::{Diagnostics, Outcome, Step};
            let diagnostics = Diagnostics::open(app.path().app_data_dir()?.join("diagnostics-v1"));
            diagnostics.begin_startup();
            app.manage(diagnostics.clone());
            let database = Database::open(app.handle()).inspect_err(|_| {
                diagnostics.startup_step(Step::Database, Outcome::Failed);
            })?;
            diagnostics.startup_step(Step::Database, Outcome::Succeeded);
            diagnostics.startup_step(Step::MediaProxy, Outcome::Started);
            let media_proxy =
                tauri::async_runtime::block_on(MediaProxy::start_cached(app.handle().clone()))
                    .inspect_err(|_| diagnostics.startup_step(Step::MediaProxy, Outcome::Failed))?;
            diagnostics.startup_step(Step::MediaProxy, Outcome::Succeeded);
            diagnostics.startup_step(Step::NativeReady, Outcome::Started);
            infrastructure::providers::bilibili::initialize_requests(&app.path().app_data_dir()?);
            let bilibili = BilibiliProvider::new()?;
            let saved_cookie = database.0.lock().ok().and_then(|connection| {
                AuthRepository::get_cookie(&connection, "bilibili")
                    .ok()
                    .flatten()
            });
            tauri::async_runtime::block_on(bilibili.set_session_cookie(saved_cookie));
            app.manage(database);
            #[cfg(any(target_os = "android", target_os = "windows"))]
            app.manage(library_data::local_data::lan::LanSync::default());
            #[cfg(target_os = "windows")]
            app.manage(library_data::local_data::lan::WindowsDiscovery::default());
            app.manage(interface::downloads::ActiveDownloads::default());
            app.manage(library_data::source_titles::Hydration::default());
            app.manage(media_proxy);
            app.manage(bilibili);
            app.manage(LrclibProvider::new()?);
            app.manage(infrastructure::offline_media::OfflineMedia::default());
            infrastructure::offline_subtitles::prune_in_background(app.handle());
            app.manage(MusicCatalogProvider::new()?);
            global_shortcuts::start(app.handle().clone());
            #[cfg(desktop)]
            app.manage(mini_player::MiniPlayerState::default());
            #[cfg(desktop)]
            app.manage(floating_lyrics::FloatingLyrics::default());
            #[cfg(desktop)]
            desktop_media::initialize(app.handle());
            #[cfg(target_os = "ios")]
            ios_playback::initialize(app.handle().clone());
            #[cfg(target_os = "android")]
            {
                interface::media::observe_android_listening(app.handle().clone());
                android_playback::initialize(app.handle().clone());
            }
            #[cfg(target_env = "ohos")]
            {
                ohos_playback::initialize(app.handle().clone());
                interface::media::observe_ohos_listening(app.handle().clone());
            }
            #[cfg(desktop)]
            tray_player::initialize(app.handle()).inspect_err(|_| {
                diagnostics.startup_step(Step::NativeReady, Outcome::Failed);
            })?;
            diagnostics.startup_step(Step::NativeReady, Outcome::Succeeded);
            diagnostics.startup_step(Step::WebviewReady, Outcome::Started);
            #[cfg(target_os = "windows")]
            if let Some(webview) = app.get_webview_window("main") {
                interface::diagnostics::observe_windows_webview(webview, diagnostics);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            interface::playback_cache::playback_cache_status,
            interface::playback_cache::offline_playable_tracks,
            interface::playback_cache::playback_cache_limit,
            interface::playback_cache::playback_cache_clear,
            #[cfg(desktop)]
            desktop_media::desktop_media_update,
            #[cfg(desktop)]
            tray_player::tray_player_snapshot,
            #[cfg(desktop)]
            tray_player::tray_player_action,
            #[cfg(desktop)]
            mini_player::desktop_mini_state,
            #[cfg(desktop)]
            floating_lyrics::floating_lyrics_snapshot,
            #[cfg(desktop)]
            floating_lyrics::floating_lyrics_update,
            #[cfg(desktop)]
            floating_lyrics::floating_lyrics_enable,
            #[cfg(desktop)]
            floating_lyrics::floating_lyrics_control,
            #[cfg(desktop)]
            floating_lyrics::floating_lyrics_configure,
            #[cfg(desktop)]
            floating_lyrics::floating_lyrics_unlock,
            #[cfg(desktop)]
            floating_lyrics::floating_lyrics_unlock_ready,
            #[cfg(desktop)]
            mini_player::desktop_mini_set,
            #[cfg(desktop)]
            mini_player::desktop_mini_panel,
            interface::playlist_import::external_playlist_read,
            #[cfg(all(desktop, not(target_env = "ohos")))]
            interface::local_playlist::local_playlist_pick,
            interface::playlist_import::playlist_import_scope,
            interface::playlist_import::playlist_import_archive,
            interface::playlist_import::playlist_import_commit,
            interface::imported_entries::playlist_import_entries,
            interface::imported_entries::playlist_import_contexts,
            interface::imported_entries::playlist_import_seed,
            interface::imported_entries::playlist_import_bind,
            interface::imported_entries::playlist_import_remove_missing,
            interface::batch_matching::batch_match_snapshot,
            interface::batch_matching::playlist_organize_track_metadata,
            interface::batch_matching::batch_match_commit_v2,
            interface::batch_matching::batch_match_commit,
            interface::batch_matching::lyric_match_version,
            interface::linked_batch_matching::linked_batch_match_job,
            interface::linked_batch_matching::linked_batch_match_start,
            interface::linked_batch_matching::linked_batch_match_update,
            global_shortcuts::global_shortcuts_apply,
            global_shortcuts::global_shortcuts_show,
            interface::media::bili_creator_catalog_v2,
            interface::media::bili_creator_catalog,
            interface::commands::collections_list,
            interface::commands::collection_snapshots,
            interface::commands::collection_snapshot_save,
            interface::commands::collections_change,
            interface::commands::collections_import_seasons,
            library_data::source_titles::library_hydrate_sources,
            interface::visibility::content_visibility,
            interface::visibility::content_visibility_save,
            interface::chapters::get_saved_chapters,
            interface::chapters::save_chapters,
            interface::list_preferences::list_preferences,
            interface::list_preferences::list_preferences_save,
            interface::commands::library_get_track,
            library_data::local_data::local_data_build_bundle,
            library_data::local_data::local_data_export_to_directory,
            library_data::local_data::local_data_preview_import_directory,
            library_data::local_data::local_data_preview_import_payload,
            library_data::local_data::local_data_import_directory,
            library_data::local_data::local_data_import_payload,
            #[cfg(any(target_os = "android", target_os = "windows"))]
            library_data::local_data::lan::lan_sync_start,
            #[cfg(any(target_os = "android", target_os = "windows"))]
            library_data::local_data::lan::lan_sync_poll,
            #[cfg(any(target_os = "android", target_os = "windows"))]
            library_data::local_data::lan::lan_sync_cancel,
            #[cfg(any(target_os = "android", target_os = "windows"))]
            library_data::local_data::lan::lan_sync_import,
            #[cfg(any(target_os = "android", target_os = "windows"))]
            library_data::local_data::lan::lan_sync_pair,
            #[cfg(any(target_os = "android", target_os = "windows"))]
            library_data::local_data::lan::lan_sync_send,
            #[cfg(any(target_os = "android", target_os = "windows"))]
            library_data::local_data::lan::lan_sync_request_pairing,
            #[cfg(any(target_os = "android", target_os = "windows"))]
            library_data::local_data::lan::lan_sync_answer_pairing,
            #[cfg(target_os = "windows")]
            library_data::local_data::lan::lan_sync_discovery,
            interface::commands::app_health,
            interface::diagnostics::diagnostic_environment,
            interface::diagnostics::diagnostics_record,
            interface::diagnostics::diagnostics_recent,
            interface::diagnostics::diagnostics_clear,
            interface::diagnostics::diagnostics_ready,
            #[cfg(desktop)]
            interface::diagnostics::diagnostics_save_report,
            interface::commands::bili_open_verification_page,
            interface::commands::library_summary,
            interface::commands::library_record_play,
            interface::commands::library_save_track,
            interface::playback::track_playback_url,
            interface::playback::track_playback_plan,
            interface::playback::compatible_playback_plan,
            interface::commands::playlist_rename,
            interface::commands::library_tracks,
            interface::commands::library_recent,
            interface::playback::playback_position,
            interface::playback::playback_checkpoint,
            interface::playback::collection_progress,
            interface::commands::library_toggle_favorite,
            interface::commands::library_update_metadata,
            interface::commands::library_remove_history,
            interface::commands::bili_search,
            interface::commands::bili_search_suggestions,
            interface::commands::bili_recommended_playlists,
            interface::commands::search_history_list,
            interface::commands::search_history_clear,
            interface::commands::playlists_list,
            interface::commands::playlist_create,
            interface::commands::playlist_tracks,
            interface::commands::playlist_reorder,
            interface::commands::playlist_replace_video,
            interface::commands::playlist_add_track,
            interface::commands::playlist_add_tracks,
            interface::commands::playlist_remove_track,
            interface::commands::playlist_remove_tracks,
            interface::commands::playlist_delete,
            interface::media::bili_season,
            interface::media::bili_season_cover,
            interface::media::bili_video_chapters,
            interface::media::media_set_subtitle_preference,
            interface::media::bili_subtitles,
            interface::media::bili_subtitle_lines,
            interface::media::bili_media_options,
            interface::media::media_preferences,
            interface::media::media_set_preferences,
            interface::media::listening_scope,
            interface::media::listening_record,
            interface::media::listening_statistics,
            interface::media::listening_hydrate_tags,
            interface::commands::bili_video_parts,
            interface::commands::bili_video_description,
            interface::commands::bili_video_pagelist,
            interface::commands::bili_playback_source,
            interface::commands::bili_video_source_v2,
            interface::commands::bili_video_source,
            interface::commands::bili_warm_playback,
            interface::commands::bili_danmaku,
            interface::account::bili_qr_login_generate,
            interface::account::bili_qr_login_poll,
            interface::account::bili_account_profile,
            interface::account::bili_favorite_folders,
            interface::account::bili_subscribed_seasons,
            interface::account::bili_favorite_videos,
            interface::linked_folders::bili_linked_folder,
            interface::linked_folders::bili_linked_matched_covers,
            interface::linked_folders::bili_linked_create,
            interface::linked_folders::bili_linked_refresh,
            interface::linked_folders::bili_linked_change,
            interface::linked_folders::bili_linked_remove_selected,
            interface::linked_folders::bili_linked_unlink,
            interface::account::bili_logout,
            interface::commands::bili_comments,
            interface::commands::bili_comment_emotes,
            interface::commands::bili_comment_replies,
            interface::commands::bili_comment_reply_page,
            interface::commands::bili_comment_like,
            interface::commands::bili_comment_reply,
            interface::commands::lyrics_search,
            interface::commands::metadata_catalog_search,
            interface::account::account_session,
            interface::commands::lyrics_get,
            interface::commands::lyrics_complete_selected,
            interface::commands::lyrics_restore_selected,
            interface::commands::lyrics_save,
            interface::commands::lyrics_clear,
            interface::commands::lyrics_save_with_metadata,
            interface::commands::lyrics_set_bias,
            interface::downloads::mobile_download_directory,
            #[cfg(target_os = "android")]
            interface::downloads::android_download_destination,
            #[cfg(any(target_os = "android", target_os = "ios"))]
            interface::downloads::mobile_export_download,
            window_lifecycle::window_close_to_tray,
            interface::downloads::downloads_list,
            interface::downloads::download_remove_many,
            interface::downloads::download_track_v2,
            interface::downloads::download_run,
            interface::downloads::download_pause,
            interface::downloads::download_cancel,
            interface::downloads::download_track,
        ])
        .on_window_event(|window, event| {
            #[cfg(desktop)]
            if window.label() == "main"
                && let tauri::WindowEvent::CloseRequested { api, .. } = event
            {
                // Keep the main WebView alive when hiding; otherwise exit the
                // whole application, including lyrics and the tray icon.
                api.prevent_close();
                let window = window.clone();
                tauri::async_runtime::spawn(async move {
                    window_lifecycle::close_main(&window);
                });
            }
            #[cfg(mobile)]
            let _ = (window, event);
        })
        .build(tauri::generate_context!())
        .expect("failed to build BiliMusic")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit)
                && let Some(diagnostics) =
                    app.try_state::<infrastructure::diagnostics::Diagnostics>()
            {
                diagnostics.flush_on_exit();
            }
            #[cfg(desktop)]
            if let tauri::RunEvent::ExitRequested { .. } = event {
                floating_lyrics::remember_placement(app);
            }
            #[cfg(target_os = "macos")]
            if matches!(event, tauri::RunEvent::Reopen { .. }) {
                show_main_window(app);
            }
            #[cfg(not(target_os = "macos"))]
            let _ = (app, event);
        });
}
