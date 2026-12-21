mod types;
mod photos;

// デスクトップ: rclone 実行ファイルを呼び出す / モバイル: librclone を直接呼び出す
#[cfg(desktop)]
mod desktop;
#[cfg(desktop)]
mod history;
#[cfg(desktop)]
mod vfs_cache;
#[cfg(desktop)]
mod links;
#[cfg(desktop)]
mod profiles;
#[cfg(desktop)]
mod settings;
#[cfg(mobile)]
mod mobile;

/// フロントエンドがUIを切り替えるために使う
#[tauri::command]
fn platform_info() -> serde_json::Value {
    serde_json::json!({ "mobile": cfg!(mobile) })
}

#[cfg(desktop)]
static TRAY_OK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// ログイン時にアプリを自動起動するか
#[cfg(desktop)]
#[tauri::command(async)]
fn get_launch_at_login(app: tauri::AppHandle) -> bool {
    use tauri_plugin_autostart::ManagerExt;
    app.autolaunch().is_enabled().unwrap_or(false)
}

#[cfg(desktop)]
#[tauri::command(async)]
fn set_launch_at_login(app: tauri::AppHandle, enabled: bool) -> Result<(), String> {
    use tauri_plugin_autostart::ManagerExt;
    let m = app.autolaunch();
    if enabled { m.enable() } else { m.disable() }.map_err(|e| e.to_string())
}

#[cfg(desktop)]
fn show_main_window(app: &tauri::AppHandle) {
    use tauri::Manager;
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// タスクトレイのアイコンとメニュー。作れない環境ではウィンドウを普通に閉じられるようにする。
#[cfg(desktop)]
fn setup_tray(app: &tauri::App) {
    use tauri::menu::{Menu, MenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    let built = (|| -> tauri::Result<()> {
        let show = MenuItem::with_id(app, "show", "rclonehub を開く", true, None::<&str>)?;
        let quit = MenuItem::with_id(app, "quit", "終了", true, None::<&str>)?;
        let menu = Menu::with_items(app, &[&show, &quit])?;
        let mut b = TrayIconBuilder::new()
            .tooltip("rclonehub")
            .menu(&menu)
            .show_menu_on_left_click(false)
            .on_menu_event(|app, ev| match ev.id.as_ref() {
                "show" => show_main_window(app),
                "quit" => app.exit(0),
                _ => {}
            })
            .on_tray_icon_event(|tray, ev| {
                if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                    show_main_window(tray.app_handle());
                }
            });
        if let Some(icon) = app.default_window_icon() {
            b = b.icon(icon.clone());
        }
        b.build(app)?;
        Ok(())
    })();
    TRAY_OK.store(built.is_ok(), std::sync::atomic::Ordering::SeqCst);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();

    // フォルダ選択ダイアログ(同期画面)はデスクトップのみ
    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ));

    #[cfg(desktop)]
    let builder = builder
        .setup(|app| {
            settings::init(app.handle());
            history::init(app.handle());
            links::init(app.handle());
            setup_tray(app);
            // ログイン時の自動起動(--minimized)は、トレイに隠れた状態で始める
            if std::env::args().any(|a| a == "--minimized") && TRAY_OK.load(std::sync::atomic::Ordering::SeqCst) {
                use tauri::Manager;
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.hide();
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // トレイが使えているときだけ、閉じるボタンで隠す(常時同期を続けるため)
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if TRAY_OK.load(std::sync::atomic::Ordering::SeqCst) && settings::current().close_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .manage(desktop::MountState::default())
        .manage(std::sync::Arc::new(desktop::JobState::default()))
        .invoke_handler(tauri::generate_handler![
            platform_info,
            desktop::list_remotes,
            desktop::list_remotes_info,
            desktop::list_path,
            desktop::remote_about,
            desktop::check_remote,
            desktop::public_link,
            desktop::read_file,
            desktop::read_file_head,
            desktop::search_files,
            desktop::folder_size,
            desktop::start_paste,
            desktop::start_sync,
            desktop::stop_sync,
            desktop::make_dir,
            desktop::delete_entry,
            desktop::rename_entry,
            desktop::upload_file,
            desktop::download_file,
            desktop::start_transfer,
            get_launch_at_login,
            set_launch_at_login,
            links::list_links,
            links::remove_link_record,
            history::list_history,
            history::clear_history,
            settings::get_settings,
            settings::save_settings,
            desktop::check_rclone,
            profiles::list_profiles,
            profiles::save_profile,
            profiles::delete_profile,
            profiles::move_profile,
            profiles::import_profiles,
            desktop::start_mount,
            desktop::stop_mount,
            desktop::list_mounts,
            vfs_cache::mount_cache_info,
            vfs_cache::clear_mount_cache,
        ]);

    // マウントはモバイルでは使えない(Androidはroot必須、iOSは不可)ので含めない
    #[cfg(mobile)]
    let builder = builder.invoke_handler(tauri::generate_handler![
        platform_info,
        mobile::config_status,
        mobile::import_config,
        mobile::list_remotes,
        mobile::list_remotes_info,
        mobile::list_path,
        mobile::remote_about,
        mobile::public_link,
        mobile::folder_size,
        mobile::paste_entry,
        mobile::start_sync,
        mobile::make_dir,
        mobile::delete_entry,
        mobile::rename_entry,
        mobile::upload_file,
        mobile::upload_begin,
        mobile::upload_chunk,
        mobile::upload_finish,
        mobile::upload_abort,
        mobile::read_file,
        mobile::photo_supported,
        mobile::photo_settings_get,
        mobile::photo_settings_set,
        mobile::photo_permission,
        mobile::photo_upload_run,
    ]);

    let app = builder
        .build(tauri::generate_context!())
        .expect("Tauriアプリの起動に失敗しました");
    app.run(|_app, _event| {
        // アプリを終了するとき、マウントしたままにならないよう止める
        #[cfg(desktop)]
        if let tauri::RunEvent::Exit = _event {
            use tauri::Manager;
            if let Some(m) = _app.try_state::<desktop::MountState>() {
                desktop::stop_all_mounts(&m);
            }
        }
    });
}
