//! アプリの設定(デスクトップ専用)。設定フォルダの settings.json に保存する。

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock};
use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// rclone 実行ファイルの場所。空なら PATH などから探す
    pub rclone_path: String,
    /// ウィンドウを閉じても終了せず、タスクトレイに残る(常時同期のため)
    pub close_to_tray: bool,
    /// 同期や転送が失敗したときにデスクトップ通知を出す
    pub notify_on_failure: bool,
    /// 同時にいくつのファイルを転送するか(0 = rcloneの既定の4)
    pub transfers: u32,
    /// 全体の転送速度の上限(例: "5M")。空なら無制限。プロファイル側の設定が優先される
    pub bwlimit: String,
    /// マウントのキャッシュの保存先。空ならrcloneの標準の場所
    pub cache_dir: String,
    /// マウントのキャッシュの最大サイズ(例: "10G")。空なら制限なし
    pub cache_max_size: String,
    /// キャッシュを残す期間(例: "1h" "7d")。空ならrcloneの標準(1時間)
    pub cache_max_age: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { rclone_path: String::new(), close_to_tray: true, notify_on_failure: true, transfers: 0, bwlimit: String::new(), cache_dir: String::new(), cache_max_size: String::new(), cache_max_age: String::new() }
    }
}

/// 実行中に参照する現在の設定
static CURRENT: RwLock<Option<Settings>> = RwLock::new(None);
static WRITE_LOCK: Mutex<()> = Mutex::new(());

pub fn current() -> Settings {
    CURRENT.read().ok().and_then(|g| g.clone()).unwrap_or_default()
}

/// 実行ファイルを探す候補フォルダ。
/// macOS/Linux のGUIアプリは PATH が短い(Homebrew のフォルダが入っていない)ので、よくある場所も見る。
fn search_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    #[cfg(not(windows))]
    for extra in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/snap/bin"] {
        dirs.push(PathBuf::from(extra));
    }
    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        let home = PathBuf::from(home);
        dirs.push(home.join("bin"));
        dirs.push(home.join(".local/bin"));
        dirs.push(home.join("scoop/shims"));
    }
    dirs
}

/// フォルダ一覧から実行ファイルを探す(Windows は .exe も試す)
pub fn find_in_dirs(name: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    let candidates: Vec<String> = if cfg!(windows) {
        vec![format!("{name}.exe"), name.to_string()]
    } else {
        vec![name.to_string()]
    };
    for d in dirs {
        for c in &candidates {
            let p = d.join(c);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// 同時転送数の引数。範囲外の値は無視して既定に任せる。
pub fn transfers_arg(n: u32) -> Option<String> {
    (1..=64).contains(&n).then(|| format!("--transfers={n}"))
}

/// 設定の全体共通オプション(同時転送数・速度制限)をrcloneの引数にする
pub fn global_args(s: &Settings) -> Vec<String> {
    let mut a = Vec::new();
    a.extend(transfers_arg(s.transfers));
    let bw = s.bwlimit.trim();
    if !bw.is_empty() && crate::types::valid_bwlimit(bw) {
        a.push(format!("--bwlimit={bw}"));
    }
    a
}

/// 実際に起動するときのコマンド名(設定 > 探して見つかった場所 > "rclone")
pub fn rclone_program() -> String {
    let s = current();
    let configured = s.rclone_path.trim();
    if !configured.is_empty() {
        return configured.to_string();
    }
    find_in_dirs("rclone", &search_dirs())
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| "rclone".to_string())
}

pub fn load(path: &Path) -> Result<Settings, String> {
    match std::fs::read_to_string(path) {
        Ok(t) if t.trim().is_empty() => Ok(Settings::default()),
        Ok(t) => serde_json::from_str(&t).map_err(|e| format!("設定の読み込みに失敗しました: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(e) => Err(format!("設定を読めません: {e}")),
    }
}

pub fn save_to(path: &Path, s: &Settings) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(s).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

fn store_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_config_dir().map_err(|e| e.to_string())?.join("settings.json"))
}

/// 起動時に設定を読み込む(壊れていても起動はできるよう、既定値で続ける)
pub fn init(app: &AppHandle) {
    let loaded = store_path(app).and_then(|p| load(&p)).unwrap_or_default();
    if let Ok(mut g) = CURRENT.write() {
        *g = Some(loaded);
    }
}

#[tauri::command(async)]
pub fn get_settings() -> Settings {
    current()
}

#[tauri::command(async)]
pub fn save_settings(app: AppHandle, settings: Settings) -> Result<Settings, String> {
    let _g = WRITE_LOCK.lock().map_err(|_| "ロックに失敗しました".to_string())?;
    save_to(&store_path(&app)?, &settings)?;
    if let Ok(mut g) = CURRENT.write() {
        *g = Some(settings.clone());
    }
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rclonehub-set-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn finds_executable_in_given_dirs() {
        let a = tmpdir("a");
        let b = tmpdir("b");
        let exe = if cfg!(windows) { "rclone.exe" } else { "rclone" };
        std::fs::write(b.join(exe), "").unwrap();
        assert_eq!(find_in_dirs("rclone", &[a.clone(), b.clone()]), Some(b.join(exe)));
        assert_eq!(find_in_dirs("rclone", &[a]), None);
    }

    #[test]
    fn settings_roundtrip_defaults_and_corrupt() {
        let d = tmpdir("rt");
        let path = d.join("settings.json");
        assert_eq!(load(&path).unwrap(), Settings::default());
        let s = Settings { rclone_path: "/opt/x/rclone".into(), close_to_tray: false, notify_on_failure: false, transfers: 8, bwlimit: "5M".into(), ..Default::default() };
        save_to(&path, &s).unwrap();
        assert_eq!(load(&path).unwrap(), s);
        // 将来の項目が増えても古いファイルを読める / 知らない項目があっても読める
        std::fs::write(&path, r#"{"unknown_future_key": 1}"#).unwrap();
        assert_eq!(load(&path).unwrap(), Settings::default());
        // 古いファイル(新しい項目なし)は既定値(トレイ・通知は有効)で読める
        std::fs::write(&path, r#"{"rclone_path": "/x"}"#).unwrap();
        let old = load(&path).unwrap();
        assert_eq!(old.rclone_path, "/x");
        assert!(old.close_to_tray && old.notify_on_failure);
        std::fs::write(&path, "{ broken").unwrap();
        assert!(load(&path).is_err());
    }

    #[test]
    fn global_args_skip_invalid_values() {
        let s = Settings { transfers: 4, bwlimit: " 2M ".into(), ..Default::default() };
        assert_eq!(global_args(&s), vec!["--transfers=4", "--bwlimit=2M"]);
        let bad = Settings { transfers: 100, bwlimit: "fast".into(), ..Default::default() };
        assert!(global_args(&bad).is_empty());
    }

    #[test]
    fn transfers_arg_only_for_valid_values() {
        assert_eq!(transfers_arg(0), None);
        assert_eq!(transfers_arg(65), None);
        assert_eq!(transfers_arg(8).as_deref(), Some("--transfers=8"));
    }
}
