//! モバイル版(Android): rclone を共有ライブラリ(librclone.so)として読み込み、
//! rc API(`RcloneRPC`)を直接呼び出す。実行ファイルの起動は行わない。
//!
//! Android: librclone.so を CI で Go からクロスビルドし、APK の jniLibs に同梱して dlopen する。
//! iOS: Go の c-archive (librclone.a) を静的にリンクする(iOSは動的ロードが使えない)。

use crate::types::{
    about_from_json, plan_paste, remotes_from_dump, size_from_json, About, LinkOptions, RcloneFile, RemoteInfo, SizeInfo,
};
#[cfg(target_os = "android")]
use libloading::{Library, Symbol};
use serde_json::{json, Value};
use std::ffi::{c_char, c_int, CStr, CString};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::OnceLock;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

/// librclone の `struct RcloneRPCResult` と同じレイアウト
#[repr(C)]
struct RpcResult {
    output: *mut c_char,
    status: c_int,
}

type RpcFn = unsafe extern "C" fn(*const c_char, *const c_char) -> RpcResult;
type FreeFn = unsafe extern "C" fn(*mut c_char);

#[cfg(target_os = "ios")]
mod ffi {
    use super::RpcResult;
    use std::ffi::c_char;
    extern "C" {
        pub fn RcloneInitialize();
        pub fn RcloneRPC(method: *const c_char, input: *const c_char) -> RpcResult;
        pub fn RcloneFreeString(s: *mut c_char);
    }
}

struct Rclone {
    /// ライブラリをアンロードしないよう保持する(Androidのみ)
    #[cfg(target_os = "android")]
    _lib: Library,
    rpc: RpcFn,
    free: FreeFn,
}

static RCLONE: OnceLock<Result<Rclone, String>> = OnceLock::new();
/// rclone が設定ファイルを読み込み済みか(読み込み後は設定の差し替えに再起動が必要)
static NEXT_JOB: AtomicU32 = AtomicU32::new(0);
static CONFIG_USED: AtomicBool = AtomicBool::new(false);

impl Rclone {
    /// rc API を1回呼ぶ。status が 200 以外ならエラー文字列を返す。
    fn call(&self, method: &str, input: &Value) -> Result<Value, String> {
        let method = CString::new(method).map_err(|e| e.to_string())?;
        let input = CString::new(input.to_string()).map_err(|e| e.to_string())?;
        // SAFETY: librclone の RcloneRPC は渡した C 文字列を読むだけ。
        // 戻り値の Output は RcloneFreeString で解放する責任が呼び出し側にある。
        unsafe {
            let res = (self.rpc)(method.as_ptr(), input.as_ptr());
            let text = if res.output.is_null() {
                String::new()
            } else {
                let s = CStr::from_ptr(res.output).to_string_lossy().into_owned();
                (self.free)(res.output);
                s
            };
            let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            if res.status == 200 {
                Ok(value)
            } else {
                Err(value
                    .get("error")
                    .and_then(Value::as_str)
                    .map(String::from)
                    .unwrap_or_else(|| format!("rcloneがエラーを返しました (status {})", res.status)))
            }
        }
    }
}

fn config_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("データフォルダを取得できません: {e}"))?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("データフォルダを作成できません: {e}"))?;
    Ok(dir.join("rclone.conf"))
}

/// librclone を読み込んで初期化する(初回のみ)
fn load(app: &AppHandle) -> Result<&'static Rclone, String> {
    RCLONE
        .get_or_init(|| init(app))
        .as_ref()
        .map_err(|e| e.clone())
}

fn init(app: &AppHandle) -> Result<Rclone, String> {
    let conf = config_path(app)?;
    let dir = conf.parent().map(PathBuf::from).unwrap_or_default();
    let cache = dir.join("cache");
    let tmp = dir.join("tmp");
    let _ = std::fs::create_dir_all(&cache);
    let _ = std::fs::create_dir_all(&tmp);

    // モバイルには HOME などが無いので、アプリ専用フォルダを指す
    std::env::set_var("HOME", &dir);
    std::env::set_var("XDG_CACHE_HOME", &cache);
    std::env::set_var("TMPDIR", &tmp);

    let rclone = load_backend()?;
    // 設定ファイルの場所を指定する(読み込み自体は最初のrc呼び出し時に行われる)
    rclone.call("config/setpath", &json!({ "path": conf.to_string_lossy() }))?;
    Ok(rclone)
}

