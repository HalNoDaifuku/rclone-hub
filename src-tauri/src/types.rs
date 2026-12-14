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

#[cfg(test)]
mod tests {
    use super::*;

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
