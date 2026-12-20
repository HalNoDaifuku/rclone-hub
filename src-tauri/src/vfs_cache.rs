//! マウントのキャッシュ(rcloneのVFSキャッシュ)の使用量の表示と消去(デスクトップ専用)。

use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::State;

use crate::desktop::{rclone_cmd, MountState};

#[derive(Debug, Serialize, PartialEq)]
pub struct CacheInfo {
    pub dir: String,
    pub bytes: u64,
}

/// `rclone config paths` の出力から「Cache dir」の行を取り出す
pub fn parse_cache_dir(output: &str) -> Option<String> {
    output
        .lines()
        .find_map(|l| l.strip_prefix("Cache dir:"))
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// フォルダの合計サイズ(読めない所は数えない)
pub fn dir_size(p: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(p) else { return 0 };
    rd.flatten()
        .map(|e| match e.metadata() {
            Ok(m) if m.is_dir() => dir_size(&e.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}

/// rcloneがVFSキャッシュとして使う場所(キャッシュフォルダの下の vfs と vfsMeta だけ)
fn vfs_dirs(cache_dir: &Path) -> [PathBuf; 2] {
    [cache_dir.join("vfs"), cache_dir.join("vfsMeta")]
}

fn resolve_cache_dir() -> Result<PathBuf, String> {
    let st = crate::settings::current();
    if !st.cache_dir.trim().is_empty() {
        return Ok(PathBuf::from(st.cache_dir.trim()));
    }
    let out = rclone_cmd()
        .args(["config", "paths"])
        .output()
        .map_err(|e| format!("rcloneの実行に失敗しました: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    parse_cache_dir(&String::from_utf8_lossy(&out.stdout)).map(PathBuf::from).ok_or_else(|| "キャッシュの場所を取得できませんでした".to_string())
}

pub fn info_for(cache_dir: &Path) -> CacheInfo {
    CacheInfo { dir: cache_dir.to_string_lossy().to_string(), bytes: vfs_dirs(cache_dir).iter().map(|d| dir_size(d)).sum() }
}

/// VFSキャッシュだけを消す。戻り値は消したバイト数。
pub fn clear_in(cache_dir: &Path) -> Result<u64, String> {
    let before = info_for(cache_dir).bytes;
    for d in vfs_dirs(cache_dir) {
        match std::fs::remove_dir_all(&d) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{}を消せませんでした: {e}", d.display())),
        }
    }
    Ok(before)
}

#[tauri::command(async)]
pub fn mount_cache_info() -> Result<CacheInfo, String> {
    Ok(info_for(&resolve_cache_dir()?))
}

/// マウント中はキャッシュを使っているので、消せない
#[tauri::command(async)]
pub fn clear_mount_cache(state: State<MountState>) -> Result<u64, String> {
    {
        let mut map = state.0.lock().map_err(|_| "内部状態のロックに失敗しました".to_string())?;
        map.retain(|_, c| matches!(c.try_wait(), Ok(None)));
        if !map.is_empty() {
            return Err("マウント中は消せません。先にアンマウントしてください".to_string());
        }
    }
    clear_in(&resolve_cache_dir()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_cache_dir_from_config_paths() {
        let out = "Config file: /home/u/.config/rclone/rclone.conf\nCache dir:  /home/u/.cache/rclone\nTemp dir:   /tmp\n";
        assert_eq!(parse_cache_dir(out).as_deref(), Some("/home/u/.cache/rclone"));
        assert_eq!(parse_cache_dir("Temp dir: /tmp"), None);
    }

    #[test]
    fn info_and_clear_only_touch_vfs_folders() {
        let root = std::env::temp_dir().join(format!("rclonehub-vfs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("vfs/remote/sub")).unwrap();
        std::fs::create_dir_all(root.join("vfsMeta")).unwrap();
        std::fs::create_dir_all(root.join("other")).unwrap();
        std::fs::write(root.join("vfs/remote/sub/a.bin"), vec![0u8; 1000]).unwrap();
        std::fs::write(root.join("vfsMeta/m"), vec![0u8; 24]).unwrap();
        std::fs::write(root.join("other/keep.txt"), "keep").unwrap();

        assert_eq!(info_for(&root).bytes, 1024);
        assert_eq!(clear_in(&root).unwrap(), 1024);
        assert_eq!(info_for(&root).bytes, 0);
        assert!(root.join("other/keep.txt").exists()); // 関係ないフォルダは触らない
        assert_eq!(clear_in(&root).unwrap(), 0); // 無くてもエラーにしない
        assert_eq!(info_for(&root.join("missing")).bytes, 0);
    }
}