#[cfg(target_os = "android")]
fn load_backend() -> Result<Rclone, String> {
    // SAFETY: 外部ライブラリの読み込みと、そのエクスポート関数の取得。
    // シグネチャは librclone/librclone.go の //export 宣言と一致させている。
    unsafe {
        let lib = Library::new("librclone.so")
            .map_err(|e| format!("librclone.so を読み込めませんでした: {e}"))?;
        let initialize: Symbol<unsafe extern "C" fn()> = lib
            .get(b"RcloneInitialize\0")
            .map_err(|e| format!("RcloneInitialize が見つかりません: {e}"))?;
        let rpc: RpcFn = *lib
            .get::<RpcFn>(b"RcloneRPC\0")
            .map_err(|e| format!("RcloneRPC が見つかりません: {e}"))?;
        let free: FreeFn = *lib
            .get::<FreeFn>(b"RcloneFreeString\0")
            .map_err(|e| format!("RcloneFreeString が見つかりません: {e}"))?;
        initialize();
        Ok(Rclone { _lib: lib, rpc, free })
    }
}

#[cfg(target_os = "ios")]
fn load_backend() -> Result<Rclone, String> {
    // SAFETY: 静的リンクした librclone.a の関数。
    unsafe { ffi::RcloneInitialize() };
    Ok(Rclone {
        rpc: ffi::RcloneRPC,
        free: ffi::RcloneFreeString,
    })
}

/// 設定ファイル(rclone.conf)の有無を返す。ライブラリは初期化しない。
#[tauri::command]
pub fn config_status(app: AppHandle) -> Result<Value, String> {
    let path = config_path(&app)?;
    Ok(json!({
        "hasConfig": path.exists(),
        "loaded": CONFIG_USED.load(Ordering::SeqCst),
    }))
}

/// rclone.conf の内容を保存する。rclone が設定を読み込む前にだけ反映できる。
#[tauri::command(async)]
pub fn import_config(app: AppHandle, text: String) -> Result<String, String> {
    if CONFIG_USED.load(Ordering::SeqCst) {
        return Err(
            "すでに設定を読み込み済みです。アプリを完全に終了して開き直してから、もう一度取り込んでください。"
                .to_string(),
        );
    }
    if !text.lines().any(|l| {
        let l = l.trim();
        l.starts_with('[') && l.ends_with(']')
    }) {
        return Err("rclone.conf の形式ではありません([リモート名] の行がありません)。".to_string());
    }
    let path = config_path(&app)?;
    std::fs::write(&path, text).map_err(|e| format!("保存できませんでした: {e}"))?;
    Ok("取り込みました。".to_string())
}

/// 公開(共有)リンクを作る。対応していないリモートはエラーになる。
#[tauri::command(async)]
pub fn public_link(app: AppHandle, remote: String, path: String, options: Option<LinkOptions>) -> Result<String, String> {
    let mut opts = options.unwrap_or_default();
    opts.normalize()?;
    let rclone = load(&app)?;
    let (dir, name) = split_path(&path);
    let mut params = json!({ "fs": fs_of(&remote, dir), "remote": name });
    if opts.unlink {
        params["unlink"] = json!(true);
    } else if !opts.expire.is_empty() {
        params["expire"] = json!(opts.expire);
    }
    let v = rclone.call("operations/publiclink", &params)?;
    CONFIG_USED.store(true, Ordering::SeqCst);
    if opts.unlink {
        return Ok(String::new());
    }
    v.get("url").and_then(|u| u.as_str()).map(String::from).ok_or_else(|| "リンクを取得できませんでした".to_string())
}

/// フォルダの合計サイズ(ファイル数・バイト数)
#[tauri::command(async)]
pub fn folder_size(app: AppHandle, remote: String, path: String) -> Result<SizeInfo, String> {
    let rclone = load(&app)?;
    let v = rclone.call("operations/size", &json!({ "fs": fs_of(&remote, &path) }))?;
    CONFIG_USED.store(true, Ordering::SeqCst);
    Ok(size_from_json(&v))
}

