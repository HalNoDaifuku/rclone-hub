use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, State};

/// マウント中のプロセスを管理するための状態
pub struct MountState(pub Mutex<std::collections::HashMap<String, Child>>);

impl Default for MountState {
    fn default() -> Self {
        MountState(Mutex::new(std::collections::HashMap::new()))
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RcloneFile {
    #[serde(rename = "Name")]
    pub name: String,
    #[serde(rename = "Size")]
    pub size: i64,
    #[serde(rename = "IsDir")]
    pub is_dir: bool,
    #[serde(rename = "ModTime")]
    pub mod_time: String,
}

/// `rclone listremotes` の結果を返す
#[tauri::command]
pub fn list_remotes() -> Result<Vec<String>, String> {
    let output = Command::new("rclone")
        .arg("listremotes")
        .output()
        .map_err(|e| format!("rcloneの実行に失敗しました: {e}"))?;

    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).to_string());
    }

    let text = String::from_utf8_lossy(&output.stdout);
    let remotes = text
        .lines()
        .map(|l| l.trim_end_matches(':').to_string())
        .filter(|l| !l.is_empty())
        .collect();
    Ok(remotes)
}

/// 指定したリモート/パスのファイル一覧をJSONで取得(rclone lsjson)
#[tauri::command]
pub fn list_path(remote: String, path: String) -> Result<Vec<RcloneFile>, String> {
    let target = format!("{remote}:{path}");
    let output = Command::new("rclone")
        .args(["lsjson", &target])
        .output()
        .map_err(|e| format!("rcloneの実行に失敗しました: {e}"))?;

    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).to_string());
    }

    serde_json::from_slice(&output.stdout).map_err(|e| format!("JSON解析に失敗しました: {e}"))
}

/// `rclone sync` を実行し、進捗をイベントとしてフロントに逐次送信する
#[tauri::command]
pub fn start_sync(app: AppHandle, source: String, dest: String) -> Result<(), String> {
    let mut child = Command::new("rclone")
        .args([
            "sync",
            &source,
            &dest,
            "--use-json-log",
            "--stats",
            "1s",
            "-v",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("同期の開始に失敗しました: {e}"))?;

    // rcloneのログはstderrに出ることが多いので両方読む
    if let Some(stderr) = child.stderr.take() {
        let app_handle = app.clone();
        std::thread::spawn(move || {
            let reader = BufReader::new(stderr);
            for line in reader.lines().flatten() {
                let _ = app_handle.emit("sync-progress", line);
            }
            let _ = app_handle.emit("sync-finished", "done");
        });
    }

    Ok(())
}

/// `rclone mount` をバックグラウンドで起動する
#[tauri::command]
pub fn start_mount(
    state: State<MountState>,
    remote: String,
    mount_point: String,
) -> Result<(), String> {
    let target = format!("{remote}:");
    let child = Command::new("rclone")
        .args(["mount", &target, &mount_point, "--vfs-cache-mode", "writes"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("マウントの開始に失敗しました: {e}"))?;

    let mut map = state.0.lock().map_err(|_| "内部状態のロックに失敗しました".to_string())?;
    map.insert(mount_point, child);
    Ok(())
}

/// マウント中のプロセスを終了してアンマウントする
#[tauri::command]
pub fn stop_mount(state: State<MountState>, mount_point: String) -> Result<(), String> {
    let mut map = state.0.lock().map_err(|_| "内部状態のロックに失敗しました".to_string())?;
    if let Some(mut child) = map.remove(&mount_point) {
        child.kill().map_err(|e| format!("プロセス終了に失敗しました: {e}"))?;
        Ok(())
    } else {
        Err("指定されたマウントポイントは見つかりませんでした".to_string())
    }
}
