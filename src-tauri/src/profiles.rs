//! 保存した同期(プロファイル)の読み書き。デスクトップ専用。
//! 設定フォルダの profiles.json に保存する。

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

use crate::types::SyncOptions;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Profile {
    /// 空なら新規。保存時に割り当てる
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub source: String,
    pub dest: String,
    /// 同期元の変更を検知して自動で同期し続ける
    #[serde(default)]
    pub watch: bool,
    /// アプリを起動したときに自動で開始する
    #[serde(default)]
    pub autostart: bool,
    /// 同期方式・ドライラン・速度制限・除外
    #[serde(default)]
    pub options: SyncOptions,
}

/// 保存ファイルを読む。無ければ空。壊れている場合は、上書きして消してしまわないようエラーにする。
pub fn load(path: &Path) -> Result<Vec<Profile>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) if text.trim().is_empty() => Ok(Vec::new()),
        Ok(text) => serde_json::from_str(&text)
            .map_err(|e| format!("保存した同期の読み込みに失敗しました({}): {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("保存した同期を読めません: {e}")),
    }
}

/// 途中で止まっても壊れないよう、一時ファイルに書いてから置き換える
pub fn save_all(path: &Path, list: &[Profile]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("json.tmp");
    let text = serde_json::to_string_pretty(list).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

fn new_id(list: &[Profile]) -> String {
    let base = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    (0u32..)
        .map(|n| format!("p{}", base + n as u128))
        .find(|id| !list.iter().any(|p| &p.id == id))
        .unwrap()
}

/// 追加または更新(idが同じものは置き換え)。保存した内容(idつき)を返す。
pub fn upsert(list: &mut Vec<Profile>, mut p: Profile) -> Result<Profile, String> {
    p.name = p.name.trim().to_string();
    p.source = p.source.trim().to_string();
    p.dest = p.dest.trim().to_string();
    p.options.normalize()?;
    if p.name.is_empty() {
        return Err("名前を入力してください".to_string());
    }
    if p.source.is_empty() || p.dest.is_empty() {
        return Err("同期元と同期先を入力してください".to_string());
    }
    if p.watch && !Path::new(&p.source).is_dir() {
        return Err("変更検知は、同期元がこのパソコン上の既存フォルダのときだけ使えます".to_string());
    }
    if p.id.is_empty() {
        p.id = new_id(list);
        list.push(p.clone());
    } else if let Some(slot) = list.iter_mut().find(|x| x.id == p.id) {
        *slot = p.clone();
    } else {
        return Err("そのプロファイルは見つかりません".to_string());
    }
    Ok(p)
}

pub fn remove(list: &mut Vec<Profile>, id: &str) -> bool {
    let before = list.len();
    list.retain(|p| p.id != id);
    list.len() != before
}

/// 一覧の中で idのものを delta だけ(負で上、正で下へ)動かす。端では止まる。動かせたら true。
pub fn move_by(list: &mut [Profile], id: &str, delta: i32) -> bool {
    let Some(i) = list.iter().position(|p| p.id == id) else { return false };
    let j = (i as i64 + delta as i64).clamp(0, list.len() as i64 - 1) as usize;
    if i == j {
        return false;
    }
    let item = list[i].clone();
    if i < j {
        list[i..=j].rotate_left(1);
    } else {
        list[j..=i].rotate_right(1);
    }
    debug_assert_eq!(list[j].id, item.id);
    true
}

/// 書き出したJSONを取り込む。idは付け直す(同じ内容でも別のプロファイルとして追加)。
/// 変更検知は、このパソコンに同期元フォルダが無ければ切って取り込む。戻り値: (取り込んだ件数, 取り込めなかった理由)
pub fn import_into(list: &mut Vec<Profile>, json: &str) -> Result<(usize, Vec<String>), String> {
    let items: Vec<Profile> =
        serde_json::from_str(json).map_err(|e| format!("読み込めません。書き出した内容を貼り付けてください({e})"))?;
    let mut ok = 0;
    let mut skipped = Vec::new();
    for mut p in items {
        p.id = String::new();
        let label = p.name.clone();
        let mut res = upsert(list, p.clone());
        if res.is_err() && p.watch {
            p.watch = false;
            res = upsert(list, p);
        }
        match res {
            Ok(_) => ok += 1,
            Err(e) => skipped.push(format!("{label}: {e}")),
        }
    }
    Ok((ok, skipped))
}

fn store_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_config_dir().map_err(|e| e.to_string())?.join("profiles.json"))
}

// 同時に書き込んで内容が食い違わないようにする
static WRITE_LOCK: Mutex<()> = Mutex::new(());

#[tauri::command(async)]
pub fn list_profiles(app: AppHandle) -> Result<Vec<Profile>, String> {
    load(&store_path(&app)?)
}

#[tauri::command(async)]
pub fn save_profile(app: AppHandle, profile: Profile) -> Result<Profile, String> {
    let _g = WRITE_LOCK.lock().map_err(|_| "ロックに失敗しました".to_string())?;
    let path = store_path(&app)?;
    let mut list = load(&path)?;
    let saved = upsert(&mut list, profile)?;
    save_all(&path, &list)?;
    Ok(saved)
}

#[tauri::command(async)]
pub fn delete_profile(app: AppHandle, id: String) -> Result<(), String> {
    let _g = WRITE_LOCK.lock().map_err(|_| "ロックに失敗しました".to_string())?;
    let path = store_path(&app)?;
    let mut list = load(&path)?;
    if !remove(&mut list, &id) {
        return Err("そのプロファイルは見つかりません".to_string());
    }
    save_all(&path, &list)
}