/// コピー/移動(完了まで待つ)
#[tauri::command(async)]
pub fn paste_entry(
    app: AppHandle,
    src_remote: String,
    src_path: String,
    is_dir: bool,
    dst_remote: String,
    dst_dir: String,
    do_move: bool,
) -> Result<(), String> {
    let name = plan_paste(&src_remote, &src_path, &dst_remote, &dst_dir, is_dir, do_move)?;
    let rclone = load(&app)?;
    let dst_path = if dst_dir.trim_end_matches('/').is_empty() && !dst_dir.starts_with('/') {
        name.clone()
    } else {
        format!("{}/{name}", dst_dir.trim_end_matches('/'))
    };
    if is_dir {
        let method = if do_move { "sync/move" } else { "sync/copy" };
        let mut params = json!({ "srcFs": fs_of(&src_remote, &src_path), "dstFs": fs_of(&dst_remote, &dst_path) });
        if do_move {
            params["deleteEmptySrcDirs"] = json!(true);
        }
        rclone.call(method, &params)?;
    } else {
        let (sd, sn) = split_path(&src_path);
        let (dd, dn) = split_path(&dst_path);
        let method = if do_move { "operations/movefile" } else { "operations/copyfile" };
        rclone.call(
            method,
            &json!({
                "srcFs": fs_of(&src_remote, sd), "srcRemote": sn,
                "dstFs": fs_of(&dst_remote, dd), "dstRemote": dn,
            }),
        )?;
    }
    CONFIG_USED.store(true, Ordering::SeqCst);
    Ok(())
}

/// リモートの容量(使用量・空き)。対応していないリモートはエラーになる。
#[tauri::command(async)]
pub fn remote_about(app: AppHandle, remote: String) -> Result<About, String> {
    let rclone = load(&app)?;
    let v = rclone.call("operations/about", &json!({ "fs": format!("{remote}:") }))?;
    CONFIG_USED.store(true, Ordering::SeqCst);
    Ok(about_from_json(&v))
}

/// リモートの名前と種類の一覧(認証情報は返さない)
#[tauri::command(async)]
pub fn list_remotes_info(app: AppHandle) -> Result<Vec<RemoteInfo>, String> {
    let rclone = load(&app)?;
    let dump = rclone.call("config/dump", &json!({}))?;
    CONFIG_USED.store(true, Ordering::SeqCst);
    Ok(remotes_from_dump(&dump))
}

#[tauri::command(async)]
pub fn list_remotes(app: AppHandle) -> Result<Vec<String>, String> {
    let rclone = load(&app)?;
    let value = rclone.call("config/listremotes", &json!({}))?;
    CONFIG_USED.store(true, Ordering::SeqCst);
    Ok(value
        .get("remotes")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default())
}

#[tauri::command(async)]
pub fn list_path(app: AppHandle, remote: String, path: String) -> Result<Vec<RcloneFile>, String> {
    let rclone = load(&app)?;
    // デスクトップ版(`rclone lsjson remote:path`)と同じ意味になるよう、
    // パスはリモート指定(fs)の一部として渡す。
    let value = rclone.call(
        "operations/list",
        &json!({ "fs": format!("{remote}:{path}"), "remote": "", "opt": {} }),
    )?;
    CONFIG_USED.store(true, Ordering::SeqCst);
    let list = value.get("list").cloned().unwrap_or_else(|| json!([]));
    serde_json::from_value(list).map_err(|e| format!("結果を解析できませんでした: {e}"))
}

// ---- ファイル操作(ブラウズ画面) ----
// `remote` は設定済みのリモート名のほか、接続文字列(例: ":local")も使える(テスト用)。

/// "a/b/c" → ("a/b", "c")。デスクトップ版の `remote:path` と同じ意味になるよう、
/// 親フォルダをリモート指定(fs)に、名前を remote に入れる。
fn split_path(path: &str) -> (&str, &str) {
    let p = path.trim_end_matches('/');
    match p.rfind('/') {
        Some(0) => ("/", &p[1..]),
        Some(i) => (&p[..i], &p[i + 1..]),
        None => ("", p),
    }
}

fn fs_of(remote: &str, dir: &str) -> String {
    format!("{remote}:{dir}")
}

fn tmp_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = config_path(app)?
        .parent()
        .map(PathBuf::from)
        .unwrap_or_default()
        .join("tmp");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

#[tauri::command(async)]
pub fn make_dir(app: AppHandle, remote: String, path: String) -> Result<(), String> {
    let rclone = load(&app)?;
    let (dir, name) = split_path(&path);
    rclone.call("operations/mkdir", &json!({ "fs": fs_of(&remote, dir), "remote": name }))?;
    CONFIG_USED.store(true, Ordering::SeqCst);
    Ok(())
}

