//! デスクトップ版: rclone の実行ファイルをサブプロセスとして都度呼び出す。

use crate::types::{
    about_from_json, plan_paste, remotes_from_dump, size_from_json, About, RcloneFile, RemoteInfo, SizeInfo, SyncOptions, search_hit, DryRunSummary, LinkOptions,
};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};

/// rclone を起動するためのコマンド。
/// Windows ではコンソールウィンドウ(黒い画面)が一瞬出ないよう CREATE_NO_WINDOW を付ける。
pub(crate) fn rclone_cmd() -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(crate::settings::rclone_program());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

/// マウント中のプロセスを管理するための状態
pub struct MountState(pub Mutex<std::collections::HashMap<String, Child>>);

impl Default for MountState {
    fn default() -> Self {
        MountState(Mutex::new(std::collections::HashMap::new()))
    }
}

/// `rclone listremotes` の結果を返す
///
/// `async` を付けて別スレッドで実行する(付けないとメインスレッドで動き、画面が固まる)。
#[tauri::command(async)]
pub fn list_remotes() -> Result<Vec<String>, String> {
    let output = rclone_cmd()
        .arg("listremotes")
        .output()
        .map_err(|e| format!("rcloneの実行に失敗しました: {e}"))?;

    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).to_string());
    }

    let text = String::from_utf8_lossy(&output.stdout);
    let remotes = text
        .lines()
        .map(|l| l.trim_end_matches(':').to_string())
        .filter(|l| !l.is_empty())
        .collect();
    Ok(remotes)
}

/// rclone が使えるか確認して、バージョンの1行目を返す
#[tauri::command(async)]
pub fn check_rclone() -> Result<String, String> {
    let output = rclone_cmd()
        .arg("version")
        .output()
        .map_err(|e| format!("rcloneを起動できません({}): {e}", crate::settings::rclone_program()))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout).lines().next().unwrap_or("").to_string())
}

/// リモートの名前と種類の一覧(`rclone config dump`)。設定の中身(認証情報)は返さない。
#[tauri::command(async)]
pub fn list_remotes_info() -> Result<Vec<RemoteInfo>, String> {
    let output = rclone_cmd()
        .args(["config", "dump"])
        .output()
        .map_err(|e| format!("rcloneの実行に失敗しました: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).to_string());
    }
    let dump: Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("設定の解析に失敗しました: {e}"))?;
    Ok(remotes_from_dump(&dump))
}

/// リモートに実際につながるかを確かめる(ルートを1件だけ読む。最大20秒)。
/// つながらないとき、理由(rcloneのエラーの最後の行)を返す。
#[tauri::command(async)]
pub fn check_remote(remote: String) -> Result<(), String> {
    let mut child = rclone_cmd()
        .args(["lsf", "--max-depth", "1", &format!("{remote}:")])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("rcloneの実行に失敗しました: {e}"))?;
    let (tx, rx) = std::sync::mpsc::channel::<bool>();
    // 最初の1行が読めた(=つながった)ら、残りを待たずに成功にする
    if let Some(out) = child.stdout.take() {
        std::thread::spawn(move || {
            let got = BufReader::new(out).lines().next().is_some();
            let _ = tx.send(got);
        });
    }
    let started = std::time::Instant::now();
    loop {
        if matches!(rx.try_recv(), Ok(true)) {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(());
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                if status.success() {
                    return Ok(()); // 中身が空でも、つながってはいる
                }
                let mut err = String::new();
                if let Some(mut e) = child.stderr.take() {
                    use std::io::Read;
                    let _ = e.read_to_string(&mut err);
                }
                let last = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("接続できませんでした");
                return Err(last.trim().to_string());
            }
            Ok(None) => {}
            Err(e) => return Err(e.to_string()),
        }
        if started.elapsed() > Duration::from_secs(20) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("20秒たっても応答がありませんでした".to_string());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// ファイルの先頭 `bytes` バイトだけを base64 で返す(動画のサムネイル用)。最大16MB。
