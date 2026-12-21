//! 写真の自動アップロードで使う、端末に依存しない部分(設定・日付の判定・保存先の組み立て)。
//! 実際のファイル探索とアップロードは mobile.rs が行う。

#![allow(dead_code)] // デスクトップのビルドでは使わないが、テストはどのOSでも動かす

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// 写真の自動アップロードの設定(端末に保存する)
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PhotoSettings {
    /// 自動アップロードを使うか。初期値はオフ
    pub enabled: bool,
    /// アップロード先のリモート名(例: gdrive)
    pub remote: String,
    /// アップロード先のリモート内のフォルダ(空欄ならリモートの直下)。この下に「年/月」を作る
    pub path: String,
    /// 探すフォルダ。相対パスは内部ストレージの直下からのパスとして扱う
    pub folders: Vec<String>,
    /// 動画も対象にするか
    pub include_videos: bool,
}

impl Default for PhotoSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            remote: String::new(),
            path: String::new(),
            folders: vec!["DCIM".to_string(), "Pictures".to_string()],
            include_videos: false,
        }
    }
}

impl PhotoSettings {
    /// 入力の余白や重複を整える。アップロード先のパスの先頭・末尾の `/` は外す。
    pub fn normalize(mut self) -> Self {
        self.remote = self.remote.trim().trim_end_matches(':').to_string();
        self.path = self.path.trim().trim_matches('/').to_string();
        let mut seen = HashSet::new();
        self.folders = self
            .folders
            .iter()
            .map(|f| f.trim().trim_end_matches('/').to_string())
            .filter(|f| !f.is_empty() && !f.contains("..") && seen.insert(f.clone()))
            .collect();
        if self.folders.is_empty() {
            self.folders = PhotoSettings::default().folders;
        }
        self
    }
}

const IMAGE_EXT: &[&str] = &["jpg", "jpeg", "png", "heic", "heif", "webp", "gif", "dng", "avif", "bmp"];
const VIDEO_EXT: &[&str] = &["mp4", "mov", "3gp", "mkv", "webm", "m4v"];

/// アップロード対象のファイル名か。隠しファイル(`.trashed-…` や `.pending-…`)は除く。
pub fn is_photo(name: &str, include_videos: bool) -> bool {
    if name.starts_with('.') {
        return false;
    }
    let ext = match name.rsplit_once('.') {
        Some((_, e)) => e.to_ascii_lowercase(),
        None => return false,
    };
    IMAGE_EXT.contains(&ext.as_str()) || (include_videos && VIDEO_EXT.contains(&ext.as_str()))
}

/// EXIF を持ちうる形式か(先頭を読んで撮影日を調べる)
pub fn may_have_exif(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.ends_with(".jpg") || n.ends_with(".jpeg")
}

// ---------- 日付の判定: EXIF → ファイル名 → 更新日時 ----------

fn valid_ym(y: i32, m: u32) -> bool {
    (1970..=2100).contains(&y) && (1..=12).contains(&m)
}

fn u16_at(b: &[u8], o: usize, le: bool) -> Option<u16> {
    let s = b.get(o..o + 2)?;
    Some(if le { u16::from_le_bytes([s[0], s[1]]) } else { u16::from_be_bytes([s[0], s[1]]) })
}

fn u32_at(b: &[u8], o: usize, le: bool) -> Option<u32> {
    let s = b.get(o..o + 4)?;
    Some(if le {
        u32::from_le_bytes([s[0], s[1], s[2], s[3]])
    } else {
        u32::from_be_bytes([s[0], s[1], s[2], s[3]])
    })
}

/// "YYYY:MM:DD HH:MM:SS" から年と月を取り出す
fn parse_exif_date(s: &[u8]) -> Option<(i32, u32)> {
    if s.len() < 10 {
        return None;
    }
    let t = std::str::from_utf8(&s[..10]).ok()?;
    let y: i32 = t.get(0..4)?.parse().ok()?;
    let m: u32 = t.get(5..7)?.parse().ok()?;
    valid_ym(y, m).then_some((y, m))
}

