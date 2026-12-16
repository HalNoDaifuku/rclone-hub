use serde::{Deserialize, Serialize};

/// ブラウズ画面に返すファイル情報(デスクトップ/モバイル共通)
#[derive(Debug, Serialize, Deserialize)]
pub struct RcloneFile {
    #[serde(rename = "Name")]
    pub name: String,
    #[serde(rename = "Size")]
    pub size: i64,
    #[serde(rename = "IsDir")]
    pub is_dir: bool,
    #[serde(rename = "ModTime", default)]
    pub mod_time: String,
}

/// リモートの名前と種類(drive, s3, sftp など)。認証情報などは含めない。
#[derive(Debug, Serialize, PartialEq)]
pub struct RemoteInfo {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
}

/// `rclone config dump` / rc の `config/dump` の結果(名前→設定)から一覧を作る
pub fn remotes_from_dump(dump: &serde_json::Value) -> Vec<RemoteInfo> {
    let mut list: Vec<RemoteInfo> = dump
        .as_object()
        .map(|m| {
            m.iter()
                .map(|(name, conf)| RemoteInfo {
                    name: name.clone(),
                    kind: conf.get("type").and_then(|t| t.as_str()).unwrap_or("").to_string(),
                })
                .collect()
        })
        .unwrap_or_default();
    list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    list
}

/// 容量情報(バイト)。リモートによっては一部しか分からない。
#[derive(Debug, Serialize, PartialEq, Default)]
pub struct About {
    pub total: Option<i64>,
    pub used: Option<i64>,
    pub free: Option<i64>,
}

/// `rclone about --json` / rc の `operations/about` の結果から作る
pub fn about_from_json(v: &serde_json::Value) -> About {
    let n = |k: &str| v.get(k).and_then(|x| x.as_i64());
    About { total: n("total"), used: n("used"), free: n("free") }
}

/// 同期のオプション(プロファイルに保存し、rcloneの引数に変換する)
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct SyncOptions {
    /// "sync"(同期先を同期元に合わせる・不要なファイルは削除) / "copy"(追加・更新だけで削除しない)。空は sync
    #[serde(default)]
    pub mode: String,
    /// 実際には変更せず、何が起きるかだけ確認する
    #[serde(default)]
    pub dry_run: bool,
    /// 転送速度の上限。例: "2M"(2MiB/秒)。空なら無制限
    #[serde(default)]
    pub bwlimit: String,
    /// 除外するパターン(1行1つ)。例: "*.tmp" "node_modules/**"
    #[serde(default)]
    pub excludes: Vec<String>,
    /// 一定間隔(秒)で繰り返し同期する。0なら繰り返さない(変更検知とは併用可)
    #[serde(default)]
    pub interval_secs: u32,
}

impl SyncOptions {
    /// 不正な値を弾き、整形する
    pub fn normalize(&mut self) -> Result<(), String> {
        self.mode = match self.mode.trim() {
            "" | "sync" => "sync".to_string(),
            "copy" => "copy".to_string(),
            other => return Err(format!("不明な同期方式です: {other}")),
        };
        self.bwlimit = self.bwlimit.trim().to_string();
        if !self.bwlimit.is_empty() && !valid_bwlimit(&self.bwlimit) {
            return Err("速度制限は「2M」「500K」のように数字+単位(B/K/M/G)で入力してください".to_string());
        }
        if self.interval_secs != 0 && !(1..=7 * 24 * 3600).contains(&self.interval_secs) {
            return Err("実行間隔は1秒〜7日の範囲で指定してください".to_string());
        }
        self.excludes = self
            .excludes
            .iter()
            .map(|e| e.trim().to_string())
            .filter(|e| !e.is_empty())
            .collect();
        Ok(())
    }

    pub fn subcommand(&self) -> &'static str {
        if self.mode == "copy" {
            "copy"
        } else {
            "sync"
        }
    }

    /// サブコマンドの後ろに付ける追加引数
    pub fn extra_args(&self) -> Vec<String> {
        let mut a = Vec::new();
        if self.dry_run {
            a.push("--dry-run".to_string());
        }
        if !self.bwlimit.is_empty() {
            a.push(format!("--bwlimit={}", self.bwlimit));
        }
        for e in &self.excludes {
            a.push(format!("--exclude={e}"));
        }
        a
    }
}

pub fn valid_bwlimit(s: &str) -> bool {
    let digits_end = s.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(s.len());
    let (num, unit) = s.split_at(digits_end);
    !num.is_empty()
        && num.parse::<f64>().map(|v| v > 0.0).unwrap_or(false)
        && matches!(unit, "" | "b" | "B" | "k" | "K" | "M" | "G" | "T" | "P")
}

