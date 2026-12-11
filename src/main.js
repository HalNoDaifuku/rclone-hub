// バンドラーを使わないため、Tauriが注入するグローバルAPI(withGlobalTauri)を使う
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const $ = (id) => document.getElementById(id);

// --- 画面切り替え ---
const navItems = document.querySelectorAll(".nav-item");
const views = document.querySelectorAll(".view");
function showView(name) {
  navItems.forEach((b) => b.classList.toggle("active", b.dataset.view === name));
  views.forEach((v) => v.classList.toggle("active", v.id === `view-${name}`));
}
navItems.forEach((btn) => btn.addEventListener("click", () => showView(btn.dataset.view)));

// --- リモート一覧の読み込み(ブラウズ/マウントの<select>に反映) ---
async function loadRemotes() {
  try {
    const remotes = await invoke("list_remotes");
    for (const sel of [$("remote-select"), $("mount-remote-select")]) {
      sel.innerHTML = "";
      for (const r of remotes) {
        const opt = document.createElement("option");
        opt.value = r;
        opt.textContent = r;
        sel.appendChild(opt);
      }
    }
    return remotes;
  } catch (e) {
    console.error("リモート一覧の取得に失敗:", e);
    return [];
  }
}

// --- ブラウズ ---
function messageRow(text) {
  const tr = document.createElement("tr");
  const td = document.createElement("td");
  td.colSpan = 5;
  td.textContent = text;
  tr.appendChild(td);
  return tr;
}

function joinPath(base, name) {
  const b = base.replace(/\/+$/, "");
  if (b) return `${b}/${name}`;
  return base.startsWith("/") ? `/${name}` : name;
}

function parentPath(p) {
  const parts = p.replace(/\/+$/, "").split("/").filter(Boolean);
  parts.pop();
  return parts.join("/");
}

function cell(text) {
  const td = document.createElement("td");
  td.textContent = text;
  return td;
}

async function listCurrent() {
  const remote = $("remote-select").value;
  const path = $("path-input").value;
  const tbody = $("file-list");
  tbody.replaceChildren(messageRow("読み込み中..."));
  if (!remote) {
    tbody.replaceChildren(messageRow("リモートがありません。rclone の設定を確認してください。"));
    return;
  }
  try {
    const files = await invoke("list_path", { remote, path });
    tbody.replaceChildren();
    if (files.length === 0) tbody.appendChild(messageRow("(空です)"));
    for (const f of files) {
      const tr = document.createElement("tr");
      // ファイル名は外部由来の文字列なので、HTMLとして解釈させず textContent で入れる
      const name = cell((f.IsDir ? "📁 " : "") + f.Name);
      const full = joinPath(path, f.Name);
      tr.append(name, cell(f.IsDir ? "フォルダ" : "ファイル"), cell(f.IsDir ? "-" : String(f.Size)), cell(f.ModTime ?? ""), actionCell(remote, full, f));
      if (f.IsDir) {
        tr.classList.add("is-dir");
        tr.addEventListener("click", () => {
          $("path-input").value = full;
          listCurrent();
        });
      }
      tbody.appendChild(tr);
    }
  } catch (e) {
    tbody.replaceChildren(messageRow(`エラー: ${e}`));
  }
}

$("btn-list").addEventListener("click", listCurrent);
$("btn-up").addEventListener("click", () => {
  $("path-input").value = parentPath($("path-input").value);
  listCurrent();
});
$("remote-select").addEventListener("change", () => {
  $("path-input").value = "";
});


// --- ファイル操作(新しいフォルダ / アップロード / ダウンロード / 名前変更 / 削除) ---
const isMobile = () => document.body.classList.contains("mobile");

/** 入力ダイアログ/確認ダイアログ。OKなら入力値(確認のみなら true)、キャンセルなら null */
function askDialog({ title, message = "", input = false, initial = "", okLabel = "OK" }) {
  const dlg = $("dlg");
  $("dlg-title").textContent = title;
  $("dlg-message").textContent = message;
  const inp = $("dlg-input");
  inp.hidden = !input;
  inp.value = initial;
  $("dlg-ok").textContent = okLabel;
  return new Promise((resolve) => {
    dlg.addEventListener(
      "close",
      () => resolve(dlg.returnValue === "ok" ? (input ? inp.value.trim() : true) : null),
      { once: true },
    );
    dlg.returnValue = "cancel";
    dlg.showModal();
    if (input) {
      inp.focus();
      inp.select();
    }
  });
}

function browseMsg(text) {
  $("browse-msg").textContent = text;
}

async function runOp(label, fn) {
  browseMsg(`${label}...`);
  try {
    const done = await fn();
    browseMsg(done ? `${label}: ${done}` : `${label}しました`);
    await listCurrent();
  } catch (e) {
    browseMsg(`${label}に失敗しました: ${e}`);
  }
}

function actionButton(icon, title, onClick) {
  const b = document.createElement("button");
  b.textContent = icon;
  b.title = title;
  b.addEventListener("click", (ev) => {
    ev.stopPropagation(); // 行クリック(フォルダを開く)と区別する
    onClick();
  });
  return b;
}

