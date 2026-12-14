//! 同期・転送の実行履歴(デスクトップ専用)。設定フォルダの history.json に新しい順で保存する。

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tauri::{AppHandle, Manager};

/// 保存する最大件数
const MAX_ENTRIES: usize = 300;
/// 1件に残すエラー行の最大数
const MAX_ERRORS: usize = 5;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HistoryEntry {
    /// 終了時刻(UNIXミリ秒)
    pub ts_ms: u64,
    pub title: String,
    /// "sync" | "transfer"
    pub kind: String,
    /// "ok" | "failed" | "stopped"
    pub result: String,
    pub secs: u64,
    pub errors: Vec<String>,
}

static PATH: Mutex<Option<PathBuf>> = Mutex::new(None);
static APP: std::sync::OnceLock<AppHandle> = std::sync::OnceLock::new();
static WRITE_LOCK: Mutex<()> = Mutex::new(());

pub fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    if let Ok(dir) = app.path().app_config_dir() {
        if let Ok(mut g) = PATH.lock() {
            *g = Some(dir.join("history.json"));
        }
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn load(path: &Path) -> Vec<HistoryEntry> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// 先頭(新しい順)に追加し、古いものを切り捨てる
pub fn push(list: &mut Vec<HistoryEntry>, e: HistoryEntry) {
    list.insert(0, e);
    list.truncate(MAX_ENTRIES);
}

/// 失敗をデスクトップ通知で知らせる(設定で無効にできる)
fn notify_failure(e: &HistoryEntry) {
    use tauri_plugin_notification::NotificationExt;
    if !crate::settings::current().notify_on_failure {
        return;
    }
    if let Some(app) = APP.get() {
        let body = match e.errors.first() {
            Some(first) => format!("{}\n{first}", e.title),
            None => e.title.clone(),
        };
        let _ = app.notification().builder().title("rclonehub: 失敗しました").body(body).show();
    }
}

fn append(path: &Path, e: HistoryEntry) {
    if e.result == "failed" {
        notify_failure(&e);
    }
    let _g = WRITE_LOCK.lock();
    let mut list = load(path);
    push(&mut list, e);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = path.with_extension("json.tmp");
    if let Ok(text) = serde_json::to_string(&list) {
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }
}

/// ジョブのイベントを見ていて、1回の実行が終わるたびに履歴へ記録する
pub fn wrap(emit: crate::desktop::Emit, title: String, kind: &'static str) -> crate::desktop::Emit {
    let path = PATH.lock().ok().and_then(|g| g.clone());
    wrap_to(emit, title, kind, path)
}

pub fn wrap_to(
    emit: crate::desktop::Emit,
    title: String,
    kind: &'static str,
    path: Option<PathBuf>,
) -> crate::desktop::Emit {
    let Some(path) = path else { return emit };
    struct Run {
        started: Instant,
        errors: Vec<String>,
    }
    let run = Arc::new(Mutex::new(Run { started: Instant::now(), errors: Vec::new() }));
    Arc::new(move |name, payload: Value| {
        if let Ok(mut r) = run.lock() {
            match name {
                "sync-progress" if payload["kind"] == "log" => {
                    let line = payload["line"].as_str().unwrap_or("");
                    if line.to_ascii_lowercase().starts_with("[error]") && r.errors.len() < MAX_ERRORS {
                        r.errors.push(line.to_string());
                    }
                }
                "sync-state" => match payload["state"].as_str().unwrap_or("") {
                    "running" => {
                        r.started = Instant::now();
                        r.errors.clear();
                    }
                    s @ ("done" | "idle" | "failed" | "idle-error" | "stopped") => {
                        let result = match s {
                            "done" | "idle" => "ok",
                            "stopped" => "stopped",
                            _ => "failed",
                        };
                        append(
                            &path,
                            HistoryEntry {
                                ts_ms: now_ms(),
                                title: title.clone(),
                                kind: kind.to_string(),
                                result: result.to_string(),
                                secs: r.started.elapsed().as_secs(),
                                errors: std::mem::take(&mut r.errors),
                            },
                        );
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        emit(name, payload)
    })
}

#[tauri::command(async)]
pub fn list_history() -> Vec<HistoryEntry> {
    PATH.lock().ok().and_then(|g| g.clone()).map(|p| load(&p)).unwrap_or_default()
}

#[tauri::command(async)]
pub fn clear_history() -> Result<(), String> {
    let _g = WRITE_LOCK.lock().map_err(|_| "ロックに失敗しました".to_string())?;
    match PATH.lock().ok().and_then(|g| g.clone()) {
        Some(p) => match std::fs::remove_file(p) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        },
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn entry(n: u64) -> HistoryEntry {
        HistoryEntry { ts_ms: n, title: format!("t{n}"), kind: "sync".into(), result: "ok".into(), secs: 0, errors: vec![] }
    }

    #[test]
    fn push_keeps_newest_first_and_caps() {
        let mut l = Vec::new();
        for n in 0..(MAX_ENTRIES as u64 + 10) {
            push(&mut l, entry(n));
        }
        assert_eq!(l.len(), MAX_ENTRIES);
        assert_eq!(l[0].ts_ms, MAX_ENTRIES as u64 + 9);
    }

    #[test]
    fn wrap_records_each_run_with_errors_and_forwards_events() {
        let dir = std::env::temp_dir().join(format!("rclonehub-hist-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("history.json");
        let seen = Arc::new(Mutex::new(0));
        let s = seen.clone();
        let inner: crate::desktop::Emit = Arc::new(move |_, _| *s.lock().unwrap() += 1);
        let emit = wrap_to(inner, "a → b".into(), "sync", Some(path.clone()));

        emit("sync-state", json!({"id": 1, "state": "running"}));
        emit("sync-progress", json!({"id": 1, "kind": "log", "line": "[ERROR] boom"}));
        emit("sync-progress", json!({"id": 1, "kind": "log", "line": "[info] fine"}));
        emit("sync-state", json!({"id": 1, "state": "idle-error"}));
        emit("sync-state", json!({"id": 1, "state": "running"}));
        emit("sync-state", json!({"id": 1, "state": "done"}));

        let l = load(&path);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].result, "ok");
        assert!(l[0].errors.is_empty()); // 前の実行のエラーは持ち越さない
        assert_eq!(l[1].result, "failed");
        assert_eq!(l[1].errors, vec!["[ERROR] boom"]);
        assert_eq!(l[1].title, "a → b");
        assert_eq!(*seen.lock().unwrap(), 6);
    }
}