/// IFD の中から指定タグの値(ASCII の日付 or ポインタ)を探す
fn ifd_find(tiff: &[u8], ifd: usize, tag: u16, le: bool) -> Option<(u16, u32, usize)> {
    let n = u16_at(tiff, ifd, le)? as usize;
    for i in 0..n.min(200) {
        let e = ifd + 2 + i * 12;
        if u16_at(tiff, e, le)? == tag {
            let typ = u16_at(tiff, e + 2, le)?;
            let count = u32_at(tiff, e + 4, le)?;
            return Some((typ, count, e + 8));
        }
    }
    None
}

fn ascii_date_at(tiff: &[u8], (typ, count, val_at): (u16, u32, usize), le: bool) -> Option<(i32, u32)> {
    if typ != 2 || count < 10 {
        return None;
    }
    let off = if count <= 4 { val_at } else { u32_at(tiff, val_at, le)? as usize };
    parse_exif_date(tiff.get(off..off + count as usize)?)
}

/// JPEG の先頭部分から、EXIF の撮影日(年, 月)を取り出す。無ければ None。
pub fn date_from_exif(head: &[u8]) -> Option<(i32, u32)> {
    if head.get(0..2)? != [0xFF, 0xD8] {
        return None;
    }
    let mut pos = 2;
    while pos + 4 <= head.len() {
        if head[pos] != 0xFF {
            return None;
        }
        let marker = head[pos + 1];
        if marker == 0xD9 || marker == 0xDA {
            return None; // 画像データに入った
        }
        let len = u16_at(head, pos + 2, false)? as usize;
        if marker == 0xE1 && head.get(pos + 4..pos + 10) == Some(b"Exif\0\0") {
            let tiff = head.get(pos + 10..(pos + 2 + len).min(head.len()))?;
            let le = match tiff.get(0..2)? {
                b"II" => true,
                b"MM" => false,
                _ => return None,
            };
            if u16_at(tiff, 2, le)? != 42 {
                return None;
            }
            let ifd0 = u32_at(tiff, 4, le)? as usize;
            // Exif IFD の DateTimeOriginal(0x9003)→ DateTimeDigitized(0x9004)→ IFD0 の DateTime(0x0132)
            if let Some((_, _, at)) = ifd_find(tiff, ifd0, 0x8769, le) {
                let exif_ifd = u32_at(tiff, at, le)? as usize;
                for tag in [0x9003u16, 0x9004] {
                    if let Some(found) = ifd_find(tiff, exif_ifd, tag, le) {
                        if let Some(d) = ascii_date_at(tiff, found, le) {
                            return Some(d);
                        }
                    }
                }
            }
            if let Some(found) = ifd_find(tiff, ifd0, 0x0132, le) {
                return ascii_date_at(tiff, found, le);
            }
            return None;
        }
        pos += 2 + len;
    }
    None
}

/// ファイル名に入っている日付(IMG_20261203_…、PXL_20250315_…、2024-07-09 など)
pub fn date_from_name(name: &str) -> Option<(i32, u32)> {
    let b = name.as_bytes();
    let digit = |i: usize| b.get(i).is_some_and(u8::is_ascii_digit);
    let num = |s: usize, n: usize| -> Option<u32> { name.get(s..s + n)?.parse().ok() };
    let mut i = 0;
    while i < b.len() {
        if digit(i) && (i == 0 || !digit(i - 1)) {
            // YYYYMMDD(前後は数字でない)
            if (0..8).all(|k| digit(i + k)) && !digit(i + 8) {
                if let (Some(y), Some(m), Some(d)) = (num(i, 4), num(i + 4, 2), num(i + 6, 2)) {
                    if valid_ym(y as i32, m) && (1..=31).contains(&d) {
                        return Some((y as i32, m));
                    }
                }
            }
            // YYYY-MM-DD / YYYY_MM_DD / YYYY.MM.DD
            if (0..4).all(|k| digit(i + k))
                && matches!(b.get(i + 4), Some(b'-' | b'_' | b'.'))
                && digit(i + 5)
                && digit(i + 6)
                && matches!(b.get(i + 7), Some(b'-' | b'_' | b'.'))
                && digit(i + 8)
                && digit(i + 9)
            {
                if let (Some(y), Some(m), Some(d)) = (num(i, 4), num(i + 5, 2), num(i + 8, 2)) {
                    if valid_ym(y as i32, m) && (1..=31).contains(&d) {
                        return Some((y as i32, m));
                    }
                }
            }
        }
        i += 1;
    }
    None
}