function actionCell(remote, full, f) {
  const td = document.createElement("td");
  td.className = "actions";
  if (!f.IsDir) td.appendChild(actionButton("⬇", "ダウンロード", () => downloadEntry(remote, full, f.Name)));
  td.appendChild(actionButton("✏️", "名前変更", () => renameEntry(remote, full, f)));
  td.appendChild(actionButton("🗑", "削除", () => deleteEntry(remote, full, f)));
  return td;
}

async function renameEntry(remote, full, f) {
  const name = await askDialog({ title: "名前を変更", initial: f.Name });
  if (!name || name === f.Name) return;
  if (name.includes("/")) return browseMsg("名前に / は使えません");
  const to = joinPath(parentPathKeepAbs(full), name);
  await runOp("名前変更", () => invoke("rename_entry", { remote, from: full, to, isDir: f.IsDir }));
}

// 絶対パス("/a/b")でも相対パス("a/b")でも、1つ上のフォルダを返す
function parentPathKeepAbs(p) {
  const abs = p.startsWith("/");
  const up = parentPath(p);
  return abs ? `/${up}` : up;
}

async function deleteEntry(remote, full, f) {
  const ok = await askDialog({
    title: "削除しますか?",
    message: f.IsDir ? `フォルダ「${f.Name}」を中身ごと削除します。元に戻せません。` : `「${f.Name}」を削除します。元に戻せません。`,
    okLabel: "削除",
  });
  if (!ok) return;
  await runOp("削除", () => invoke("delete_entry", { remote, path: full, isDir: f.IsDir }));
}

async function downloadEntry(remote, full, name) {
  browseMsg("ダウンロード中...");
  try {
    if (!isMobile()) {
      const saved = await invoke("download_file", { remote, path: full });
      browseMsg(`保存しました: ${saved}`);
      return;
    }
    const b64 = await invoke("read_file", { remote, path: full });
    const bin = atob(b64);
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
    const file = new File([bytes], name);
    if (navigator.canShare && navigator.canShare({ files: [file] })) {
      await navigator.share({ files: [file], title: name }); // 共有シートから保存・開く
      browseMsg(`${name} を共有しました`);
    } else {
      const a = document.createElement("a");
      a.href = URL.createObjectURL(file);
      a.download = name;
      document.body.appendChild(a);
      a.click();
      a.remove();
      browseMsg(`${name} を保存しました`);
    }
  } catch (e) {
    if (e && e.name === "AbortError") return browseMsg("");
    browseMsg(`ダウンロードに失敗しました: ${e}`);
  }
}

$("btn-mkdir").addEventListener("click", async () => {
  const remote = $("remote-select").value;
  if (!remote) return;
  const name = await askDialog({ title: "新しいフォルダ", input: true, initial: "" });
  if (!name) return;
  if (name.includes("/")) return browseMsg("名前に / は使えません");
  await runOp("フォルダ作成", () => invoke("make_dir", { remote, path: joinPath($("path-input").value, name) }));
});

$("btn-upload").addEventListener("click", () => $("upload-input").click());
$("upload-input").addEventListener("change", async (ev) => {
  const remote = $("remote-select").value;
  const dir = $("path-input").value;
  const files = Array.from(ev.target.files ?? []);
  ev.target.value = "";
  if (!remote || files.length === 0) return;
  await runOp("アップロード", async () => {
    for (const [i, file] of files.entries()) {
      browseMsg(`アップロード中 (${i + 1}/${files.length}): ${file.name}`);
      const data = await new Promise((resolve, reject) => {
        const r = new FileReader();
        r.onload = () => resolve(String(r.result).split(",")[1] ?? "");
        r.onerror = () => reject(r.error);
        r.readAsDataURL(file);
      });
      await invoke("upload_file", { remote, dir, name: file.name, data });
    }
    return `${files.length} 件`;
  });
});

// --- 同期(ジョブごとにカードを表示。同じ内容のジョブも同時に複数実行できる) ---
const jobs = new Map(); // id -> { card, log, progress, state, stopBtn }
const STATE_LABEL = {
  running: "同期中",
  idle: "変更を監視中",
  "idle-error": "変更を監視中(前回の同期でエラー)",
  done: "同期完了",
  failed: "失敗",
  stopped: "停止しました",
};
const ACTIVE_STATES = ["running", "idle", "idle-error"];

function addLog(job, text) {
  job.log.textContent += text + "\n";
  job.log.scrollTop = job.log.scrollHeight;
}

