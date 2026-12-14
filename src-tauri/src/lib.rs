mod types;

// デスクトップ: rclone 実行ファイルを呼び出す / モバイル: librclone を直接呼び出す
#[cfg(desktop)]
mod desktop;
#[cfg(desktop)]
mod history;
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();

    // フォルダ選択ダイアログ(同期画面)はデスクトップのみ
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_dialog::init());

    #[cfg(desktop)]
    let builder = builder
        .setup(|app| {
            settings::init(app.handle());
            history::init(app.handle());
            Ok(())
        })
        .manage(desktop::MountState::default())
        .manage(std::sync::Arc::new(desktop::JobState::default()))
        .invoke_handler(tauri::generate_handler![
            platform_info,
            desktop::list_remotes,
            desktop::list_remotes_info,
            desktop::list_path,
            desktop::remote_about,
            desktop::public_link,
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
            history::list_history,
            history::clear_history,
            settings::get_settings,
            settings::save_settings,
            desktop::check_rclone,
            profiles::list_profiles,
            profiles::save_profile,
            profiles::delete_profile,
            desktop::start_mount,
            desktop::stop_mount,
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
    ]);

    builder
        .run(tauri::generate_context!())
        .expect("Tauriアプリの起動に失敗しました");
}