#[tauri::command(async)]
pub fn read_file_head(remote: String, path: String, bytes: usize) -> Result<String, String> {
    use base64::Engine;
    let n = bytes.clamp(1, 16 * 1024 * 1024);
    let output = rclone_cmd()
        .args(["cat", "--count", &n.to_string(), &target(&remote, &path)])
        .output()
        .map_err(|e| format!("rcloneの実行に失敗しました: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    Ok(base64::engine::general_purpose::STANDARD.encode(&output.stdout))
}

/// 指定フォルダの下を再帰的に探して、名前が一致したパスを返す(最大 `limit` 件で打ち切る)
#[tauri::command(async)]
pub fn search_files(remote: String, path: String, query: String, limit: Option<usize>) -> Result<Vec<String>, String> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Err("検索語を入力してください".to_string());
    }
    let limit = limit.unwrap_or(300).clamp(1, 2000);
    let mut child = rclone_cmd()
        .args(["lsf", "-R", "--format", "p", &target(&remote, &path)])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("rcloneの実行に失敗しました: {e}"))?;
    let mut hits = Vec::new();
    if let Some(out) = child.stdout.take() {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if search_hit(&line, &q) {
                hits.push(line);
                if hits.len() >= limit {
                    break;
                }
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    Ok(hits)
}

/// ファイルの中身を base64 で返す(プレビュー用)。メモリを使うので大きなファイルは断る。
#[tauri::command(async)]
pub fn read_file(remote: String, path: String) -> Result<String, String> {
    use base64::Engine;
    const LIMIT: usize = 50 * 1024 * 1024;
    let output = rclone_cmd()
        .args(["cat", "--count", &(LIMIT + 1).to_string(), &target(&remote, &path)])
        .output()
        .map_err(|e| format!("rcloneの実行に失敗しました: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    if output.stdout.len() > LIMIT {
        return Err("ファイルが大きすぎます(50MBまで)".to_string());
    }
    Ok(base64::engine::general_purpose::STANDARD.encode(&output.stdout))
}

/// 公開(共有)リンクを作る。対応していないリモートはエラーになる。
#[tauri::command(async)]
pub fn public_link(remote: String, path: String, options: Option<LinkOptions>) -> Result<String, String> {
    let mut opts = options.unwrap_or_default();
    opts.normalize()?;
    let output = rclone_cmd()
        .arg("link")
        .args(opts.extra_args())
        .arg(target(&remote, &path))
        .output()
        .map_err(|e| format!("rcloneの実行に失敗しました: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    let url = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if opts.unlink {
        crate::links::forget(&remote, &path);
    } else if !url.is_empty() {
        crate::links::record(&remote, &path, &url, &opts.expire);
    }
    Ok(url)
}

/// フォルダの合計サイズ(ファイル数・バイト数)
#[tauri::command(async)]
pub fn folder_size(remote: String, path: String) -> Result<SizeInfo, String> {
    let output = rclone_cmd()
        .args(["size", "--json", &target(&remote, &path)])
        .output()
        .map_err(|e| format!("rcloneの実行に失敗しました: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    let v: Value = serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
    Ok(size_from_json(&v))
}

/// リモートの容量(使用量・空き)。対応していないリモートはエラーになる。
#[tauri::command(async)]
pub fn remote_about(remote: String) -> Result<About, String> {
    let output = rclone_cmd()
        .args(["about", &format!("{remote}:"), "--json", "--timeout", "20s", "--contimeout", "10s"])
        .output()
        .map_err(|e| format!("rcloneの実行に失敗しました: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    let v: Value = serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
    Ok(about_from_json(&v))
}

/// 指定したリモート/パスのファイル一覧をJSONで取得(rclone lsjson)
#[tauri::command(async)]
pub fn list_path(remote: String, path: String) -> Result<Vec<RcloneFile>, String> {
    let target = format!("{remote}:{path}");
    let output = rclone_cmd()
        .args(["lsjson", &target])
        .output()
        .map_err(|e| format!("rcloneの実行に失敗しました: {e}"))?;

    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).to_string());
    }

    serde_json::from_slice(&output.stdout).map_err(|e| format!("JSON解析に失敗しました: {e}"))
}

// ---- ファイル操作(ブラウズ画面) ----
//
// `remote` は設定済みのリモート名のほか、接続文字列(例: ":local")も使える(テスト用)。

fn run_rclone(args: &[&str]) -> Result<(), String> {
    let output = rclone_cmd()
        .args(args)
        .output()
        .map_err(|e| format!("rcloneの実行に失敗しました: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

fn target(remote: &str, path: &str) -> String {
    format!("{remote}:{path}")
}

#[tauri::command(async)]
pub fn make_dir(remote: String, path: String) -> Result<(), String> {
    run_rclone(&["mkdir", &target(&remote, &path)])
}

/// ファイルまたはフォルダ(中身ごと)を削除する
#[tauri::command(async)]
pub fn delete_entry(remote: String, path: String, is_dir: bool) -> Result<(), String> {
    let t = target(&remote, &path);
    run_rclone(&[if is_dir { "purge" } else { "deletefile" }, &t])
}

/// 名前変更・移動(ファイルでもフォルダでも可)
#[tauri::command(async)]
pub fn rename_entry(remote: String, from: String, to: String) -> Result<(), String> {
    run_rclone(&["moveto", &target(&remote, &from), &target(&remote, &to)])
}

/// アップロード: 受け取ったデータを一時ファイルに書き、rclone copyto で送る
#[tauri::command(async)]
pub fn upload_file(remote: String, dir: String, name: String, data: String) -> Result<(), String> {
    use base64::Engine;
    if name.contains('/') || name.contains('\\') || name.is_empty() {
        return Err("ファイル名が不正です".to_string());
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|e| format!("データの復号に失敗しました: {e}"))?;
    let tmp_dir = std::env::temp_dir().join(format!("rclonehub-upload-{}", std::process::id()));
    std::fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;
    let tmp = tmp_dir.join(&name);
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    let dest = target(&remote, &join_remote(&dir, &name));
    let result = run_rclone(&["copyto", &tmp.to_string_lossy(), &dest]);
    let _ = std::fs::remove_file(&tmp);
    result
}

fn join_remote(dir: &str, name: &str) -> String {
    let d = dir.trim_end_matches('/');
    if d.is_empty() && !dir.starts_with('/') {
        name.to_string()
    } else {
        format!("{d}/{name}")
    }
}

/// 既存ファイルを上書きしない保存先を決める("a.txt" → "a (1).txt")
fn unique_dest(dir: &Path, name: &str) -> std::path::PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let p = Path::new(name);
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (1..)
        .map(|n| dir.join(format!("{stem} ({n}){ext}")))
        .find(|c| !c.exists())
        .unwrap()
}

/// ダウンロード先フォルダ(ダウンロードフォルダ。無ければホーム)
fn downloads_dir() -> std::path::PathBuf {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let d = home.join("Downloads");
    if d.is_dir() {
        d
    } else {
        home
    }
}

pub fn download_to(remote: &str, path: &str, dest_dir: &Path) -> Result<String, String> {
    let name = path.rsplit('/').next().filter(|n| !n.is_empty()).ok_or("ファイル名が不正です")?;
    let dest = unique_dest(dest_dir, name);
    run_rclone(&["copyto", &target(remote, path), &dest.to_string_lossy()])?;
    Ok(dest.to_string_lossy().to_string())
}

/// ダウンロードフォルダに保存して、保存先のパスを返す
#[tauri::command(async)]
pub fn download_file(remote: String, path: String) -> Result<String, String> {
    download_to(&remote, &path, &downloads_dir())
}

// ---- 同期ジョブ ----
//
// 同じコマンド(同じ同期元/同期先)でも、何個でも同時に実行できる。
// 各ジョブは固有のIDを持ち、フロントはIDごとに進捗を表示・停止できる。
// watch=true の場合は同期元(ローカルフォルダ)の変更を検知して自動で再同期する。

struct SyncJob {
    stop: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
}

#[derive(Default)]
pub struct JobState {
    next_id: AtomicU32,
    jobs: Mutex<HashMap<u32, SyncJob>>,
}

/// イベント送信先。本番ではTauriのemit、テストでは記録用の関数を渡す。
pub type Emit = Arc<dyn Fn(&str, Value) + Send + Sync>;

fn emit_state(app: &Emit, id: u32, state: &str) {
    app("sync-state", json!({ "id": id, "state": state }));
}

fn emit_line(app: &Emit, id: u32, kind: &str, line: String) {
    app("sync-progress", json!({ "id": id, "kind": kind, "line": line }));
}

/// rclone の --use-json-log の1行を、人が読める(kind, 文字列)に変換する
fn format_log_line(raw: &str) -> Option<(&'static str, String)> {
    let Ok(v) = serde_json::from_str::<Value>(raw) else {
        let t = raw.trim();
        return if t.is_empty() { None } else { Some(("log", t.to_string())) };
    };
    if let Some(st) = v.get("stats") {
        let num = |k: &str| st.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        let mb = |x: f64| x / 1_048_576.0;
        return Some((
            "stats",
            format!(
                "{:.1} / {:.1} MB ・ {} / {} ファイル ・ {:.1} MB/s",
                mb(num("bytes")),
                mb(num("totalBytes")),
                num("transfers") as i64,
                num("totalTransfers") as i64,
                mb(num("speed")),
            ),
        ));
    }
    let msg = v.get("msg").and_then(Value::as_str).unwrap_or("").trim();
    if msg.is_empty() {
        return None;
    }
    let level = v.get("level").and_then(Value::as_str).unwrap_or("info");
    Some(("log", format!("[{level}] {msg}")))
}

/// rclone sync を1回実行して完了を待つ。成功なら true。
fn run_sync_once(
    app: &Emit,
    id: u32,
    source: &str,
    dest: &str,
    opts: &SyncOptions,
    cur: &Arc<Mutex<Option<Child>>>,
    stop: &AtomicBool,
) -> bool {
    let extra = opts.extra_args();
    let mut args: Vec<&str> = vec![opts.subcommand(), source, dest];
    args.extend(extra.iter().map(|x| x.as_str()));
    run_rclone_once(app, id, &args, cur, stop)
}

/// rclone を進捗つき(--use-json-log)で1回実行して終わりを待つ。成功なら true。
fn run_rclone_once(
    app: &Emit,
    id: u32,
    args: &[&str],
    cur: &Arc<Mutex<Option<Child>>>,
    stop: &AtomicBool,
) -> bool {
    // 全体設定を先に置く(あとから指定したプロファイル側の速度制限が優先される)
    let spawned = rclone_cmd()
        .args(crate::settings::global_args(&crate::settings::current()))
        .args(args)
        .args(["--use-json-log", "--stats", "1s", "-v"])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match spawned {
        Ok(c) => c,
        Err(e) => {
            emit_line(app, id, "log", format!("rcloneの実行に失敗しました: {e}"));
            return false;
        }
    };
    let stderr = child.stderr.take();
    *cur.lock().unwrap() = Some(child);

    let reader = stderr.map(|stderr| {
        let app = app.clone();
        std::thread::spawn(move || {
            let mut dry = DryRunSummary::default();
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if let Some((kind, text)) = format_log_line(&line) {
                    if kind == "log" {
                        dry.note(&text);
                    }
                    emit_line(&app, id, kind, text);
                }
            }
            dry
        })
    });

    let ok = loop {
        {
            let mut guard = cur.lock().unwrap();
            if let Some(child) = guard.as_mut() {
                if stop.load(Ordering::SeqCst) {
                    let _ = child.kill();
                }
                match child.try_wait() {
                    Ok(Some(status)) => break status.success(),
                    Ok(None) => {}
                    Err(_) => break false,
                }
            } else {
                break false;
            }
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    *cur.lock().unwrap() = None;
    if let Some(r) = reader {
        if let Ok(dry) = r.join() {
            if args.contains(&"--dry-run") && ok {
                emit_line(app, id, "log", dry.render());
            }
        }
    }
    ok && !stop.load(Ordering::SeqCst)
}

fn run_job(app: Emit, id: u32, source: String, dest: String, watch: bool, opts: SyncOptions, job: SyncJobHandle) {
    let SyncJobHandle { stop, child } = job;

    // 変更検知の準備(同期元がローカルフォルダのときだけ可能)
    let (tx, rx) = mpsc::channel::<()>();
    let _watcher = if watch {
        let tx = tx.clone();
        let w = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            if let Ok(ev) = res {
                if !matches!(ev.kind, notify::EventKind::Access(_)) {
                    let _ = tx.send(());
                }
            }
        })
        .and_then(|mut w| {
            notify::Watcher::watch(&mut w, Path::new(&source), notify::RecursiveMode::Recursive)?;
            Ok(w)
        });
        match w {
            Ok(w) => Some(w),
            Err(e) => {
                emit_line(&app, id, "log", format!("フォルダの監視を開始できません: {e}"));
                emit_state(&app, id, "failed");
                return;
            }
        }
    } else {
        None
    };

    loop {
        emit_state(&app, id, "running");
        let ok = run_sync_once(&app, id, &source, &dest, &opts, &child, &stop);
        if stop.load(Ordering::SeqCst) {
            emit_state(&app, id, "stopped");
            return;
        }
        if !watch && opts.interval_secs == 0 {
            emit_state(&app, id, if ok { "done" } else { "failed" });
            return;
        }
        emit_state(&app, id, if ok { "idle" } else { "idle-error" });

        // 次の変更(または次の定期実行の時刻)を待つ。変更が落ち着く(2秒間静かになる)まで待ってから同期する
        let next_run = (opts.interval_secs > 0)
            .then(|| std::time::Instant::now() + Duration::from_secs(opts.interval_secs as u64));
        loop {
            if next_run.map(|t| std::time::Instant::now() >= t).unwrap_or(false) {
                break;
            }
            if stop.load(Ordering::SeqCst) {
                emit_state(&app, id, "stopped");
                return;
            }
            if rx.recv_timeout(Duration::from_millis(500)).is_ok() {
                while rx.recv_timeout(Duration::from_secs(2)).is_ok() {}
                break;
            }
        }
    }
}

struct SyncJobHandle {
    stop: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
}

/// イベントに job 種別("sync" / "transfer")を足す。画面側が表示先を決めるのに使う。
fn with_job_kind(emit: Emit, job: &'static str) -> Emit {
    Arc::new(move |name, mut payload| {
        if let Some(o) = payload.as_object_mut() {
            o.insert("job".to_string(), json!(job));
        }
        emit(name, payload)
    })
}

fn register_job(jobs: &Arc<JobState>) -> Result<(u32, Arc<AtomicBool>, Arc<Mutex<Option<Child>>>), String> {
    let id = jobs.next_id.fetch_add(1, Ordering::SeqCst) + 1;
    let stop = Arc::new(AtomicBool::new(false));
    let child = Arc::new(Mutex::new(None));
    jobs.jobs
        .lock()
        .map_err(|_| "内部状態のロックに失敗しました".to_string())?
        .insert(id, SyncJob { stop: stop.clone(), child: child.clone() });
    Ok((id, stop, child))
}

/// アップロード/ダウンロードを転送ジョブとして開始する(GUIに依存しない本体)。
/// - direction="upload":   local=アップロードする端末上のファイル/フォルダ、path=アップロード先のフォルダ
/// - direction="download": path=ダウンロードするリモート上のファイル/フォルダ、local=保存先フォルダ(空ならダウンロードフォルダ)
/// データはrcloneが直接流すので、大きなファイルでもメモリを食わない。
pub fn spawn_transfer(
    jobs: &Arc<JobState>,
    emit: Emit,
    direction: &str,
    remote: String,
    path: String,
    local: String,
    is_dir: bool,
) -> Result<(u32, String), String> {
    let (verb, src, dst, label) = match direction {
        "upload" => {
            let lp = Path::new(&local);
            if !lp.exists() {
                return Err(format!("見つかりません: {local}"));
            }
            let name = lp
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .ok_or("ファイル名を取得できません")?;
            let verb = if lp.is_dir() { "copy" } else { "copyto" };
            (verb, local.clone(), target(&remote, &join_remote(&path, &name)), format!("⬆ {name}"))
        }
        "download" => {
            let name = path
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .filter(|n| !n.is_empty())
                .ok_or("ファイル名が不正です")?
                .to_string();
            let dir = if local.is_empty() { downloads_dir() } else { std::path::PathBuf::from(&local) };
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let dest = unique_dest(&dir, &name);
            let verb = if is_dir { "copy" } else { "copyto" };
            (verb, target(&remote, &path), dest.to_string_lossy().to_string(), format!("⬇ {name}"))
        }
        _ => return Err("direction は upload か download".to_string()),
    };
    let (id, stop, child) = register_job(jobs)?;
    let emit = crate::history::wrap(emit, format!("{label}: {src} → {dst}"), "transfer");
    let emit = with_job_kind(emit, "transfer");
    let jobs = jobs.clone();
    let shown_dst = dst.clone();
    std::thread::spawn(move || {
        emit_state(&emit, id, "running");
        let ok = run_rclone_once(&emit, id, &[verb, &src, &dst], &child, &stop);
        let state = if stop.load(Ordering::SeqCst) { "stopped" } else if ok { "done" } else { "failed" };
        emit_state(&emit, id, state);
        if let Ok(mut m) = jobs.jobs.lock() {
            m.remove(&id);
        }
    });
    Ok((id, format!("{label} → {shown_dst}")))
}

/// リモート間(または同じリモート内)のコピー/移動を転送ジョブとして開始する(GUIに依存しない本体)
#[allow(clippy::too_many_arguments)]
pub fn spawn_paste(
    jobs: &Arc<JobState>,
    emit: Emit,
    src_remote: String,
    src_path: String,
    is_dir: bool,
    dst_remote: String,
    dst_dir: String,
    do_move: bool,
) -> Result<(u32, String), String> {
    let name = plan_paste(&src_remote, &src_path, &dst_remote, &dst_dir, is_dir, do_move)?;
    let verb = match (is_dir, do_move) {
        (false, false) => "copyto",
        (false, true) => "moveto",
        (true, false) => "copy",
        (true, true) => "move",
    };
    let src = target(&src_remote, &src_path);
    let dst = target(&dst_remote, &join_remote(&dst_dir, &name));
    let label = format!("{} {}", if do_move { "✂" } else { "⧉" }, crate::types::base_name(&src_path));
    let (id, stop, child) = register_job(jobs)?;
    let emit = crate::history::wrap(emit, format!("{label}: {src} → {dst}"), "transfer");
    let emit = with_job_kind(emit, "transfer");
    let jobs = jobs.clone();
    let shown = dst.clone();
    std::thread::spawn(move || {
        emit_state(&emit, id, "running");
        let mut args = vec![verb, src.as_str(), dst.as_str()];
        if is_dir && do_move {
            args.push("--delete-empty-src-dirs");
        }
        let ok = run_rclone_once(&emit, id, &args, &child, &stop);
        let state = if stop.load(Ordering::SeqCst) { "stopped" } else if ok { "done" } else { "failed" };
        emit_state(&emit, id, state);
        if let Ok(mut m) = jobs.jobs.lock() {
            m.remove(&id);
        }
    });
    Ok((id, format!("{label} → {shown}")))
}

#[tauri::command]
pub fn start_paste(
    app: AppHandle,
    state: State<Arc<JobState>>,
    src_remote: String,
    src_path: String,
    is_dir: bool,
    dst_remote: String,
    dst_dir: String,
    do_move: bool,
) -> Result<(u32, String), String> {
    let emit: Emit = Arc::new(move |name, payload| {
        let _ = app.emit(name, payload);
    });
    spawn_paste(state.inner(), emit, src_remote, src_path, is_dir, dst_remote, dst_dir, do_move)
}

/// 転送ジョブを開始してIDと表示名を返す
#[tauri::command]
pub fn start_transfer(
    app: AppHandle,
    state: State<Arc<JobState>>,
    direction: String,
    remote: String,
    path: String,
    local: Option<String>,
    is_dir: Option<bool>,
) -> Result<(u32, String), String> {
    let emit: Emit = Arc::new(move |name, payload| {
        let _ = app.emit(name, payload);
    });
    spawn_transfer(
        state.inner(),
        emit,
        &direction,
        remote,
        path,
        local.unwrap_or_default(),
        is_dir.unwrap_or(false),
    )
}

/// 同期ジョブを開始してIDを返す(GUIに依存しない本体)
pub fn spawn_job(
    jobs: &Arc<JobState>,
    emit: Emit,
    source: String,
    dest: String,
    watch: bool,
) -> Result<u32, String> {
    spawn_job_with(jobs, emit, source, dest, watch, SyncOptions::default())
}

/// オプション(同期方式・ドライラン・速度制限・除外)つきで同期ジョブを開始する
pub fn spawn_job_with(
    jobs: &Arc<JobState>,
    emit: Emit,
    source: String,
    dest: String,
    watch: bool,
    mut opts: SyncOptions,
) -> Result<u32, String> {
    opts.normalize()?;
    let emit = crate::history::wrap(emit, format!("{source} → {dest}"), "sync");
    if watch && !Path::new(&source).is_dir() {
        return Err("変更検知は、同期元がこのパソコン上の既存フォルダのときだけ使えます".to_string());
    }
    let (id, stop, child) = register_job(jobs)?;
    let emit = with_job_kind(emit, "sync");

    let jobs = jobs.clone();
    std::thread::spawn(move || {
        run_job(emit, id, source, dest, watch, opts, SyncJobHandle { stop, child });
        if let Ok(mut m) = jobs.jobs.lock() {
            m.remove(&id);
        }
    });
    Ok(id)
}

/// 同期ジョブを停止する(GUIに依存しない本体)
pub fn stop_job(jobs: &Arc<JobState>, id: u32) -> Result<(), String> {
    let m = jobs.jobs.lock().map_err(|_| "内部状態のロックに失敗しました".to_string())?;
    match m.get(&id) {
        Some(job) => {
            job.stop.store(true, Ordering::SeqCst);
            if let Some(c) = job.child.lock().unwrap().as_mut() {
                let _ = c.kill();
            }
            Ok(())
        }
        None => Err("そのジョブは既に終了しています".to_string()),
    }
}

#[tauri::command]
pub fn start_sync(
    app: AppHandle,
    state: State<Arc<JobState>>,
    source: String,
    dest: String,
    watch: Option<bool>,
    options: Option<SyncOptions>,
) -> Result<u32, String> {
    let emit: Emit = Arc::new(move |name, payload| {
        let _ = app.emit(name, payload);
    });
    spawn_job_with(state.inner(), emit, source, dest, watch.unwrap_or(false), options.unwrap_or_default())
}

#[tauri::command]
pub fn stop_sync(state: State<Arc<JobState>>, id: u32) -> Result<(), String> {
    stop_job(state.inner(), id)
}

/// マウントの設定
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct MountOptions {
    /// 読み取り専用でマウントする
    #[serde(default)]
    pub read_only: bool,
    /// VFSキャッシュ方式: off / minimal / writes / full。空は writes
    #[serde(default)]
    pub cache_mode: String,
    /// キャッシュの保存先・最大サイズ・保持期間(設定画面の値。空なら指定しない)
    #[serde(default)]
    pub cache_dir: String,
    #[serde(default)]
    pub cache_max_size: String,
    #[serde(default)]
    pub cache_max_age: String,
}

/// `rclone mount` の引数を組み立てる(不正な値は弾く)
pub fn mount_args(remote: &str, mount_point: &str, opts: &MountOptions) -> Result<Vec<String>, String> {
    if mount_point.trim().is_empty() {
        return Err("マウント先を入力してください".to_string());
    }
    let cache = match opts.cache_mode.trim() {
        "" => "writes",
        c @ ("off" | "minimal" | "writes" | "full") => c,
        other => return Err(format!("不明なキャッシュ方式です: {other}")),
    };
    let mut a = vec![
        "mount".to_string(),
        format!("{remote}:"),
        mount_point.trim().to_string(),
        "--vfs-cache-mode".to_string(),
        cache.to_string(),
    ];
    if opts.read_only {
        a.push("--read-only".to_string());
    }
    let (dir, size, age) = (opts.cache_dir.trim(), opts.cache_max_size.trim(), opts.cache_max_age.trim());
    if !dir.is_empty() {
        a.push(format!("--cache-dir={dir}"));
    }
    if !size.is_empty() {
        if !crate::types::valid_bwlimit(size) {
            return Err("キャッシュの最大サイズは「10G」「500M」のように数字+単位で入力してください".to_string());
        }
        a.push(format!("--vfs-cache-max-size={size}"));
    }
    if !age.is_empty() {
        if !crate::types::valid_duration(age) {
            return Err("キャッシュの保持期間は「1h」「7d」のように数字+単位で入力してください".to_string());
        }
        a.push(format!("--vfs-cache-max-age={age}"));
    }
    Ok(a)
}

/// マウントを開始する本体。すぐ終了した(FUSE/WinFspが無い等)場合はエラーの内容を返す。
pub fn launch_mount(state: &MountState, remote: &str, mount_point: &str, opts: &MountOptions) -> Result<(), String> {
    let args = mount_args(remote, mount_point, opts)?;
    let key = mount_point.trim().to_string();
    {
        let mut map = state.0.lock().map_err(|_| "内部状態のロックに失敗しました".to_string())?;
        if let Some(c) = map.get_mut(&key) {
            if matches!(c.try_wait(), Ok(None)) {
                return Err("そのマウント先は既にマウント中です".to_string());
            }
            map.remove(&key);
        }
    }
    let mut child = rclone_cmd()
        .args(&args)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("マウントの開始に失敗しました: {e}"))?;
    // 起動に失敗するとすぐ終了するので、少し待って確かめる
    for _ in 0..15 {
        std::thread::sleep(Duration::from_millis(100));
        if let Ok(Some(status)) = child.try_wait() {
            let mut err = String::new();
            if let Some(mut e) = child.stderr.take() {
                use std::io::Read;
                let _ = e.read_to_string(&mut err);
            }
            let tail: Vec<&str> = err.lines().rev().take(4).collect();
            let tail = tail.into_iter().rev().collect::<Vec<_>>().join("\n");
            return Err(format!("マウントできませんでした({status})\n{tail}"));
        }
    }
    // 動き続けている。出力を読み捨てて、パイプが詰まって止まらないようにする
    if let Some(mut e) = child.stderr.take() {
        std::thread::spawn(move || {
            let _ = std::io::copy(&mut e, &mut std::io::sink());
        });
    }
    let mut map = state.0.lock().map_err(|_| "内部状態のロックに失敗しました".to_string())?;
    map.insert(key, child);
    Ok(())
}

/// `rclone mount` をバックグラウンドで起動する
#[tauri::command(async)]
pub fn start_mount(
    state: State<MountState>,
    remote: String,
    mount_point: String,
    options: Option<MountOptions>,
) -> Result<(), String> {
    let mut opts = options.unwrap_or_default();
    // キャッシュの設定は、設定画面の値を使う
    let st = crate::settings::current();
    opts.cache_dir = st.cache_dir;
    opts.cache_max_size = st.cache_max_size;
    opts.cache_max_age = st.cache_max_age;
    launch_mount(state.inner(), &remote, &mount_point, &opts)
}

/// 動いているマウントの一覧(終了済みのものは取り除く)
#[tauri::command]
pub fn list_mounts(state: State<MountState>) -> Result<Vec<String>, String> {
    let mut map = state.0.lock().map_err(|_| "内部状態のロックに失敗しました".to_string())?;
    map.retain(|_, c| matches!(c.try_wait(), Ok(None)));
    let mut v: Vec<String> = map.keys().cloned().collect();
    v.sort();
    Ok(v)
}

/// アプリ終了時に、すべてのマウントを止める
pub fn stop_all_mounts(state: &MountState) {
    if let Ok(mut map) = state.0.lock() {
        for (_, mut c) in map.drain() {
            let _ = c.kill();
        }
    }
}

/// マウント中のプロセスを終了してアンマウントする
#[tauri::command]
pub fn stop_mount(state: State<MountState>, mount_point: String) -> Result<(), String> {
    let mut map = state.0.lock().map_err(|_| "内部状態のロックに失敗しました".to_string())?;
    if let Some(mut child) = map.remove(mount_point.trim()) {
        let _ = child.kill();
        let _ = child.wait();
        Ok(())
    } else {
        Err("指定されたマウントポイントは見つかりませんでした".to_string())
    }
}

#[cfg(test)]
mod tests {
    //! rclone が PATH にあることが前提(CIでインストールする)。
    use super::*;
    use std::fs;
    use std::time::Instant;

    fn recorder() -> (Emit, Arc<Mutex<Vec<(String, Value)>>>) {
        let log = Arc::new(Mutex::new(Vec::new()));
        let l = log.clone();
        let emit: Emit = Arc::new(move |n, v| l.lock().unwrap().push((n.to_string(), v)));
        (emit, log)
    }

    fn states(log: &Arc<Mutex<Vec<(String, Value)>>>, id: u32) -> Vec<String> {
        log.lock()
            .unwrap()
            .iter()
            .filter(|(n, v)| n == "sync-state" && v["id"] == id)
            .map(|(_, v)| v["state"].as_str().unwrap().to_string())
            .collect()
    }

    fn wait(what: &str, secs: u64, mut f: impl FnMut() -> bool) {
        let end = Instant::now() + Duration::from_secs(secs);
        while Instant::now() < end {
            if f() {
                return;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        panic!("タイムアウト: {what}");
    }

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("rclonehub-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn same_command_runs_concurrently() {
        let src = tmp("c-src");
        fs::write(src.join("a.txt"), "hello\n").unwrap();
        let (d1, d2, d3) = (tmp("c-d1"), tmp("c-d2"), tmp("c-d3"));
        let jobs = Arc::new(JobState::default());
        let (emit, log) = recorder();
        let s = src.to_string_lossy().to_string();
        let ids: Vec<u32> = [&d1, &d2, &d3]
            .iter()
            .map(|d| spawn_job(&jobs, emit.clone(), s.clone(), d.to_string_lossy().to_string(), false).unwrap())
            .collect();
        // 同じ同期元で同時に3つ(IDは全て異なる)
        assert_eq!(ids.len(), 3);
        assert!(ids[0] != ids[1] && ids[1] != ids[2]);
        for (id, d) in ids.iter().zip([&d1, &d2, &d3]) {
            wait("同期完了", 60, || states(&log, *id).contains(&"done".to_string()));
            assert_eq!(fs::read_to_string(d.join("a.txt")).unwrap(), "hello\n");
        }
    }

    #[test]
    fn same_source_and_dest_twice_is_allowed() {
        let src = tmp("t-src");
        fs::write(src.join("a.txt"), "x").unwrap();
        let dst = tmp("t-dst");
        let jobs = Arc::new(JobState::default());
        let (emit, log) = recorder();
        let (s, d) = (src.to_string_lossy().to_string(), dst.to_string_lossy().to_string());
        let a = spawn_job(&jobs, emit.clone(), s.clone(), d.clone(), false).unwrap();
        let b = spawn_job(&jobs, emit.clone(), s, d, false).unwrap();
        assert_ne!(a, b);
        for id in [a, b] {
            wait("完了", 60, || {
                let st = states(&log, id);
                st.contains(&"done".to_string()) || st.contains(&"failed".to_string())
            });
        }
    }

    #[test]
    fn watch_mode_syncs_changes_and_can_stop() {
        let src = tmp("w-src");
        fs::write(src.join("first.txt"), "1").unwrap();
        let dst = tmp("w-dst");
        let jobs = Arc::new(JobState::default());
        let (emit, log) = recorder();
        let id = spawn_job(
            &jobs,
            emit,
            src.to_string_lossy().to_string(),
            dst.to_string_lossy().to_string(),
            true,
        )
        .unwrap();
        // 最初の同期が済み、監視状態になる
        wait("監視状態", 60, || states(&log, id).contains(&"idle".to_string()));
        assert!(dst.join("first.txt").exists());

        // 同期元にファイルを追加 → 自動で同期先へ反映される
        fs::write(src.join("second.txt"), "2").unwrap();
        wait("追加ファイルの自動同期", 30, || dst.join("second.txt").exists());

        // 同期元で削除 → 同期先からも消える
        fs::remove_file(src.join("first.txt")).unwrap();
        wait("削除の自動同期", 30, || !dst.join("first.txt").exists());

        stop_job(&jobs, id).unwrap();
        wait("停止", 15, || states(&log, id).contains(&"stopped".to_string()));
        wait("ジョブ一覧から消える", 5, || jobs.jobs.lock().unwrap().is_empty());
        // 停止後の変更は反映されない
        fs::write(src.join("third.txt"), "3").unwrap();
        std::thread::sleep(Duration::from_secs(4));
        assert!(!dst.join("third.txt").exists());
    }

    #[test]
    fn watch_rejects_non_local_source() {
        let jobs = Arc::new(JobState::default());
        let (emit, _log) = recorder();
        assert!(spawn_job(&jobs, emit, "remote:path".into(), "/tmp/x".into(), true).is_err());
    }

    #[test]
    fn file_operations_roundtrip() {
        use base64::Engine;
        let root = tmp("ops");
        let r = ":local";
        let p = |x: &str| format!("{}/{x}", root.to_string_lossy());

        make_dir(r.into(), p("sub")).unwrap();
        assert!(root.join("sub").is_dir());

        let data = base64::engine::general_purpose::STANDARD.encode("こんにちは");
        upload_file(r.into(), p("sub"), "a.txt".into(), data).unwrap();
        assert_eq!(fs::read_to_string(root.join("sub/a.txt")).unwrap(), "こんにちは");

        rename_entry(r.into(), p("sub/a.txt"), p("sub/b.txt")).unwrap();
        assert!(!root.join("sub/a.txt").exists() && root.join("sub/b.txt").exists());

        // フォルダの名前変更
        rename_entry(r.into(), p("sub"), p("sub2")).unwrap();
        assert!(root.join("sub2/b.txt").exists() && !root.join("sub").exists());

        // ダウンロード(同名があれば連番)
        let dl = tmp("ops-dl");
        let saved = download_to(r, &p("sub2/b.txt"), &dl).unwrap();
        assert_eq!(fs::read_to_string(&saved).unwrap(), "こんにちは");
        let saved2 = download_to(r, &p("sub2/b.txt"), &dl).unwrap();
        assert_ne!(saved, saved2);
        assert!(saved2.ends_with("b (1).txt"));

        delete_entry(r.into(), p("sub2/b.txt"), false).unwrap();
        assert!(!root.join("sub2/b.txt").exists());
        delete_entry(r.into(), p("sub2"), true).unwrap();
        assert!(!root.join("sub2").exists());

        assert!(upload_file(r.into(), p(""), "../x".into(), String::new()).is_err());
    }

    fn wait_transfer(log: &Arc<Mutex<Vec<(String, Value)>>>, id: u32) -> String {
        let mut last = String::new();
        wait("転送の完了", 60, || {
            let st = states(log, id);
            last = st.last().cloned().unwrap_or_default();
            ["done", "failed", "stopped"].contains(&last.as_str())
        });
        // 転送ジョブのイベントには job="transfer" が付く
        assert!(log
            .lock()
            .unwrap()
            .iter()
            .filter(|(n, v)| n == "sync-state" && v["id"] == id)
            .all(|(_, v)| v["job"] == "transfer"));
        last
    }

    #[test]
    fn transfers_upload_and_download_files_and_folders() {
        let root = tmp("tr");
        let r = ":local";
        let jobs = Arc::new(JobState::default());
        let (emit, log) = recorder();

        // アップロード(ファイル)
        let local_file = root.join("local-a.txt");
        fs::write(&local_file, "file-data").unwrap();
        let remote_dir = root.join("remote");
        fs::create_dir_all(&remote_dir).unwrap();
        let rd = remote_dir.to_string_lossy().to_string();
        let (id, _) = spawn_transfer(&jobs, emit.clone(), "upload", r.into(), rd.clone(), local_file.to_string_lossy().to_string(), false).unwrap();
        assert_eq!(wait_transfer(&log, id), "done");
        assert_eq!(fs::read_to_string(remote_dir.join("local-a.txt")).unwrap(), "file-data");

        // アップロード(フォルダ。中のファイルごと、フォルダ名のまま)
        let local_dir = root.join("album");
        fs::create_dir_all(local_dir.join("deep")).unwrap();
        fs::write(local_dir.join("deep/x.bin"), "xx").unwrap();
        let (id, _) = spawn_transfer(&jobs, emit.clone(), "upload", r.into(), rd.clone(), local_dir.to_string_lossy().to_string(), true).unwrap();
        assert_eq!(wait_transfer(&log, id), "done");
        assert_eq!(fs::read_to_string(remote_dir.join("album/deep/x.bin")).unwrap(), "xx");

        // ダウンロード(ファイル)。同名があれば連番
        let dl = tmp("tr-dl");
        let dls = dl.to_string_lossy().to_string();
        let src_file = format!("{rd}/local-a.txt");
        for expect in ["local-a.txt", "local-a (1).txt"] {
            let (id, _) = spawn_transfer(&jobs, emit.clone(), "download", r.into(), src_file.clone(), dls.clone(), false).unwrap();
            assert_eq!(wait_transfer(&log, id), "done");
            assert_eq!(fs::read_to_string(dl.join(expect)).unwrap(), "file-data");
        }

        // ダウンロード(フォルダ)
        let (id, _) = spawn_transfer(&jobs, emit.clone(), "download", r.into(), format!("{rd}/album"), dls.clone(), true).unwrap();
        assert_eq!(wait_transfer(&log, id), "done");
        assert_eq!(fs::read_to_string(dl.join("album/deep/x.bin")).unwrap(), "xx");

        // 存在しないものは受け付けない / 不正な指定
        assert!(spawn_transfer(&jobs, emit.clone(), "upload", r.into(), rd.clone(), "/no/such/file".into(), false).is_err());
        assert!(spawn_transfer(&jobs, emit, "sideways", r.into(), rd, "x".into(), false).is_err());
    }

    #[test]
    fn transfer_can_be_stopped() {
        let root = tmp("trs");
        let big = root.join("big.bin");
        // 帯域制限なしだと一瞬で終わるので、ファイル自体を大きめにして停止を試みる
        fs::write(&big, vec![0u8; 64 * 1024 * 1024]).unwrap();
        let dst = root.join("dst");
        fs::create_dir_all(&dst).unwrap();
        let jobs = Arc::new(JobState::default());
        let (emit, log) = recorder();
        let (id, _) = spawn_transfer(&jobs, emit, "upload", ":local".into(), dst.to_string_lossy().to_string(), big.to_string_lossy().to_string(), false).unwrap();
        let _ = stop_job(&jobs, id); // 終わっていれば「既に終了」のエラーになるだけ
        let last = wait_transfer(&log, id);
        assert!(last == "stopped" || last == "done", "state={last}");
    }

    #[test]
    fn paste_copies_and_moves_between_locations() {
        let root = tmp("paste");
        let r = ":local";
        let rd = |x: &str| format!("{}/{x}", root.to_string_lossy());
        fs::create_dir_all(root.join("a/sub")).unwrap();
        fs::create_dir_all(root.join("b")).unwrap();
        fs::write(root.join("a/f.txt"), "F").unwrap();
        fs::write(root.join("a/sub/g.txt"), "G").unwrap();
        let jobs = Arc::new(JobState::default());
        let (emit, log) = recorder();

        // ファイルのコピー(元は残る)
        let (id, _) = spawn_paste(&jobs, emit.clone(), r.into(), rd("a/f.txt"), false, r.into(), rd("b"), false).unwrap();
        assert_eq!(wait_transfer(&log, id), "done");
        assert_eq!(fs::read_to_string(root.join("b/f.txt")).unwrap(), "F");
        assert!(root.join("a/f.txt").exists());

        // フォルダの移動(元は消える)
        let (id, _) = spawn_paste(&jobs, emit.clone(), r.into(), rd("a/sub"), true, r.into(), rd("b"), true).unwrap();
        assert_eq!(wait_transfer(&log, id), "done");
        assert_eq!(fs::read_to_string(root.join("b/sub/g.txt")).unwrap(), "G");
        assert!(!root.join("a/sub").exists());

        // 同じ場所へのコピーは別名になる / 移動は断る / 自分自身の中は断る
        let (id, _) = spawn_paste(&jobs, emit.clone(), r.into(), rd("b/f.txt"), false, r.into(), rd("b"), false).unwrap();
        assert_eq!(wait_transfer(&log, id), "done");
        assert!(root.join("b/f (コピー).txt").exists());
        assert!(spawn_paste(&jobs, emit.clone(), r.into(), rd("b/f.txt"), false, r.into(), rd("b"), true).is_err());
        assert!(spawn_paste(&jobs, emit, r.into(), rd("b/sub"), true, r.into(), rd("b/sub/inner"), false).is_err());
    }

    #[test]
    fn folder_size_and_link_errors() {
        let root = tmp("size");
        fs::write(root.join("a.bin"), vec![0u8; 1000]).unwrap();
        fs::write(root.join("b.bin"), vec![0u8; 24]).unwrap();
        let s = folder_size(":local".into(), root.to_string_lossy().to_string()).unwrap();
        assert_eq!((s.count, s.bytes), (2, 1024));
        // ローカルは共有リンクに対応していないので、エラーとして返る(落ちない)
        assert!(public_link(":local".into(), root.join("a.bin").to_string_lossy().to_string(), None).is_err());
        // 不正な有効期限は、rcloneを呼ぶ前に断る
        let bad = LinkOptions { expire: "soon".into(), unlink: false };
        let e = public_link(":local".into(), "x".into(), Some(bad)).unwrap_err();
        assert!(e.contains("有効期限"), "{e}");
    }

    #[test]
    fn sync_options_copy_exclude_and_dry_run() {
        let root = tmp("opts");
        let src = root.join("src");
        let dst = root.join("dst");
        fs::create_dir_all(&src).unwrap();
        fs::create_dir_all(&dst).unwrap();
        fs::write(src.join("keep.txt"), "k").unwrap();
        fs::write(src.join("skip.tmp"), "t").unwrap();
        fs::write(dst.join("old.txt"), "o").unwrap();
        let jobs = Arc::new(JobState::default());
        let (emit, log) = recorder();
        let s = src.to_string_lossy().to_string();
        let d = dst.to_string_lossy().to_string();
        let run = |opts: SyncOptions| {
            let id = spawn_job_with(&jobs, emit.clone(), s.clone(), d.clone(), false, opts).unwrap();
            wait("同期の終了", 30, || states(&log, id).last().map(|x| x == "done" || x == "failed").unwrap_or(false));
            assert_eq!(states(&log, id).last().unwrap(), "done");
        };

        // ドライラン: 何も変わらない
        run(SyncOptions { dry_run: true, ..Default::default() });
        assert!(log.lock().unwrap().iter().any(|(_, v)| v["line"].as_str().map(|l| l.contains("ドライラン結果") && l.contains("削除 1 件")).unwrap_or(false)));
        assert!(!dst.join("keep.txt").exists());
        assert!(dst.join("old.txt").exists());

        // コピー+除外: 追加だけ行い、削除しない。*.tmp は送らない
        run(SyncOptions { mode: "copy".into(), excludes: vec!["*.tmp".into()], bwlimit: "10M".into(), ..Default::default() });
        assert!(dst.join("keep.txt").exists());
        assert!(!dst.join("skip.tmp").exists());
        assert!(dst.join("old.txt").exists());

        // 同期: 同期先にだけあるファイルは消える
        run(SyncOptions { excludes: vec!["*.tmp".into()], ..Default::default() });
        assert!(!dst.join("old.txt").exists());

        // 不正な設定は開始前に弾く
        assert!(spawn_job_with(&jobs, emit.clone(), s.clone(), d.clone(), false, SyncOptions { bwlimit: "abc".into(), ..Default::default() }).is_err());
    }

    #[test]
    fn interval_runs_repeatedly_until_stopped() {
        let root = tmp("interval");
        let src = root.join("src");
        let dst = root.join("dst");
        fs::create_dir_all(&src).unwrap();
        fs::create_dir_all(&dst).unwrap();
        fs::write(src.join("a.txt"), "a").unwrap();
        let jobs = Arc::new(JobState::default());
        let (emit, log) = recorder();
        let opts = SyncOptions { interval_secs: 2, ..Default::default() };
        let id = spawn_job_with(&jobs, emit, src.to_string_lossy().into(), dst.to_string_lossy().into(), false, opts).unwrap();
        wait("最初の同期", 30, || dst.join("a.txt").exists());
        // 変更検知なしでも、次の定期実行で新しいファイルが届く
        fs::write(src.join("b.txt"), "b").unwrap();
        wait("定期実行", 30, || dst.join("b.txt").exists());
        assert!(states(&log, id).iter().any(|x| x == "idle"));
        stop_job(&jobs, id).unwrap();
        wait("停止", 15, || states(&log, id).last().map(|x| x == "stopped").unwrap_or(false));
    }

    #[test]
    fn mount_args_validation_and_options() {
        let o = MountOptions::default();
        assert_eq!(
            mount_args("r", "/mnt/x", &o).unwrap(),
            vec!["mount", "r:", "/mnt/x", "--vfs-cache-mode", "writes"]
        );
        let o = MountOptions { read_only: true, cache_mode: "full".into(), ..Default::default() };
        let a = mount_args("r", "X:", &o).unwrap();
        assert!(a.contains(&"--read-only".to_string()) && a.contains(&"full".to_string()));
        assert!(mount_args("r", " ", &MountOptions::default()).is_err());
        let o = MountOptions { cache_dir: "D:/c".into(), cache_max_size: "10G".into(), cache_max_age: "7d".into(), ..Default::default() };
        let a = mount_args("r", "X:", &o).unwrap();
        assert!(a.contains(&"--cache-dir=D:/c".to_string()));
        assert!(a.contains(&"--vfs-cache-max-size=10G".to_string()));
        assert!(a.contains(&"--vfs-cache-max-age=7d".to_string()));
        assert!(mount_args("r", "X:", &MountOptions { cache_max_size: "big".into(), ..Default::default() }).is_err());
        assert!(mount_args("r", "X:", &MountOptions { cache_max_age: "long".into(), ..Default::default() }).is_err());
        assert!(mount_args("r", "/m", &MountOptions { cache_mode: "turbo".into(), ..Default::default() }).is_err());
    }

    #[test]
    fn failed_mount_reports_error_instead_of_pretending() {
        let state = MountState::default();
        let dir = tmp("mountfail");
        let err = launch_mount(&state, "no-such-remote-xyz", &dir.to_string_lossy(), &MountOptions::default()).unwrap_err();
        assert!(err.contains("マウントできませんでした"), "{err}");
        assert!(state.0.lock().unwrap().is_empty());
    }

    #[test]
    fn read_file_returns_contents() {
        use base64::Engine;
        let root = tmp("readfile");
        fs::write(root.join("a.txt"), "こんにちは").unwrap();
        let b64 = read_file(":local".into(), root.join("a.txt").to_string_lossy().to_string()).unwrap();
        let bytes = base64::engine::general_purpose::STANDARD.decode(b64).unwrap();
        assert_eq!(String::from_utf8(bytes).unwrap(), "こんにちは");
        assert!(read_file(":local".into(), root.join("missing").to_string_lossy().to_string()).is_err());
        // 先頭だけ読む(「こんにちは」は1文字3バイトなので、6バイトで「こん」)
        let head = read_file_head(":local".into(), root.join("a.txt").to_string_lossy().to_string(), 6).unwrap();
        let head = base64::engine::general_purpose::STANDARD.decode(head).unwrap();
        assert_eq!(String::from_utf8(head).unwrap(), "こん");
    }

    #[test]
    fn search_finds_files_recursively_and_caps_results() {
        let root = tmp("search");
        fs::create_dir_all(root.join("a/deep")).unwrap();
        fs::write(root.join("Report.txt"), "").unwrap();
        fs::write(root.join("a/deep/my-report.md"), "").unwrap();
        fs::write(root.join("a/other.txt"), "").unwrap();
        let hits = search_files(":local".into(), root.to_string_lossy().to_string(), "REPORT".into(), None).unwrap();
        let mut sorted = hits.clone();
        sorted.sort();
        assert_eq!(sorted, vec!["Report.txt", "a/deep/my-report.md"]);
        let one = search_files(":local".into(), root.to_string_lossy().to_string(), "report".into(), Some(1)).unwrap();
        assert_eq!(one.len(), 1);
        assert!(search_files(":local".into(), root.to_string_lossy().to_string(), " ".into(), None).is_err());
    }

    #[test]
    fn check_remote_reports_reachable_and_unreachable() {
        // 実在するローカルは成功(空でも)、存在しないリモートは理由つきで失敗
        assert!(check_remote(":local".into()).is_ok());
        let err = check_remote("no-such-remote-xyz".into()).unwrap_err();
        assert!(!err.is_empty());
    }
}