function createJobCard(id, title, watch) {
  const card = document.createElement("div");
  card.className = "job-card";
  card.dataset.jobId = String(id);

  const head = document.createElement("div");
  head.className = "job-head";
  const name = document.createElement("span");
  name.className = "job-title";
  name.textContent = `#${id} ${title}${watch ? "(変更検知)" : ""}`;
  const state = document.createElement("span");
  state.className = "job-state";
  const stopBtn = document.createElement("button");
  stopBtn.className = "job-stop desktop-only";
  stopBtn.textContent = "停止";
  const closeBtn = document.createElement("button");
  closeBtn.className = "job-close";
  closeBtn.textContent = "閉じる";
  closeBtn.hidden = true;
  head.append(name, state, stopBtn, closeBtn);

  const progress = document.createElement("div");
  progress.className = "job-progress";
  const log = document.createElement("pre");
  log.className = "log-box";
  card.append(head, progress, log);
  $("job-list").prepend(card);

  const job = { card, log, progress, stateEl: state, stopBtn, closeBtn, state: "running" };
  stopBtn.addEventListener("click", async () => {
    stopBtn.disabled = true;
    try {
      await invoke("stop_sync", { id });
    } catch (e) {
      addLog(job, `停止できませんでした: ${e}`);
    }
  });
  closeBtn.addEventListener("click", () => {
    card.remove();
    jobs.delete(id);
  });
  jobs.set(id, job);
  return job;
}

function setJobState(job, state) {
  job.state = state;
  job.stateEl.textContent = STATE_LABEL[state] ?? state;
  job.card.dataset.state = state;
  const active = ACTIVE_STATES.includes(state);
  job.stopBtn.hidden = !active;
  job.closeBtn.hidden = active;
  if (!active) job.progress.textContent = "";
}

// イベントはジョブ作成より先に届くことがあるので、カードが無ければ作る
function jobFor(id) {
  return jobs.get(id) ?? createJobCard(id, "", false);
}

listen("sync-progress", ({ payload }) => {
  const job = jobFor(payload.id);
  if (payload.kind === "stats") {
    job.progress.textContent = payload.line;
  } else {
    addLog(job, payload.line);
  }
});
listen("sync-state", ({ payload }) => {
  const job = jobFor(payload.id);
  setJobState(job, payload.state);
  if (!ACTIVE_STATES.includes(payload.state)) {
    addLog(job, `--- ${STATE_LABEL[payload.state] ?? payload.state} ---`);
  }
});

$("btn-sync").addEventListener("click", async () => {
  const source = $("sync-source").value.trim();
  const dest = $("sync-dest").value.trim();
  const watch = $("sync-watch").checked;
  const msg = $("sync-msg");
  msg.textContent = "";
  if (!source || !dest) {
    msg.textContent = "同期元と同期先を入力してください。";
    return;
  }
  try {
    const id = await invoke("start_sync", { source, dest, watch });
    const job = jobFor(id);
    // 先にイベントでカードが作られていた場合に備えて、題名を設定する
    job.card.querySelector(".job-title").textContent = `#${id} ${source} → ${dest}${watch ? "(変更検知)" : ""}`;
  } catch (e) {
    msg.textContent = `エラー: ${e}`;
  }
});

// --- マウント(デスクトップのみ) ---
$("btn-mount").addEventListener("click", async () => {
  const remote = $("mount-remote-select").value;
  const mountPoint = $("mount-point").value;
  try {
    await invoke("start_mount", { remote, mountPoint });
    $("mount-status").textContent = `マウントしました: ${remote}: -> ${mountPoint}`;
  } catch (e) {
    $("mount-status").textContent = `エラー: ${e}`;
  }
});

$("btn-unmount").addEventListener("click", async () => {
  const mountPoint = $("mount-point").value;
  try {
    await invoke("stop_mount", { mountPoint });
    $("mount-status").textContent = `アンマウントしました: ${mountPoint}`;
  } catch (e) {
    $("mount-status").textContent = `エラー: ${e}`;
  }
});

// --- 設定の取り込み(モバイルのみ) ---
$("conf-file").addEventListener("change", (ev) => {
  const file = ev.target.files && ev.target.files[0];
  if (!file) return;
  const reader = new FileReader();
  reader.onload = () => {
    $("conf-text").value = String(reader.result ?? "");
  };
  reader.readAsText(file);
});

$("btn-import").addEventListener("click", async () => {
  const msg = $("conf-msg");
  const text = $("conf-text").value;
  if (!text.trim()) {
    msg.textContent = "rclone.conf の内容が空です。";
    return;
  }
  try {
    msg.textContent = await invoke("import_config", { text });
    $("conf-text").value = ""; // 認証情報を画面に残さない
    const remotes = await loadRemotes();
    msg.textContent += ` リモート ${remotes.length} 件を読み込みました。`;
    if (remotes.length > 0) showView("browse");
  } catch (e) {
    msg.textContent = `エラー: ${e}`;
  }
});

// --- 起動時の初期化 ---
(async function init() {
  let mobile = false;
  try {
    mobile = (await invoke("platform_info")).mobile === true;
  } catch (e) {
    console.error("platform_info の取得に失敗:", e);
  }
  document.body.classList.toggle("mobile", mobile);

  if (mobile) {
    // 設定ファイルが無いうちは rclone を初期化せず、取り込み画面を出す
    const st = await invoke("config_status");
    if (!st.hasConfig) {
      showView("settings");
      $("conf-msg").textContent = "最初に rclone.conf を取り込んでください。";
      return;
    }
  }
  await loadRemotes();
})();