/// UNIX 秒(UTC)から年と月
pub fn date_from_epoch(secs: i64) -> (i32, u32) {
    let days = secs.div_euclid(86_400);
    // Howard Hinnant の civil_from_days
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y as i32, m as u32)
}

/// 入れる先の「年/月」を決める。EXIF → ファイル名 → 更新日時 の順。
pub fn plan_date(head: &[u8], name: &str, mtime_secs: i64) -> (i32, u32) {
    date_from_exif(head)
        .or_else(|| date_from_name(name))
        .unwrap_or_else(|| date_from_epoch(mtime_secs))
}

/// アップロード先のフォルダ。`base` の下に `2026/12` のように作る。
pub fn dest_dir(base: &str, year: i32, month: u32) -> String {
    let base = base.trim_matches('/');
    let ym = format!("{year:04}/{month:02}");
    if base.is_empty() { ym } else { format!("{base}/{ym}") }
}

/// 同じ場所に同名の別ファイルが来たときの名前(`IMG_1.jpg` → `IMG_1-123.jpg`)
pub fn alt_name(name: &str, stamp: i64) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) => format!("{stem}-{stamp}.{ext}"),
        None => format!("{name}-{stamp}"),
    }
}

/// アップロード済みの印。パス・サイズ・更新時刻が同じなら同じファイルとみなす。
pub fn ledger_key(path: &str, size: u64, mtime_secs: i64) -> String {
    format!("{path}|{size}|{mtime_secs}")
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Ledger {
    pub uploaded: HashSet<String>,
    /// 使った保存先(`2026/12/IMG_1.jpg` など)。別ファイルとの名前の衝突を避けるために覚える
    #[serde(default)]
    pub targets: HashSet<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 指定の日付を DateTimeOriginal に持つ、最小の JPEG(EXIF だけ)を作る
    fn jpeg_with_exif(date: &str, le: bool) -> Vec<u8> {
        let w16 = |v: u16| if le { v.to_le_bytes() } else { v.to_be_bytes() };
        let w32 = |v: u32| if le { v.to_le_bytes() } else { v.to_be_bytes() };
        let mut t = Vec::new();
        t.extend_from_slice(if le { b"II" } else { b"MM" });
        t.extend_from_slice(&w16(42));
        t.extend_from_slice(&w32(8)); // IFD0 の位置
        // IFD0: 1件(ExifIFD へのポインタ)
        t.extend_from_slice(&w16(1));
        t.extend_from_slice(&w16(0x8769));
        t.extend_from_slice(&w16(4));
        t.extend_from_slice(&w32(1));
        t.extend_from_slice(&w32(26)); // ExifIFD の位置
        t.extend_from_slice(&w32(0)); // 次のIFDなし
        assert_eq!(t.len(), 26);
        // ExifIFD: 1件(DateTimeOriginal)
        t.extend_from_slice(&w16(1));
        t.extend_from_slice(&w16(0x9003));
        t.extend_from_slice(&w16(2));
        t.extend_from_slice(&w32(20));
        t.extend_from_slice(&w32(26 + 2 + 12 + 4)); // 文字列の位置
        t.extend_from_slice(&w32(0));
        t.extend_from_slice(date.as_bytes());
        t.push(0);
        let mut out = vec![0xFF, 0xD8, 0xFF, 0xE1];
        out.extend_from_slice(&((t.len() + 8) as u16).to_be_bytes());
        out.extend_from_slice(b"Exif\0\0");
        out.extend_from_slice(&t);
        out.extend_from_slice(&[0xFF, 0xD9]);
        out
    }

    #[test]
    fn exif_date_both_byte_orders() {
        assert_eq!(date_from_exif(&jpeg_with_exif("2026:12:03 10:20:30", true)), Some((2026, 12)));
        assert_eq!(date_from_exif(&jpeg_with_exif("2025:03:15 01:02:03", false)), Some((2025, 3)));
    }

    #[test]
    fn exif_missing_or_broken_is_none() {
        assert_eq!(date_from_exif(b""), None);
        assert_eq!(date_from_exif(b"not a jpeg"), None);
        assert_eq!(date_from_exif(&[0xFF, 0xD8, 0xFF, 0xD9]), None);
        let mut cut = jpeg_with_exif("2026:12:03 10:20:30", true);
        cut.truncate(30);
        assert_eq!(date_from_exif(&cut), None);
        assert_eq!(date_from_exif(&jpeg_with_exif("0000:00:00 00:00:00", true)), None);
    }

    #[test]
    fn name_dates() {
        assert_eq!(date_from_name("PXL_20250315_101010.jpg"), Some((2025, 3)));
        assert_eq!(date_from_name("IMG-20261203-WA0001.jpg"), Some((2026, 12)));
        assert_eq!(date_from_name("Screenshot_2024-07-09-12-00.png"), Some((2024, 7)));
        assert_eq!(date_from_name("2023_01_02 party.jpg"), Some((2023, 1)));
        assert_eq!(date_from_name("IMG_1234.jpg"), None);
        assert_eq!(date_from_name("IMG_20259999.jpg"), None); // 月が不正
        assert_eq!(date_from_name("123456789012.jpg"), None); // 日付ではない長い数字
    }

    #[test]
    fn epoch_dates() {
        assert_eq!(date_from_epoch(0), (1970, 1));
        assert_eq!(date_from_epoch(1_767_225_600), (2026, 1)); // 2026-01-01 00:00:00 UTC
        assert_eq!(date_from_epoch(1_767_225_599), (2025, 12));
        assert_eq!(date_from_epoch(1_709_164_800), (2024, 2)); // 2024-02-29
        assert_eq!(date_from_epoch(1_709_251_200), (2024, 3)); // 2024-03-01
    }

    #[test]
    fn plan_prefers_exif_then_name_then_mtime() {
        let exif = jpeg_with_exif("2026:12:03 10:20:30", true);
        assert_eq!(plan_date(&exif, "PXL_20250315_1.jpg", 0), (2026, 12));
        assert_eq!(plan_date(b"", "PXL_20250315_1.jpg", 0), (2025, 3));
        assert_eq!(plan_date(b"", "IMG_1.jpg", 1_767_225_600), (2026, 1));
    }

    #[test]
    fn dest_dirs_are_zero_padded() {
        assert_eq!(dest_dir("", 2026, 12), "2026/12");
        assert_eq!(dest_dir("", 2025, 3), "2025/03");
        assert_eq!(dest_dir("Photos/", 2025, 3), "Photos/2025/03");
        assert_eq!(dest_dir("/a/b/", 2026, 12), "a/b/2026/12");
    }

    #[test]
    fn photo_names() {
        assert!(is_photo("IMG_1.JPG", false));
        assert!(is_photo("a.heic", false));
        assert!(!is_photo("a.mp4", false));
        assert!(is_photo("a.mp4", true));
        assert!(!is_photo(".trashed-123-IMG_1.jpg", true));
        assert!(!is_photo("notes.txt", true));
        assert!(!is_photo("noext", true));
        assert!(may_have_exif("a.JPEG") && !may_have_exif("a.png"));
    }

    #[test]
    fn settings_default_off_and_normalize() {
        let d = PhotoSettings::default();
        assert!(!d.enabled && !d.include_videos);
        assert_eq!(d.folders, vec!["DCIM", "Pictures"]);
        let n = PhotoSettings {
            enabled: true,
            remote: " gdrive: ".into(),
            path: "/Photos/Phone/".into(),
            folders: vec![" DCIM/ ".into(), "DCIM".into(), "../etc".into(), "".into()],
            include_videos: false,
        }
        .normalize();
        assert_eq!((n.remote.as_str(), n.path.as_str()), ("gdrive", "Photos/Phone"));
        assert_eq!(n.folders, vec!["DCIM"]);
        let empty = PhotoSettings { folders: vec![], ..PhotoSettings::default() }.normalize();
        assert_eq!(empty.folders, vec!["DCIM", "Pictures"]);
        // 保存済みの古い設定(項目が足りない)でも読める
        let parsed: PhotoSettings = serde_json::from_str(r#"{"enabled":true}"#).unwrap();
        assert!(parsed.enabled && parsed.folders.len() == 2);
    }

    #[test]
    fn alt_names_and_keys() {
        assert_eq!(alt_name("IMG_1.jpg", 7), "IMG_1-7.jpg");
        assert_eq!(alt_name("noext", 7), "noext-7");
        assert_ne!(ledger_key("/a/b.jpg", 1, 2), ledger_key("/a/b.jpg", 1, 3));
    }
}