#[tauri::command(async)]
pub fn delete_entry(app: AppHandle, remote: String, path: String, is_dir: bool) -> Result<(), String> {
    let rclone = load(&app)?;
    let (dir, name) = split_path(&path);
    let method = if is_dir { "operations/purge" } else { "operations/deletefile" };
    rclone.call(method, &json!({ "fs": fs_of(&remote, dir), "remote": name }))?;
    CONFIG_USED.store(true, Ordering::SeqCst);
    Ok(())
}

#[tauri::command(async)]
pub fn rename_entry(
    app: AppHandle,
    remote: String,
    from: String,
    to: String,
    is_dir: bool,
) -> Result<(), String> {
    let rclone = load(&app)?;
    if is_dir {
        rclone.call(
            "sync/move",
            &json!({
                "srcFs": fs_of(&remote, &from),
                "dstFs": fs_of(&remote, &to),
                "deleteEmptySrcDirs": true,
            }),
        )?;
    } else {
        let (sd, sn) = split_path(&from);
        let (dd, dn) = split_path(&to);
        rclone.call(
            "operations/movefile",
            &json!({
                "srcFs": fs_of(&remote, sd), "srcRemote": sn,
                "dstFs": fs_of(&remote, dd), "dstRemote": dn,
            }),
        )?;
    }
    CONFIG_USED.store(true, Ordering::SeqCst);
    Ok(())
}

/// アップロード: 受け取ったデータを一時ファイルに書き、rclone でコピーする
#[tauri::command(async)]
pub fn upload_file(
    app: AppHandle,
    remote: String,
    dir: String,
    name: String,
    data: String,
) -> Result<(), String> {
    use base64::Engine;
    if name.contains('/') || name.contains('\\') || name.is_empty() {
        return Err("ファイル名が不正です".to_string());
    }
    let rclone = load(&app)?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|e| format!("データの復号に失敗しました: {e}"))?;
    let tmp = tmp_dir(&app)?;
    let file = tmp.join(&name);
    std::fs::write(&file, bytes).map_err(|e| e.to_string())?;
    let result = rclone.call(
        "operations/copyfile",
        &json!({
            "srcFs": tmp.to_string_lossy(), "srcRemote": name,
            "dstFs": fs_of(&remote, &dir), "dstRemote": name,
        }),
    );
    let _ = std::fs::remove_file(&file);
    CONFIG_USED.store(true, Ordering::SeqCst);
    result.map(|_| ())
}

// ---- 大きなファイルのアップロード(分割して送る) ----
// 画面からは数MBずつに分けて送り、アプリ側で一時ファイルに書き足す。
// 全体をメモリに載せないので、ファイルが大きくても使える。

static UPLOAD_SEQ: AtomicU32 = AtomicU32::new(0);

fn upload_tmp_path(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
    // "up-数字" の形だけを受け付ける(任意のパスを触らせない)
    let ok = id.strip_prefix("up-").is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
    if !ok {
        return Err("不正なアップロードIDです".to_string());
    }
    Ok(tmp_dir(app)?.join(id))
}

#[tauri::command(async)]
pub fn upload_begin(app: AppHandle) -> Result<String, String> {
    let id = format!("up-{}", UPLOAD_SEQ.fetch_add(1, Ordering::SeqCst) + 1);
    std::fs::write(upload_tmp_path(&app, &id)?, b"").map_err(|e| e.to_string())?;
    Ok(id)
}

#[tauri::command(async)]
pub fn upload_chunk(app: AppHandle, id: String, data: String) -> Result<(), String> {
    use base64::Engine;
    use std::io::Write;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|e| format!("データの復号に失敗しました: {e}"))?;
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(upload_tmp_path(&app, &id)?)
        .map_err(|e| e.to_string())?;
    f.write_all(&bytes).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn upload_finish(app: AppHandle, id: String, remote: String, dir: String, name: String) -> Result<(), String> {
    if name.contains('/') || name.contains('\\') || name.is_empty() {
        return Err("ファイル名が不正です".to_string());
    }
    let file = upload_tmp_path(&app, &id)?;
    let rclone = load(&app)?;
    let result = rclone.call(
        "operations/copyfile",
        &json!({
            "srcFs": tmp_dir(&app)?.to_string_lossy(), "srcRemote": id,
            "dstFs": fs_of(&remote, &dir), "dstRemote": name,
        }),
    );
    let _ = std::fs::remove_file(&file);
    CONFIG_USED.store(true, Ordering::SeqCst);
    result.map(|_| ())
}