/// 検索: `rclone lsf -R` の1行(パス)が、検索語(大文字小文字を区別しない)に一致するか。
/// 一致対象は名前の部分だけ(フォルダ名の途中でも、末尾の `/` は無視)。
pub fn search_hit(line: &str, query_lower: &str) -> bool {
    let name = base_name(line);
    !name.is_empty() && name.to_lowercase().contains(query_lower)
}

/// ドライランで「実際にはしなかった操作」の集計
#[derive(Debug, Default, PartialEq)]
pub struct DryRunSummary {
    pub copy: u32,
    pub delete: u32,
    pub other: u32,
}

impl DryRunSummary {
    /// rclone のログ1行(msg部分)を数える。ドライランの行でなければ無視する。
    pub fn note(&mut self, msg: &str) {
        if !msg.contains("as --dry-run is set") {
            return;
        }
        let Some(pos) = msg.find("Skipped ") else { return };
        let action = msg[pos + 8..].split_whitespace().next().unwrap_or("");
        match action {
            "copy" | "update" if !msg.contains("modification time") => self.copy += 1,
            "delete" | "remove" => self.delete += 1,
            _ => self.other += 1,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.copy == 0 && self.delete == 0 && self.other == 0
    }

    pub fn render(&self) -> String {
        if self.is_empty() {
            return "[summary] ドライラン結果: 変更はありません".to_string();
        }
        format!(
            "[summary] ドライラン結果: 追加・更新 {} 件 / 削除 {} 件 / その他 {} 件(実際には何も変更していません)",
            self.copy, self.delete, self.other
        )
    }
}

/// 共有リンクを作るときの設定
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct LinkOptions {
    /// 有効期限(rcloneの時間表記。例: "1h" "7d" "1h30m")。空なら期限なし(サービスの既定)
    #[serde(default)]
    pub expire: String,
    /// true なら、作る代わりに既存のリンクを無効にする
    #[serde(default)]
    pub unlink: bool,
}

/// "7d" "1h30m" のような期間表記か(数字+単位の並び)
pub fn valid_duration(s: &str) -> bool {
    let mut rest = s;
    if rest.is_empty() {
        return false;
    }
    while !rest.is_empty() {
        let digits = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        if digits == 0 || digits == rest.len() {
            return false; // 数字がない、または単位がない
        }
        rest = &rest[digits..];
        let unit = ["ms", "s", "m", "h", "d", "w", "M", "y"].iter().find(|u| rest.starts_with(**u));
        match unit {
            Some(u) => rest = &rest[u.len()..],
            None => return false,
        }
    }
    true
}

/// 期間表記を秒にする(月=30日、年=365日。1秒未満は切り上げ)。不正なら None
pub fn duration_secs(s: &str) -> Option<u64> {
    if !valid_duration(s) {
        return None;
    }
    let mut rest = s;
    let mut total_ms: u64 = 0;
    while !rest.is_empty() {
        let digits = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        let n: u64 = rest[..digits].parse().ok()?;
        rest = &rest[digits..];
        let (unit, ms) = [("ms", 1u64), ("s", 1000), ("m", 60_000), ("h", 3_600_000), ("d", 86_400_000), ("w", 604_800_000), ("M", 2_592_000_000), ("y", 31_536_000_000)]
            .into_iter()
            .find(|(u, _)| rest.starts_with(u))?;
        rest = &rest[unit.len()..];
        total_ms = total_ms.checked_add(n.checked_mul(ms)?)?;
    }
    Some(total_ms.div_ceil(1000))
}

impl LinkOptions {
    pub fn normalize(&mut self) -> Result<(), String> {
        self.expire = self.expire.trim().to_string();
        if self.unlink {
            self.expire.clear();
        } else if !self.expire.is_empty() && !valid_duration(&self.expire) {
            return Err("有効期限は「1h」「7d」「1h30m」のように数字+単位(s/m/h/d/w/M/y)で入力してください".to_string());
        }
        Ok(())
    }

