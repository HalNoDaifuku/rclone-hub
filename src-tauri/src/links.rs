//! このアプリで作った共有リンクの記録(デスクトップ専用)。
//! rclone には「作成済みリンクの一覧」を取る方法がないので、作ったときにここへ控えを残す。

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

const MAX_ENTRIES: usize = 500;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LinkRecord {
    pub id: u64,
    pub remote: String,
    pub path: String,
    pub url: String,
    pub created_ms: u64,
    /// 有効期限(UNIXミリ秒)。期限なし(またはサービスの既定)は None
    pub expires_ms: Option<u64>,
}

static PATH: Mutex<Option<PathBuf>> = Mutex::new(None);
static LOCK: Mutex<()> = Mutex::new(());

pub fn init(app: &AppHandle) {
    if let Ok(dir) = app.path().app_config_dir() {
        if let Ok(mut g) = PATH.lock() {
            *g = Some(dir.join("links.json"));
        }
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn load(path: &Path) -> Vec<LinkRecord> {
    std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save(path: &Path, list: &[LinkRecord]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string(list).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

/// 同じ場所のリンクは新しいものに置き換えて、先頭(新しい順)に追加する
pub fn add(list: &mut Vec<LinkRecord>, rec: LinkRecord) {
    list.retain(|r| !(r.remote == rec.remote && r.path == rec.path));
    list.insert(0, rec);
    list.truncate(MAX_ENTRIES);
}

pub fn remove_for(list: &mut Vec<LinkRecord>, remote: &str, path: &str) {
    list.retain(|r| !(r.remote == remote && r.path == path));
}

fn path() -> Option<PathBuf> {
    PATH.lock().ok().and_then(|g| g.clone())
}

/// リンクを作ったときに控える。失敗してもリンク作成自体は成功扱いにする。
pub fn record(remote: &str, path_in_remote: &str, url: &str, expire: &str) {
    record_to(path(), remote, path_in_remote, url, expire);
}

pub fn record_to(file: Option<PathBuf>, remote: &str, path_in_remote: &str, url: &str, expire: &str) {
    let Some(file) = file else { return };
    let _g = LOCK.lock();
    let mut list = load(&file);
    let now = now_ms();
    let expires_ms = crate::types::duration_secs(expire).map(|s| now + s * 1000);
    let id = list.iter().map(|r| r.id).max().unwrap_or(0).max(now) + 1;
    add(
        &mut list,
        LinkRecord { id, remote: remote.into(), path: path_in_remote.into(), url: url.into(), created_ms: now, expires_ms },
    );
    let _ = save(&file, &list);
}

/// 無効にしたときに、控えも消す
pub fn forget(remote: &str, path_in_remote: &str) {
    forget_from(path(), remote, path_in_remote);
}

pub fn forget_from(file: Option<PathBuf>, remote: &str, path_in_remote: &str) {
    let Some(file) = file else { return };
    let _g = LOCK.lock();
    let mut list = load(&file);
    remove_for(&mut list, remote, path_in_remote);
    let _ = save(&file, &list);
}

#[tauri::command(async)]
pub fn list_links() -> Vec<LinkRecord> {
    path().map(|p| load(&p)).unwrap_or_default()
}

/// 控えだけを消す(リンク自体は無効にならない)
#[tauri::command(async)]
pub fn remove_link_record(id: u64) -> Result<(), String> {
    let Some(file) = path() else { return Ok(()) };
    let _g = LOCK.lock().map_err(|_| "ロックに失敗しました".to_string())?;
    let mut list = load(&file);
    list.retain(|r| r.id != id);
    save(&file, &list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_replace_forget_roundtrip() {
        let dir = std::env::temp_dir().join(format!("rclonehub-links-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let f = dir.join("links.json");

        record_to(Some(f.clone()), "gd", "a/x.txt", "https://u/1", "1h");
        record_to(Some(f.clone()), "gd", "b.txt", "https://u/2", "");
        record_to(Some(f.clone()), "gd", "a/x.txt", "https://u/3", ""); // 同じ場所は置き換え
        let l = load(&f);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].url, "https://u/3");
        assert_eq!(l[0].expires_ms, None);
        assert_eq!(l[1].url, "https://u/2");
        assert_ne!(l[0].id, l[1].id);

        record_to(Some(f.clone()), "gd", "c", "https://u/4", "1h");
        let c = &load(&f)[0];
        assert_eq!(c.expires_ms, Some(c.created_ms + 3_600_000));

        forget_from(Some(f.clone()), "gd", "b.txt");
        assert_eq!(load(&f).iter().filter(|r| r.path == "b.txt").count(), 0);
        // 設定先が無い環境(テストなど)では何もしない
        record_to(None, "gd", "z", "u", "");
    }

    #[test]
    fn add_caps_the_list() {
        let mut l = Vec::new();
        for i in 0..(MAX_ENTRIES as u64 + 5) {
            add(&mut l, LinkRecord { id: i, remote: "r".into(), path: format!("p{i}"), url: "u".into(), created_ms: i, expires_ms: None });
        }
        assert_eq!(l.len(), MAX_ENTRIES);
        assert_eq!(l[0].path, format!("p{}", MAX_ENTRIES as u64 + 4));
    }
}
