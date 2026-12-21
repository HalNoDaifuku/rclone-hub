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

/// 写真の日時(撮影した場所の時刻。タイムゾーンは持たない)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhotoTime {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

impl PhotoTime {
    /// アップロード後のファイル名の元: `2026_03_01_23_59_30`
    pub fn stamp(&self) -> String {
        format!(
            "{:04}_{:02}_{:02}_{:02}_{:02}_{:02}",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        )
    }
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

/// "YYYY:MM:DD HH:MM:SS" から日時を取り出す(時刻が読めないときは 00:00:00)
fn parse_exif_date(s: &[u8]) -> Option<PhotoTime> {
    if s.len() < 10 {
        return None;
    }
    let t = std::str::from_utf8(s).ok()?.trim_end_matches('\0');
    let n = |a: usize, b: usize| -> Option<u32> { t.get(a..b)?.parse().ok() };
    let year = n(0, 4)? as i32;
    let month = n(5, 7)?;
    let day = n(8, 10)?;
    if !valid_ym(year, month) || !(1..=31).contains(&day) {
        return None;
    }
    let (hour, minute, second) = match (n(11, 13), n(14, 16), n(17, 19)) {
        (Some(h), Some(mi), Some(se)) if h < 24 && mi < 60 && se < 60 => (h, mi, se),
        _ => (0, 0, 0),
    };
    Some(PhotoTime { year, month, day, hour, minute, second })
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

fn ascii_date_at(tiff: &[u8], (typ, count, val_at): (u16, u32, usize), le: bool) -> Option<PhotoTime> {
    if typ != 2 || count < 10 {
        return None;
    }
    let off = if count <= 4 { val_at } else { u32_at(tiff, val_at, le)? as usize };
    parse_exif_date(tiff.get(off..off + count as usize)?)
}

/// JPEG の先頭部分から、EXIF の撮影日時を取り出す。無ければ None。
pub fn date_from_exif(head: &[u8]) -> Option<PhotoTime> {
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

/// ファイル名に入っている日時(IMG_20261203_101010、PXL_20250315_101010123、2024-07-09-12-00-05 など)。
/// 日付だけで時刻が無い名前は、時刻を 00:00:00 にして返す(2つめの値が false)。
pub fn date_from_name(name: &str) -> Option<(PhotoTime, bool)> {
    let b = name.as_bytes();
    let digit = |i: usize| b.get(i).is_some_and(u8::is_ascii_digit);
    let num = |s: usize, n: usize| -> Option<u32> { name.get(s..s + n)?.parse().ok() };
    let sep = |i: usize| matches!(b.get(i), Some(b'-' | b'_' | b'.' | b' '));
    // 位置 i(区切りは1つ読み飛ばす)から HHMMSS または HH?MM?SS が続くとき、その時刻
    let time_at = |i: usize| -> Option<(u32, u32, u32)> {
        let i = if sep(i) { i + 1 } else { i };
        let t = if (0..6).all(|k| digit(i + k)) {
            (num(i, 2)?, num(i + 2, 2)?, num(i + 4, 2)?)
        } else if (0..2).all(|k| digit(i + k))
            && sep(i + 2)
            && (0..2).all(|k| digit(i + 3 + k))
            && sep(i + 5)
            && (0..2).all(|k| digit(i + 6 + k))
        {
            (num(i, 2)?, num(i + 3, 2)?, num(i + 6, 2)?)
        } else {
            return None;
        };
        (t.0 < 24 && t.1 < 60 && t.2 < 60).then_some(t)
    };
    let mut i = 0;
    while i < b.len() {
        if !digit(i) || (i > 0 && digit(i - 1)) {
            i += 1;
            continue;
        }
        let run = (0..).take_while(|k| digit(i + k)).count();
        // (年, 月, 日, 日付の次の位置, 時刻つきの連続した数字か)
        let found = if run == 8 || run >= 14 {
            Some((num(i, 4), num(i + 4, 2), num(i + 6, 2), i + 8, run >= 14))
        } else if run == 4
            && matches!(b.get(i + 4), Some(b'-' | b'_' | b'.'))
            && digit(i + 5)
            && digit(i + 6)
            && matches!(b.get(i + 7), Some(b'-' | b'_' | b'.'))
            && digit(i + 8)
            && digit(i + 9)
        {
            Some((num(i, 4), num(i + 5, 2), num(i + 8, 2), i + 10, false))
        } else {
            None
        };
        if let Some((Some(y), Some(m), Some(d), after, glued)) = found {
            if valid_ym(y as i32, m) && (1..=31).contains(&d) {
                let time = if glued {
                    let (h, mi, se) = (num(after, 2)?, num(after + 2, 2)?, num(after + 4, 2)?);
                    (h < 24 && mi < 60 && se < 60).then_some((h, mi, se))
                } else {
                    time_at(after)
                };
                let (hour, minute, second) = time.unwrap_or((0, 0, 0));
                let t = PhotoTime { year: y as i32, month: m, day: d, hour, minute, second };
                return Some((t, time.is_some()));
            }
        }
        i += run.max(1);
    }
    None
}

/// UNIX 秒に、端末の UTC からの差(分)を足して、現地の日時にする
pub fn time_from_epoch(secs: i64, tz_offset_minutes: i32) -> PhotoTime {
    let secs = secs + i64::from(tz_offset_minutes) * 60;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Howard Hinnant の civil_from_days
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    PhotoTime {
        year: y as i32,
        month: m as u32,
        day: d as u32,
        hour: (rem / 3600) as u32,
        minute: (rem % 3600 / 60) as u32,
        second: (rem % 60) as u32,
    }
}

/// 写真の日時を決める。EXIF → ファイル名 → 更新日時 の順。
/// ファイル名に日付だけあるときは、時刻は更新日時から借りる。
/// `tz_offset_minutes` は端末の UTC からの差(日本なら 540)。更新日時を現地の時刻にするのに使う。
pub fn plan_time(head: &[u8], name: &str, mtime_secs: i64, tz_offset_minutes: i32) -> PhotoTime {
    if let Some(t) = date_from_exif(head) {
        return t;
    }
    let local = time_from_epoch(mtime_secs, tz_offset_minutes);
    match date_from_name(name) {
        Some((t, true)) => t,
        Some((t, false)) => PhotoTime { hour: local.hour, minute: local.minute, second: local.second, ..t },
        None => local,
    }
}

/// アップロード先のフォルダ。`base` の下に `2026/12` のように作る。
pub fn dest_dir(base: &str, year: i32, month: u32) -> String {
    let base = base.trim_matches('/');
    let ym = format!("{year:04}/{month:02}");
    if base.is_empty() { ym } else { format!("{base}/{ym}") }
}

/// アップロード後のファイル名: `2026_03_01_23_59_30.jpg`。
/// `n` が 1 以上のときは同じ秒の別ファイル用に `2026_03_01_23_59_30_1.jpg` のように番号を付ける。
/// 拡張子は元のファイル名のものを小文字にして使う。
pub fn upload_name(t: &PhotoTime, original: &str, n: u32) -> String {
    let ext = original.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    let base = if n == 0 { t.stamp() } else { format!("{}_{n}", t.stamp()) };
    if ext.is_empty() { base } else { format!("{base}.{ext}") }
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

    fn pt(year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> PhotoTime {
        PhotoTime { year, month, day, hour, minute, second }
    }

    #[test]
    fn exif_date_both_byte_orders() {
        assert_eq!(date_from_exif(&jpeg_with_exif("2026:12:03 10:20:30", true)), Some(pt(2026, 12, 3, 10, 20, 30)));
        assert_eq!(date_from_exif(&jpeg_with_exif("2025:03:15 01:02:03", false)), Some(pt(2025, 3, 15, 1, 2, 3)));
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
    fn name_dates_and_times() {
        assert_eq!(date_from_name("PXL_20250315_101010123.jpg"), Some((pt(2025, 3, 15, 10, 10, 10), true)));
        assert_eq!(date_from_name("IMG_20261203_235930.jpg"), Some((pt(2026, 12, 3, 23, 59, 30), true)));
        assert_eq!(date_from_name("20250315101010.jpg"), Some((pt(2025, 3, 15, 10, 10, 10), true)));
        assert_eq!(date_from_name("IMG-20261203-WA0001.jpg"), Some((pt(2026, 12, 3, 0, 0, 0), false)));
        assert_eq!(date_from_name("Screenshot_2024-07-09-12-00.png"), Some((pt(2024, 7, 9, 0, 0, 0), false)));
        assert_eq!(date_from_name("2024-07-09-12-00-05.png"), Some((pt(2024, 7, 9, 12, 0, 5), true)));
        assert_eq!(date_from_name("2023_01_02 party.jpg"), Some((pt(2023, 1, 2, 0, 0, 0), false)));
        assert_eq!(date_from_name("IMG_1234.jpg"), None);
        assert_eq!(date_from_name("IMG_20259999.jpg"), None); // 月が不正
        assert_eq!(date_from_name("123456789012.jpg"), None); // 日付ではない長い数字
        assert_eq!(date_from_name("IMG_20261203_256199.jpg"), Some((pt(2026, 12, 3, 0, 0, 0), false))); // 不正な時刻は使わない
    }

    #[test]
    fn epoch_with_timezone() {
        assert_eq!(time_from_epoch(0, 0), pt(1970, 1, 1, 0, 0, 0));
        assert_eq!(time_from_epoch(1_767_225_600, 0), pt(2026, 1, 1, 0, 0, 0)); // 2026-01-01 00:00:00 UTC
        assert_eq!(time_from_epoch(1_767_225_599, 0), pt(2025, 12, 31, 23, 59, 59));
        assert_eq!(time_from_epoch(1_767_225_599, 540), pt(2026, 1, 1, 8, 59, 59)); // 日本時間(UTC+9)
        assert_eq!(time_from_epoch(1_709_164_800, 0), pt(2024, 2, 29, 0, 0, 0));
        assert_eq!(time_from_epoch(1_709_251_200, 0), pt(2024, 3, 1, 0, 0, 0));
        assert_eq!(time_from_epoch(1_709_251_200, -300), pt(2024, 2, 29, 19, 0, 0)); // 西側の時差
    }

    #[test]
    fn plan_prefers_exif_then_name_then_mtime() {
        let exif = jpeg_with_exif("2026:12:03 10:20:30", true);
        assert_eq!(plan_time(&exif, "PXL_20250315_101010.jpg", 0, 540), pt(2026, 12, 3, 10, 20, 30));
        assert_eq!(plan_time(b"", "PXL_20250315_101010.jpg", 0, 540), pt(2025, 3, 15, 10, 10, 10));
        // 日付だけの名前は、時刻を更新日時(現地)から借りる
        assert_eq!(plan_time(b"", "IMG-20250315-WA0001.jpg", 1_767_225_599, 540), pt(2025, 3, 15, 8, 59, 59));
        assert_eq!(plan_time(b"", "IMG_1.jpg", 1_767_225_599, 540), pt(2026, 1, 1, 8, 59, 59));
    }

    #[test]
    fn upload_names_use_the_timestamp() {
        let t = pt(2026, 3, 1, 23, 59, 30);
        assert_eq!(t.stamp(), "2026_03_01_23_59_30");
        assert_eq!(upload_name(&t, "PXL_20260301_235930123.jpg", 0), "2026_03_01_23_59_30.jpg");
        assert_eq!(upload_name(&t, "IMG_1.JPEG", 0), "2026_03_01_23_59_30.jpeg");
        assert_eq!(upload_name(&t, "IMG_1.jpg", 2), "2026_03_01_23_59_30_2.jpg");
        assert_eq!(upload_name(&t, "noext", 0), "2026_03_01_23_59_30");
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
    fn ledger_keys() {
        assert_ne!(ledger_key("/a/b.jpg", 1, 2), ledger_key("/a/b.jpg", 1, 3));
    }
}