    /// `rclone link` の追加引数
    pub fn extra_args(&self) -> Vec<String> {
        let mut a = Vec::new();
        if self.unlink {
            a.push("--unlink".to_string());
        } else if !self.expire.is_empty() {
            a.push(format!("--expire={}", self.expire));
        }
        a
    }
}

/// フォルダの合計サイズ
#[derive(Debug, Serialize, PartialEq, Default)]
pub struct SizeInfo {
    pub count: i64,
    pub bytes: i64,
}

pub fn size_from_json(v: &serde_json::Value) -> SizeInfo {
    SizeInfo {
        count: v.get("count").and_then(|x| x.as_i64()).unwrap_or(0),
        bytes: v.get("bytes").and_then(|x| x.as_i64()).unwrap_or(0),
    }
}

fn trim_slash(p: &str) -> &str {
    p.trim_end_matches('/')
}

/// "a/b/c" の最後の名前
pub fn base_name(path: &str) -> &str {
    trim_slash(path).rsplit('/').next().unwrap_or("")
}

fn parent_of(path: &str) -> &str {
    let p = trim_slash(path);
    match p.rfind('/') {
        Some(0) => "/",
        Some(i) => &p[..i],
        None => "",
    }
}

/// コピー/移動の貼り付け先での名前を決める。問題があるときはエラーを返す。
/// - 同じ場所へ移動 → エラー
/// - 同じ場所へコピー → 「名前 (コピー).拡張子」
/// - フォルダを自分自身の中へ → エラー
pub fn plan_paste(
    src_remote: &str,
    src_path: &str,
    dst_remote: &str,
    dst_dir: &str,
    is_dir: bool,
    do_move: bool,
) -> Result<String, String> {
    let name = base_name(src_path);
    if name.is_empty() {
        return Err("コピー元の名前が不正です".to_string());
    }
    let same_remote = src_remote == dst_remote;
    if same_remote && is_dir {
        let src = trim_slash(src_path);
        let dst = trim_slash(dst_dir);
        if dst == src || dst.starts_with(&format!("{src}/")) {
            return Err("フォルダを自分自身の中には貼り付けられません".to_string());
        }
    }
    if same_remote && trim_slash(parent_of(src_path)) == trim_slash(dst_dir) {
        if do_move {
            return Err("移動先が元と同じ場所です".to_string());
        }
        let (stem, ext) = match name.rfind('.') {
            Some(i) if i > 0 && !is_dir => (&name[..i], &name[i..]),
            _ => (name, ""),
        };
        return Ok(format!("{stem} (コピー){ext}"));
    }
    Ok(name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_paste_rules() {
        // 別の場所へのコピー/移動は元の名前のまま
        assert_eq!(plan_paste("a", "x/f.txt", "b", "y", false, false).unwrap(), "f.txt");
        assert_eq!(plan_paste("a", "x/f.txt", "a", "y", false, true).unwrap(), "f.txt");
        // 同じ場所にコピー → (コピー) を付ける。移動はエラー
        assert_eq!(plan_paste("a", "x/f.txt", "a", "x", false, false).unwrap(), "f (コピー).txt");
        assert_eq!(plan_paste("a", "x/dir", "a", "x/", true, false).unwrap(), "dir (コピー)");
        assert_eq!(plan_paste("a", "f.txt", "a", "", false, false).unwrap(), "f (コピー).txt");
        assert!(plan_paste("a", "x/f.txt", "a", "x", false, true).is_err());
        // フォルダを自分自身の中へ
        assert!(plan_paste("a", "x/dir", "a", "x/dir", true, false).is_err());
        assert!(plan_paste("a", "x/dir", "a", "x/dir/sub", true, true).is_err());
        // 別のリモートなら同じパスでも問題ない
        assert_eq!(plan_paste("a", "x/dir", "b", "x/dir", true, false).unwrap(), "dir");
        // 名前の前に似た名前があっても誤判定しない(x/dir2 は x/dir の中ではない)
        assert_eq!(plan_paste("a", "x/dir", "a", "x/dir2", true, false).unwrap(), "dir");
        assert!(plan_paste("a", "/", "a", "x", true, false).is_err());
    }

    #[test]
    fn dry_run_summary_counts_actions() {
        let mut d = DryRunSummary::default();
        assert!(d.is_empty());
        d.note("a.txt: Skipped copy as --dry-run is set (size 5)");
        d.note("b.txt: Skipped copy as --dry-run is set (size 7)");
        d.note("old.txt: Skipped delete as --dry-run is set");
        d.note("dir: Skipped make directory as --dry-run is set");
        d.note("c.txt: Skipped set modification time as --dry-run is set");
        d.note("普通のログ");
        assert_eq!(d, DryRunSummary { copy: 2, delete: 1, other: 2 });
        assert!(d.render().contains("追加・更新 2 件 / 削除 1 件"));
        assert!(DryRunSummary::default().render().contains("変更はありません"));
    }

    #[test]
    fn link_options_validate_and_build_args() {
        for ok in ["1h", "7d", "1h30m", "90s", "2w", "500ms", "1y"] {
            assert!(valid_duration(ok), "{ok}");
        }
        for bad in ["", "h", "7", "7x", "1h30", "-1h", "1 h", "1h m"] {
            assert!(!valid_duration(bad), "{bad}");
        }
        let mut o = LinkOptions { expire: " 7d ".into(), unlink: false };
        o.normalize().unwrap();
        assert_eq!(o.extra_args(), vec!["--expire=7d"]);
        let mut o = LinkOptions { expire: "bad".into(), unlink: false };
        assert!(o.normalize().is_err());
        // 無効化のときは期限を無視する
        let mut o = LinkOptions { expire: "bad".into(), unlink: true };
        o.normalize().unwrap();
        assert_eq!(o.extra_args(), vec!["--unlink"]);
        assert!(LinkOptions::default().extra_args().is_empty());
    }

    #[test]
    fn duration_secs_parses_units() {
        assert_eq!(duration_secs("90s"), Some(90));
        assert_eq!(duration_secs("1h30m"), Some(5400));
        assert_eq!(duration_secs("7d"), Some(604_800));
        assert_eq!(duration_secs("1500ms"), Some(2));
        assert_eq!(duration_secs("soon"), None);
        assert_eq!(duration_secs("99999999999999y"), None);
    }

    #[test]
    fn search_hit_matches_name_only() {
        assert!(search_hit("a/b/Report.PDF", "report"));
        assert!(search_hit("a/報告書/", "報告"));
        assert!(!search_hit("report/other.txt", "report")); // 親フォルダ名には反応しない
        assert!(!search_hit("", "x"));
    }

    #[test]
    fn sync_options_normalize_and_args() {
        let mut o = SyncOptions::default();
        o.normalize().unwrap();
        assert_eq!(o.subcommand(), "sync");
        assert!(o.extra_args().is_empty());

        let mut o = SyncOptions {
            mode: "copy".into(),
            dry_run: true,
            bwlimit: " 2M ".into(),
            excludes: vec![" *.tmp ".into(), "".into(), "a/**".into()],
            interval_secs: 60,
        };
        o.normalize().unwrap();
        assert_eq!(o.subcommand(), "copy");
        assert_eq!(o.extra_args(), vec!["--dry-run", "--bwlimit=2M", "--exclude=*.tmp", "--exclude=a/**"]);

        for bad in ["fast", "0", "-1M", "2X", "M"] {
            let mut o = SyncOptions { bwlimit: bad.into(), ..Default::default() };
            assert!(o.normalize().is_err(), "{bad}");
        }
        let mut o = SyncOptions { interval_secs: 999_999_999, ..Default::default() };
        assert!(o.normalize().is_err());
        let mut o = SyncOptions { mode: "delete".into(), ..Default::default() };
        assert!(o.normalize().is_err());
        // 古い保存データ(項目なし)も読める
        let o: SyncOptions = serde_json::from_str("{}").unwrap();
        assert_eq!(o, SyncOptions::default());
    }

    #[test]
    fn size_from_json_defaults_to_zero() {
        assert_eq!(size_from_json(&serde_json::json!({"count": 3, "bytes": 99})), SizeInfo { count: 3, bytes: 99 });
        assert_eq!(size_from_json(&serde_json::json!({})), SizeInfo::default());
    }

    #[test]
    fn about_keeps_known_fields_only() {
        let v = serde_json::json!({"total": 100, "used": 30, "free": 70, "trashed": 5, "other": 1});
        assert_eq!(about_from_json(&v), About { total: Some(100), used: Some(30), free: Some(70) });
        assert_eq!(about_from_json(&serde_json::json!({"used": 7})), About { total: None, used: Some(7), free: None });
        assert_eq!(about_from_json(&serde_json::json!(null)), About::default());
    }

    #[test]
    fn dump_to_remote_list_keeps_only_name_and_type() {
        let dump = serde_json::json!({
            "zeta": {"type": "s3", "secret_access_key": "SECRET"},
            "Alpha": {"type": "drive", "token": "SECRET"},
            "bare": {}
        });
        let list = remotes_from_dump(&dump);
        let names: Vec<_> = list.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["Alpha", "bare", "zeta"]);
        assert_eq!(list[0].kind, "drive");
        assert_eq!(list[1].kind, "");
        let json = serde_json::to_string(&list).unwrap();
        assert!(!json.contains("SECRET"));
    }
}