#[tauri::command(async)]
pub fn upload_abort(app: AppHandle, id: String) -> Result<(), String> {
    let _ = std::fs::remove_file(upload_tmp_path(&app, &id)?);
    Ok(())
}

/// ダウンロード用: ファイルを一時フォルダへコピーし、中身をbase64で返す。
/// 画面側で共有/保存する。メモリを使うので大きなファイルは断る。
#[tauri::command(async)]
pub fn read_file(app: AppHandle, remote: String, path: String) -> Result<String, String> {
    use base64::Engine;
    const LIMIT: u64 = 100 * 1024 * 1024;
    let rclone = load(&app)?;
    let (dir, name) = split_path(&path);
    let tmp = tmp_dir(&app)?;
    let local = tmp.join(format!("dl-{}", name.replace('/', "_")));
    let _ = std::fs::remove_file(&local);
    let result = (|| {
        rclone.call(
            "operations/copyfile",
            &json!({
                "srcFs": fs_of(&remote, dir), "srcRemote": name,
                "dstFs": tmp.to_string_lossy(),
                "dstRemote": local.file_name().unwrap().to_string_lossy(),
            }),
        )?;
        let size = std::fs::metadata(&local).map_err(|e| e.to_string())?.len();
        if size > LIMIT {
            return Err("ファイルが大きすぎます(100MBまで)".to_string());
        }
        let bytes = std::fs::read(&local).map_err(|e| e.to_string())?;
        Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
    })();
    let _ = std::fs::remove_file(&local);
    CONFIG_USED.store(true, Ordering::SeqCst);
    result
}

/// 非同期ジョブとして同期を開始し、進捗を `sync-progress` イベントで通知する。
/// ジョブは rclone 側で並列に動くので、同じ操作を複数同時に実行できる。
#[tauri::command]
pub fn start_sync(
    app: AppHandle,
    source: String,
    dest: String,
    watch: Option<bool>,
) -> Result<u32, String> {
    if watch == Some(true) {
        return Err("変更検知による常時同期はモバイルでは未対応です".to_string());
    }
    let id = NEXT_JOB.fetch_add(1, Ordering::SeqCst) + 1;
    let rclone = load(&app)?;
    let started = rclone.call(
        "sync/sync",
        &json!({ "srcFs": source, "dstFs": dest, "_async": true }),
    )?;
    CONFIG_USED.store(true, Ordering::SeqCst);
    let job = started
        .get("jobid")
        .and_then(Value::as_i64)
        .ok_or_else(|| "ジョブIDを取得できませんでした".to_string())?;

    let _ = app.emit("sync-state", json!({ "id": id, "state": "running" }));
    std::thread::spawn(move || {
        let group = format!("job/{job}");
        loop {
            std::thread::sleep(Duration::from_secs(1));

            if let Ok(stats) = rclone.call("core/stats", &json!({ "group": group })) {
                let num = |k: &str| stats.get(k).and_then(Value::as_f64).unwrap_or(0.0);
                let mb = |v: f64| v / 1_048_576.0;
                let line = format!(
                    "{:.1} / {:.1} MB ・ {} / {} ファイル ・ {:.1} MB/s",
                    mb(num("bytes")),
                    mb(num("totalBytes")),
                    num("transfers") as i64,
                    num("totalTransfers") as i64,
                    mb(num("speed")),
                );
                let _ = app.emit("sync-progress", json!({ "id": id, "kind": "stats", "line": line }));
            }

            match rclone.call("job/status", &json!({ "jobid": job })) {
                Ok(status) => {
                    if status.get("finished").and_then(Value::as_bool) == Some(true) {
                        let ok = status.get("success").and_then(Value::as_bool) == Some(true);
                        if !ok {
                            let err = status
                                .get("error")
                                .and_then(Value::as_str)
                                .unwrap_or("不明なエラー");
                            let _ = app.emit(
                                "sync-progress",
                                json!({ "id": id, "kind": "log", "line": format!("エラー: {err}") }),
                            );
                        }
                        let _ = app.emit(
                            "sync-state",
                            json!({ "id": id, "state": if ok { "done" } else { "failed" } }),
                        );
                        break;
                    }
                }
                Err(e) => {
                    let _ = app.emit(
                        "sync-progress",
                        json!({ "id": id, "kind": "log", "line": format!("エラー: {e}") }),
                    );
                    let _ = app.emit("sync-state", json!({ "id": id, "state": "failed" }));
                    break;
                }
            }
        }
    });

    Ok(id)
}
