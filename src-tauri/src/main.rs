// Windowsでコンソールウィンドウを表示しない
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod rclone;

use rclone::MountState;

fn main() {
    tauri::Builder::default()
        .manage(MountState::default())
        .invoke_handler(tauri::generate_handler![
            rclone::list_remotes,
            rclone::list_path,
            rclone::start_sync,
            rclone::start_mount,
            rclone::stop_mount,
        ])
        .run(tauri::generate_context!())
        .expect("Tauriアプリの起動に失敗しました");
}
