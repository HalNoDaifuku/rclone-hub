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
  td.colSpan = 4;
  td.textContent = text;
  tr.appendChild(td);
  return tr;
}

function joinPath(base, name) {
  const b = base.replace(/\/+$/, "");
  return b ? `${b}/${name}` : name;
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
      tr.append(name, cell(f.IsDir ? "フォルダ" : "ファイル"), cell(f.IsDir ? "-" : String(f.Size)), cell(f.ModTime ?? ""));
      if (f.IsDir) {
        tr.classList.add("is-dir");
        tr.addEventListener("click", () => {
          $("path-input").value = joinPath(path, f.Name);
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
