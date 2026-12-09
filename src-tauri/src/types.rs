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