#[tauri::command(async)]
pub fn move_profile(app: AppHandle, id: String, delta: i32) -> Result<(), String> {
    let _g = WRITE_LOCK.lock().map_err(|_| "ロックに失敗しました".to_string())?;
    let path = store_path(&app)?;
    let mut list = load(&path)?;
    if move_by(&mut list, &id, delta) {
        save_all(&path, &list)?;
    }
    Ok(())
}

#[tauri::command(async)]
pub fn import_profiles(app: AppHandle, json: String) -> Result<(usize, Vec<String>), String> {
    let _g = WRITE_LOCK.lock().map_err(|_| "ロックに失敗しました".to_string())?;
    let path = store_path(&app)?;
    let mut list = load(&path)?;
    let result = import_into(&mut list, &json)?;
    if result.0 > 0 {
        save_all(&path, &list)?;
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(name: &str) -> Profile {
        Profile {
            id: String::new(),
            name: name.into(),
            source: "remote:a".into(),
            dest: "/tmp/b".into(),
            watch: false,
            autostart: true,
            options: Default::default(),
        }
    }

    fn tmp_file(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rclonehub-prof-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d.join("profiles.json")
    }

    #[test]
    fn missing_file_is_empty_and_roundtrip_works() {
        let path = tmp_file("rt");
        assert_eq!(load(&path).unwrap(), vec![]);
        let mut list = vec![];
        let a = upsert(&mut list, p("バックアップ")).unwrap();
        let b = upsert(&mut list, p("素材")).unwrap();
        assert_ne!(a.id, b.id);
        save_all(&path, &list).unwrap();
        assert_eq!(load(&path).unwrap(), list);
        assert!(!path.with_extension("json.tmp").exists());
    }

    #[test]
    fn upsert_updates_by_id_and_validates() {
        let mut list = vec![];
        let a = upsert(&mut list, p("A")).unwrap();
        let mut edited = a.clone();
        edited.name = "  A2 ".into();
        edited.autostart = false;
        let saved = upsert(&mut list, edited).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(saved.name, "A2");
        assert!(!list[0].autostart);

        assert!(upsert(&mut list, p("  ")).is_err());
        let mut no_dest = p("x");
        no_dest.dest = " ".into();
        assert!(upsert(&mut list, no_dest).is_err());
        let mut unknown = p("x");
        unknown.id = "nope".into();
        assert!(upsert(&mut list, unknown).is_err());
        // 変更検知はローカルの既存フォルダのみ
        let mut w = p("w");
        w.watch = true;
        assert!(upsert(&mut list, w.clone()).is_err());
        w.source = std::env::temp_dir().to_string_lossy().to_string();
        assert!(upsert(&mut list, w).is_ok());
    }

    #[test]
    fn remove_and_corrupt_file() {
        let mut list = vec![];
        let a = upsert(&mut list, p("A")).unwrap();
        assert!(remove(&mut list, &a.id));
        assert!(!remove(&mut list, &a.id));

        // 壊れたファイルはエラーにする(黙って空にして上書きしない)
        let path = tmp_file("bad");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "{ not json").unwrap();
        assert!(load(&path).is_err());
        // 古い形式(項目が足りない)でも読める
        std::fs::write(&path, r#"[{"name":"n","source":"s","dest":"d"}]"#).unwrap();
        let l = load(&path).unwrap();
        assert!(!l[0].watch && !l[0].autostart && l[0].id.is_empty());
    }

    #[test]
    fn options_are_validated_and_normalized_on_save() {
        let mut list = Vec::new();
        let mut a = p("a");
        a.options.bwlimit = " 1M ".into();
        a.options.excludes = vec![" *.tmp ".into(), " ".into()];
        let saved = upsert(&mut list, a).unwrap();
        assert_eq!(saved.options.mode, "sync");
        assert_eq!(saved.options.bwlimit, "1M");
        assert_eq!(saved.options.excludes, vec!["*.tmp"]);

        let mut bad = p("b");
        bad.options.bwlimit = "fast".into();
        assert!(upsert(&mut list, bad).is_err());
        assert_eq!(list.len(), 1);
    }

    #[test]
    fn move_by_reorders_and_stops_at_edges() {
        let mut l = vec![p("a"), p("b"), p("c")];
        for (i, x) in l.iter_mut().enumerate() {
            x.id = format!("id{i}");
        }
        let names = |l: &[Profile]| l.iter().map(|x| x.name.clone()).collect::<Vec<_>>().join("");
        assert!(move_by(&mut l, "id2", -1));
        assert_eq!(names(&l), "acb");
        assert!(move_by(&mut l, "id0", 5));
        assert_eq!(names(&l), "cba");
        assert!(!move_by(&mut l, "id0", 1)); // すでに末尾
        assert!(!move_by(&mut l, "nope", 1));
    }

    #[test]
    fn import_assigns_new_ids_and_reports_bad_entries() {
        let mut list = vec![p("existing")];
        list[0].id = "keep".into();
        let json = r#"[
            {"id":"keep","name":"A","source":"/nonexistent-x","dest":"r:a","watch":true},
            {"name":"","source":"x","dest":"y"},
            {"name":"B","source":"s","dest":"d","options":{"bwlimit":"2M"}}
        ]"#;
        let (ok, skipped) = import_into(&mut list, json).unwrap();
        assert_eq!(ok, 2);
        assert_eq!(skipped.len(), 1);
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].id, "keep"); // 既存は触らない
        assert_ne!(list[1].id, "keep");
        assert!(!list[1].watch); // 同期元が無いので変更検知は切れて取り込まれる
        assert_eq!(list[2].options.bwlimit, "2M");
        assert!(import_into(&mut list, "not json").is_err());
    }
}
