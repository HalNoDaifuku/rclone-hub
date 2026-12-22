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
document.querySelector('[data-view="history"]')?.addEventListener("click", () => loadHistory());
document.querySelector('[data-view="links"]')?.addEventListener("click", () => loadLinks());

// --- リモートの種類ごとのアイコン ---
// si-* は Simple Icons(各サービスのロゴ)、icon-* は Lucide(汎用アイコン)。
// クラス名は tools/build_icons.py が拾ってフォントに入れるので、文字列のまま書くこと。
const REMOTE_ICONS = {
  local: { cls: "icon-hard-drive", color: "#6b7280" },
  drive: { cls: "si-googledrive" },
  "google cloud storage": { cls: "si-googlecloud" },
  gphotos: { cls: "si-googlephotos" },
  onedrive: { cls: "icon-cloud", color: "#0078d4" },
  sharepoint: { cls: "icon-cloud", color: "#038387" },
  dropbox: { cls: "si-dropbox" },
  box: { cls: "si-box" },
  s3: { cls: "icon-database", color: "#e8912d" },
  b2: { cls: "si-backblaze" },
  azureblob: { cls: "icon-cloud", color: "#0089d6" },
  sftp: { cls: "icon-terminal", color: "#374151" },
  ftp: { cls: "icon-server", color: "#4b5563" },
  webdav: { cls: "icon-globe", color: "#2563eb" },
  http: { cls: "icon-globe", color: "#2563eb" },
  smb: { cls: "icon-network", color: "#475569" },
  crypt: { cls: "icon-lock-keyhole", color: "#7c3aed" },
  alias: { cls: "icon-link", color: "#64748b" },
  union: { cls: "icon-layers", color: "#64748b" },
  mega: { cls: "si-mega" },
  pcloud: { cls: "icon-cloud", color: "#17bed0" },
  filen: { cls: "si-filen" },
  protondrive: { cls: "si-protondrive" },
  hetzner: { cls: "si-hetzner" },
  internetarchive: { cls: "si-internetarchive" },
  mediafire: { cls: "si-mediafire" },
  koofr: { cls: "icon-cloud", color: "#1f8fff" },
  jottacloud: { cls: "icon-cloud", color: "#00b4ff" },
};

function iconEl(cls, color) {
  const i = document.createElement("i");
  i.className = cls;
  if (color) i.style.color = color;
  return i;
}

function remoteIcon(type, small = false) {
  const { cls, color } = REMOTE_ICONS[type] ?? { cls: "icon-cloud", color: "#8892b0" };
  const el = document.createElement("span");
  el.className = "remote-icon" + (small ? " small" : "");
  el.appendChild(iconEl(cls, color));
  return el;
}

// --- ファイルの種類ごとのアイコン(拡張子で分ける) ---
const FILE_KINDS = [
  { cls: "icon-file-image", color: "#d6336c", ext: "png jpg jpeg gif webp bmp svg psd tif tiff heic avif ico exr" },
  { cls: "icon-file-video", color: "#7048e8", ext: "mp4 mov mkv avi webm wmv m4v mxf mpg mpeg" },
  { cls: "icon-file-audio", color: "#e8590c", ext: "mp3 wav flac aac ogg m4a aif aiff" },
  { cls: "icon-file-text", color: "#1c7ed6", ext: "txt md pdf doc docx rtf odt log" },
  { cls: "icon-file-spreadsheet", color: "#2f9e44", ext: "xls xlsx csv tsv ods" },
  { cls: "icon-file-archive", color: "#a0742c", ext: "zip 7z rar tar gz tgz bz2 xz" },
  { cls: "icon-file-code", color: "#0b7285", ext: "js ts jsx tsx json html css py rs go java c cpp h sh bat toml yaml yml xml jsx" },
];
const EXT_TO_KIND = new Map(FILE_KINDS.flatMap((k) => k.ext.split(" ").map((e) => [e, k])));

function fileIcon(f) {
  if (f.IsDir) return iconEl("icon-folder", "#f0a500");
  const ext = f.Name.includes(".") ? f.Name.split(".").pop().toLowerCase() : "";
  const kind = EXT_TO_KIND.get(ext);
  return iconEl(kind ? kind.cls : "icon-file", kind ? kind.color : "#868e96");
}

let remoteList = []; // [{ name, type }]

// --- リモート一覧の読み込み(ブラウズのカード/マウントの<select>/フォルダ選択に反映) ---
async function loadRemotes() {
  try {
    remoteList = await invoke("list_remotes_info");
    for (const sel of [$("remote-select"), $("mount-remote-select")]) {
      sel.innerHTML = "";
      for (const r of remoteList) {
        const opt = document.createElement("option");
        opt.value = r.name;
        opt.textContent = r.name;
        sel.appendChild(opt);
      }
    }
    renderRemoteGrid();
    return remoteList.map((r) => r.name);
  } catch (e) {
    console.error("リモート一覧の取得に失敗:", e);
    $("remote-grid").textContent = `リモート一覧の取得に失敗しました: ${e}`;
    return [];
  }
}

function renderRemoteGrid() {
  const grid = $("remote-grid");
  grid.replaceChildren();
  if (remoteList.length === 0) {
    grid.textContent = "リモートがありません。rclone の設定を確認してください。";
    return;
  }
  for (const r of remoteList) {
    const card = document.createElement("button");
    card.className = "remote-card";
    card.dataset.remote = r.name;
    const name = document.createElement("span");
    name.textContent = r.name;
    const type = document.createElement("small");
    type.textContent = r.type || "";
    const usage = document.createElement("div");
    usage.className = "usage";
    usage.hidden = true;
    const stat = document.createElement("span");
    stat.className = "rstat";
    stat.hidden = true;
    card.append(remoteIcon(r.type), name, type, usage, stat);
    card.addEventListener("click", () => openRemote(r.name));
    grid.appendChild(card);
    aboutQueue.push({ name: r.name, usage });
    if (!isMobile()) checkQueue.push({ name: r.name, stat, card });
  }
  runAboutQueue();
  runCheckQueue();
}

// 接続の確認(デスクトップ): 各リモートに実際につながるかを、同時2件まで調べてカードに印を付ける。
// つながらないものは、理由をカードに出す。
const checkQueue = [];
let checkRunning = 0;
function runCheckQueue() {
  while (checkRunning < 2 && checkQueue.length > 0) {
    const { name, stat, card } = checkQueue.shift();
    checkRunning++;
    stat.hidden = false;
    stat.dataset.state = "checking";
    stat.textContent = "確認中...";
    invoke("check_remote", { remote: name })
      .then(() => {
        stat.dataset.state = "ok";
        stat.textContent = "接続OK";
        card.classList.remove("unreachable");
      })
      .catch((e) => {
        stat.dataset.state = "error";
        stat.textContent = "接続できません";
        stat.title = `${e}`;
        card.classList.add("unreachable");
        card.title = `${name}: ${e}`;
      })
      .finally(() => {
        checkRunning--;
        runCheckQueue();
      });
  }
}
$("btn-recheck").addEventListener("click", () => {
  if (checkQueue.length > 0 || checkRunning > 0) return;
  for (const card of document.querySelectorAll(".remote-card")) {
    checkQueue.push({ name: card.dataset.remote, stat: card.querySelector(".rstat"), card });
  }
  runCheckQueue();
});

// 容量表示は、カードを先に出してから、少しずつ(同時2件まで)取得して後から足す。
// 非対応のリモートや、つながらないリモートは何も出さない。
const aboutQueue = [];
let aboutRunning = 0;
function runAboutQueue() {
  while (aboutRunning < 2 && aboutQueue.length > 0) {
    const { name, usage } = aboutQueue.shift();
    aboutRunning++;
    invoke("remote_about", { remote: name })
      .then((a) => showUsage(usage, a))
      .catch(() => {})
      .finally(() => {
        aboutRunning--;
        runAboutQueue();
      });
  }
}

function showUsage(el, a) {
  if (!el.isConnected || (a.used == null && a.total == null)) return;
  const text = document.createElement("small");
  if (a.total != null && a.used != null && a.total > 0) {
    const bar = document.createElement("div");
    bar.className = "bar";
    const fill = document.createElement("div");
    fill.className = "fill";
    const pct = Math.min(100, (a.used / a.total) * 100);
    fill.style.width = `${pct}%`;
    if (pct >= 90) fill.classList.add("warn");
    bar.appendChild(fill);
    el.appendChild(bar);
    text.textContent = `${formatSize(a.used)} / ${formatSize(a.total)}`;
  } else if (a.used != null) {
    text.textContent = `使用 ${formatSize(a.used)}`;
  } else {
    text.textContent = `容量 ${formatSize(a.total)}`;
  }
  el.appendChild(text);
  el.hidden = false;
}

function openRemote(name) {
  $("remote-select").value = name;
  $("path-input").value = "";
  $("file-filter").value = "";
  $("remote-grid").hidden = true;
  $("btn-recheck").hidden = true;
  $("browser-panel").hidden = false;
  browseMsg("");
  listCurrent();
}

function closeRemote() {
  $("browser-panel").hidden = true;
  $("remote-grid").hidden = false;
  $("btn-recheck").hidden = false;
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

// 現在のフルパス(remote:/a/b/c)をクリックできる形で表示する
function renderBreadcrumb(remote, path) {
  const bc = $("breadcrumb");
  bc.replaceChildren();
  const crumbs = [{ label: `${remote}:`, path: "" }];
  const abs = path.startsWith("/");
  let acc = abs ? "/" : "";
  if (abs) crumbs.push({ label: "/", path: "/" });
  for (const part of path.split("/").filter(Boolean)) {
    acc = acc === "" ? part : joinPath(acc, part);
    crumbs.push({ label: part, path: acc });
  }
  crumbs.forEach((c, i) => {
    const prev = crumbs[i - 1];
    // "remote:" と ルートの "/" の直後には区切りを入れない(例: remote:/a/b, remote:a/b)
    if (prev && prev.path !== "" && prev.path !== "/") {
      const sep = document.createElement("span");
      sep.className = "sep";
      sep.textContent = "/";
      bc.appendChild(sep);
    }
    if (i === crumbs.length - 1) {
      const cur = document.createElement("span");
      cur.className = "current";
      cur.textContent = c.label;
      bc.appendChild(cur);
    } else {
      const b = document.createElement("button");
      b.textContent = c.label;
      b.addEventListener("click", () => {
        $("path-input").value = c.path;
        listCurrent();
      });
      bc.appendChild(b);
    }
  });
  bc.title = `${remote}:${path}`;
}

// --- 一覧の表示(並び替え・絞り込み・選択) ---
let listing = { remote: "", path: "", files: [] };
let sortKey = "name";
let sortDir = 1; // 1=昇順, -1=降順
const selected = new Set(); // 選択中の項目のフルパス

function formatSize(n) {
  if (n < 0) return "-";
  if (n < 1024) return `${n} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let v = n / 1024;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v >= 100 ? v.toFixed(0) : v.toFixed(1)} ${units[i]}`;
}

function formatDate(s) {
  const d = new Date(s);
  if (!s || Number.isNaN(d.getTime())) return s ?? "";
  const p = (x) => String(x).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

function sortedFiles() {
  const q = $("file-filter").value.trim().toLowerCase();
  const files = listing.files.filter((f) => !q || f.Name.toLowerCase().includes(q));
  const kindOf = (f) => (f.IsDir ? "" : (f.Name.split(".").pop() ?? "").toLowerCase());
  const cmp = {
    name: (a, b) => a.Name.localeCompare(b.Name, "ja", { numeric: true, sensitivity: "base" }),
    kind: (a, b) => kindOf(a).localeCompare(kindOf(b)) || a.Name.localeCompare(b.Name, "ja", { numeric: true }),
    size: (a, b) => a.Size - b.Size,
    mtime: (a, b) => String(a.ModTime ?? "").localeCompare(String(b.ModTime ?? "")),
  }[sortKey];
  // フォルダは常に先頭にまとめる
  return files.sort((a, b) => (a.IsDir === b.IsDir ? sortDir * cmp(a, b) : a.IsDir ? -1 : 1));
}

function updateBulkBar() {
  const n = selected.size;
  $("bulk-bar").hidden = n === 0;
  $("bulk-count").textContent = `${n} 件選択中`;
  const all = $("select-all");
  const visible = sortedFiles();
  all.checked = visible.length > 0 && visible.every((f) => selected.has(joinPath(listing.path, f.Name)));
}

function updateSortIndicators() {
  for (const th of document.querySelectorAll("th.sortable")) {
    const ind = th.querySelector(".sort-ind");
    ind.replaceChildren();
    if (th.dataset.sort === sortKey) ind.appendChild(iconEl(sortDir === 1 ? "icon-arrow-up" : "icon-arrow-down"));
  }
}

function renderList() {
  const { remote, path } = listing;
  const tbody = $("file-list");
  tbody.replaceChildren();
  updateSortIndicators();
  const files = sortedFiles();
  const gal = galleryOn();
  $("gallery").hidden = !gal;
  $("table-wrap").hidden = gal;
  $("btn-gallery").classList.toggle("active", gal);
  if (gal) {
    renderGallery(remote, path, files);
    return;
  }
  if (listing.files.length === 0) tbody.appendChild(messageRow("(空です)"));
  else if (files.length === 0) tbody.appendChild(messageRow("(該当するファイルがありません)"));
  for (const f of files) {
    const tr = document.createElement("tr");
    const full = joinPath(path, f.Name);

    const check = document.createElement("td");
    check.className = "check-col";
    const box = document.createElement("input");
    box.type = "checkbox";
    box.checked = selected.has(full);
    box.addEventListener("change", () => {
      if (box.checked) selected.add(full);
      else selected.delete(full);
      tr.classList.toggle("selected", box.checked);
      updateBulkBar();
    });
    box.addEventListener("click", (ev) => ev.stopPropagation()); // 行クリック(フォルダを開く)と区別する
    check.appendChild(box);

    // ファイル名は外部由来の文字列なので、HTMLとして解釈させず textContent で入れる
    const name = document.createElement("td");
    name.className = "name-cell";
    const label = document.createElement("span");
    label.textContent = f.Name;
    name.append(fileIcon(f), label);
    if (thumbsOn() && !f.IsDir && previewKind(f.Name) === "image" && f.Size >= 0 && f.Size <= THUMB_MAX_BYTES) {
      const img = document.createElement("img");
      img.className = "thumb";
      img.alt = "";
      img.loading = "lazy";
      img._thumbSrc = { remote, full, name: f.Name };
      name.prepend(img);
      thumbObserver.observe(img);
    }

    const kind = cell(f.IsDir ? "フォルダ" : "ファイル");
    kind.classList.add("col-kind");
    const size = cell(f.IsDir ? "-" : formatSize(f.Size));
    size.classList.add("num");
    size.title = f.IsDir ? "" : `${f.Size} バイト`;
    tr.append(check, name, kind, size, cell(formatDate(f.ModTime)));
    tr.classList.toggle("selected", selected.has(full));
    tr._entry = { remote, full, f };
    tr.title = `${remote}:${full}`; // ホバーでフルパスが見える
    if (!f.IsDir && previewKind(f.Name)) {
      tr.classList.add("previewable");
      tr.addEventListener("click", (ev) => {
        if (ev.target.closest("input")) return;
        previewFile(remote, full, f);
      });
    }
    if (f.IsDir) {
      tr.classList.add("is-dir");
      tr.addEventListener("click", () => {
        $("path-input").value = full;
        listCurrent();
      });
    }
    tbody.appendChild(tr);
  }
  updateBulkBar();
}

for (const th of document.querySelectorAll("th.sortable")) {
  th.addEventListener("click", () => {
    if (sortKey === th.dataset.sort) sortDir = -sortDir;
    else {
      sortKey = th.dataset.sort;
      sortDir = 1;
    }
    renderList();
  });
}
$("file-filter").addEventListener("input", renderList);
$("select-all").addEventListener("change", (ev) => {
  for (const f of sortedFiles()) {
    const full = joinPath(listing.path, f.Name);
    if (ev.target.checked) selected.add(full);
    else selected.delete(full);
  }
  renderList();
});

// 選択した項目をまとめて操作する
function selectedEntries() {
  return listing.files
    .map((f) => ({ f, full: joinPath(listing.path, f.Name) }))
    .filter((e) => selected.has(e.full));
}
$("bulk-clear").addEventListener("click", () => {
  selected.clear();
  renderList();
});
$("bulk-delete").addEventListener("click", async () => {
  const items = selectedEntries();
  if (items.length === 0) return;
  const ok = await askDialog({
    title: `${items.length} 件を削除しますか?`,
    message: "フォルダは中身ごと削除されます。元に戻せません。",
    okLabel: "削除",
  });
  if (!ok) return;
  const remote = listing.remote;
  await runOp("削除", async () => {
    let failed = 0;
    for (const { f, full } of items) {
      try {
        await invoke("delete_entry", { remote, path: full, isDir: f.IsDir });
      } catch (e) {
        failed++;
        console.error(e);
      }
    }
    if (failed) throw new Error(`${failed} 件を削除できませんでした`);
    return `${items.length} 件`;
  });
});
$("bulk-download").addEventListener("click", async () => {
  const items = selectedEntries();
  for (const { f, full } of items) await downloadEntry(listing.remote, full, f.Name, f.IsDir);
  selected.clear();
  renderList();
});

let listSeq = 0; // 古い一覧取得の結果が新しい結果を上書きしないようにする
// --- 一覧のキャッシュ ---
// 一度開いたフォルダは、次に開くとき前回の一覧をすぐ表示し、裏で最新を取り直して差し替える。
const LIST_CACHE_MAX = 100;
const listCache = new Map(); // "remote:path" -> { files, at }

function listCacheOn() {
  try {
    return localStorage.getItem("listcache") !== "0";
  } catch {
    return true;
  }
}
function listCachePut(key, files) {
  listCache.delete(key);
  listCache.set(key, { files, at: Date.now() });
  if (listCache.size > LIST_CACHE_MAX) listCache.delete(listCache.keys().next().value);
}
function sameFiles(a, b) {
  return a.length === b.length && a.every((f, i) => f.Name === b[i].Name && f.Size === b[i].Size && f.ModTime === b[i].ModTime && f.IsDir === b[i].IsDir);
}

/** forceFresh: ファイル操作の直後など、キャッシュを使わず必ず最新を取る */
async function listCurrent(forceFresh = false) {
  const seq = ++listSeq;
  const remote = $("remote-select").value;
  const path = $("path-input").value;
  const tbody = $("file-list");
  const key = `${remote}:${path}`;
  renderBreadcrumb(remote, path);
  selected.clear();
  updateBulkBar();
  if (!remote) {
    tbody.replaceChildren(messageRow("リモートがありません。rclone の設定を確認してください。"));
    return;
  }
  if (forceFresh === true) listCache.delete(key);
  const cached = listCacheOn() && forceFresh !== true ? listCache.get(key) : null;
  if (cached) {
    listing = { remote, path, files: cached.files };
    renderList();
    browseMsg(`保存済みの一覧を表示中(${Math.max(1, Math.round((Date.now() - cached.at) / 1000))}秒前)。最新を確認しています...`);
  } else {
    tbody.replaceChildren(messageRow("読み込み中..."));
  }
  try {
    const files = await invoke("list_path", { remote, path });
    if (seq !== listSeq) return;
    listCachePut(key, files);
    if (!cached || !sameFiles(cached.files, files)) {
      listing = { remote, path, files };
      renderList();
    }
    if (cached) browseMsg("");
  } catch (e) {
    if (seq !== listSeq) return;
    if (cached) {
      browseMsg(`最新を取得できませんでした(保存済みの一覧を表示中): ${e}`);
    } else {
      tbody.replaceChildren(messageRow(`エラー: ${e}`));
    }
  }
}

$("btn-list").addEventListener("click", () => listCurrent(true));
$("btn-back").addEventListener("click", closeRemote);
$("btn-up").addEventListener("click", () => {
  $("path-input").value = parentPath($("path-input").value);
  listCurrent();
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
    listCache.clear(); // 変更したので保存済みの一覧は古くなる
    await listCurrent(true);
  } catch (e) {
    browseMsg(`${label}に失敗しました: ${e}`);
  }
}

// --- 右クリック(デスクトップ)/ 長押し(スマホ)メニュー ---
const ctx = $("ctx-menu");

async function copyPath(text) {
  try {
    await navigator.clipboard.writeText(text);
    browseMsg(`パスをコピーしました: ${text}`);
  } catch {
    browseMsg(`パス: ${text}`); // クリップボードが使えない環境では表示だけする
  }
}

function hideMenu() {
  ctx.hidden = true;
  ctx.replaceChildren();
}

// --- コピー / 切り取り / 貼り付け ---
let clip = null; // { remote, move, items: [{ full, name, isDir }] }

function targetsFor(entry) {
  // 複数選択中のファイルを右クリックしたときは、選択全体が対象
  if (selected.size > 1 && selected.has(entry.full)) {
    return selectedEntries().map(({ f, full }) => ({ full, name: f.Name, isDir: f.IsDir }));
  }
  return [{ full: entry.full, name: entry.f.Name, isDir: entry.f.IsDir }];
}

function setClip(remote, items, move) {
  clip = { remote, move, items };
  updatePasteButton();
  browseMsg(`${items.length} 件を${move ? "切り取り" : "コピー"}しました。貼り付け先のフォルダを開いて「貼り付け」を押してください`);
}

function updatePasteButton() {
  const b = $("btn-paste");
  b.hidden = !clip;
  if (clip) b.title = `${clip.items.length} 件を${clip.move ? "移動" : "コピー"}して貼り付け`;
}

async function pasteInto(dstDir) {
  if (!clip) return;
  const { remote: srcRemote, move, items } = clip;
  const dstRemote = listing.remote;
  if (!isMobile()) {
    let failed = 0;
    for (const it of items) {
      try {
        const [id, title] = await invoke("start_paste", {
          srcRemote, srcPath: it.full, isDir: it.isDir, dstRemote, dstDir, doMove: move,
        });
        const job = jobFor(id, "transfer");
        job.card.querySelector(".job-title").textContent = `#${id} ${title}`;
      } catch (e) {
        failed++;
        browseMsg(`${it.name}: ${e}`);
      }
    }
    if (move && failed === 0) clip = null;
    updatePasteButton();
    return;
  }
  await runOp(move ? "移動" : "コピー", async () => {
    for (const it of items) {
      await invoke("paste_entry", {
        srcRemote, srcPath: it.full, isDir: it.isDir, dstRemote, dstDir, doMove: move,
      });
    }
    if (move) {
      clip = null;
      updatePasteButton();
    }
    return `${items.length} 件`;
  });
}
$("btn-paste").addEventListener("click", () => pasteInto($("path-input").value));

// 共有リンクの設定ダイアログ(有効期限・無効化)
let linkTarget = null;
function shareLink(remote, full) {
  linkTarget = { remote, full };
  $("link-target").textContent = `${remote}:${full}`;
  $("link-expire").value = "";
  $("link-expire-custom").value = "";
  $("link-expire-custom").hidden = true;
  $("link-unlink").checked = false;
  $("link-result").hidden = true;
  $("link-msg").textContent = "";
  updateLinkForm();
  $("link-dlg").showModal();
}
function updateLinkForm() {
  const unlink = $("link-unlink").checked;
  $("link-expire").disabled = unlink;
  $("link-expire-custom").disabled = unlink;
  $("link-expire-custom").hidden = $("link-expire").value !== "custom";
  $("link-go").lastChild.textContent = unlink ? " 無効にする" : " 作成";
}
$("link-expire").addEventListener("change", updateLinkForm);
$("link-unlink").addEventListener("change", updateLinkForm);
$("link-close").addEventListener("click", () => $("link-dlg").close());
$("link-copy").addEventListener("click", async () => {
  await copyPath($("link-url").value);
  $("link-msg").textContent = "コピーしました";
});
$("link-go").addEventListener("click", async () => {
  if (!linkTarget) return;
  const unlink = $("link-unlink").checked;
  const sel = $("link-expire").value;
  const expire = unlink ? "" : sel === "custom" ? $("link-expire-custom").value.trim() : sel;
  const msg = $("link-msg");
  msg.textContent = unlink ? "無効にしています..." : "作成中...";
  $("link-go").disabled = true;
  try {
    const url = await invoke("public_link", {
      remote: linkTarget.remote,
      path: linkTarget.full,
      options: { expire, unlink },
    });
    if (unlink) {
      $("link-result").hidden = true;
      msg.textContent = "リンクを無効にしました";
    } else {
      $("link-url").value = url;
      $("link-result").hidden = false;
      await copyPath(url);
      msg.textContent = `作成してコピーしました${expire ? `(有効期限 ${expire})` : ""}。「共有リンク」画面で一覧できます`;
    }
  } catch (e) {
    $("link-result").hidden = true;
    msg.textContent = `できませんでした(このサービスは非対応かもしれません): ${e}`;
  } finally {
    $("link-go").disabled = false;
  }
});

function formatSizeJa(n) {
  const u = ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  let v = n;
  while (v >= 1024 && i < u.length - 1) {
    v /= 1024;
    i++;
  }
  return `${i === 0 ? v : v.toFixed(v >= 100 ? 0 : 1)} ${u[i]}`;
}

async function showFolderSize(remote, full, name) {
  browseMsg(`「${name}」のサイズを計算中...`);
  try {
    const s = await invoke("folder_size", { remote, path: full });
    browseMsg(`「${name}」: ${formatSizeJa(s.bytes)}(${s.count} ファイル)`);
  } catch (e) {
    browseMsg(`サイズを計算できませんでした: ${e}`);
  }
}

function showMenu(x, y, entry) {
  const items = [];
  if (!entry) {
    // 空き領域の右クリック: 貼り付けだけ
    if (clip) items.push(["icon-clipboard-paste", "ここに貼り付け", () => pasteInto($("path-input").value)]);
    if (items.length === 0) return;
  } else {
  const { remote, full, f } = entry;
  if (f.IsDir) {
    items.push(["icon-folder-open", "開く", () => { $("path-input").value = full; listCurrent(); }]);
  }
  // フォルダのダウンロードはデスクトップのみ(スマホは1ファイルずつ)
  if (!f.IsDir || !isMobile()) {
    items.push(["icon-download", "ダウンロード", () => downloadEntry(remote, full, f.Name, f.IsDir)]);
  }
  if (!f.IsDir && previewKind(f.Name)) items.push(["icon-eye", "プレビュー", () => previewFile(remote, full, f)]);
  items.push(["icon-copy", "コピー", () => setClip(remote, targetsFor(entry), false)]);
  items.push(["icon-scissors", "切り取り", () => setClip(remote, targetsFor(entry), true)]);
  if (clip && f.IsDir) items.push(["icon-clipboard-paste", "このフォルダに貼り付け", () => pasteInto(full)]);
  items.push(["icon-clipboard-copy", "パスをコピー", () => copyPath(`${remote}:${full}`)]);
  items.push(["icon-link", "共有リンクを作る…", () => shareLink(remote, full)]);
  if (f.IsDir) items.push(["icon-ruler", "サイズを計算", () => showFolderSize(remote, full, f.Name)]);
  items.push(["icon-pencil", "名前変更", () => renameEntry(remote, full, f)]);
  items.push(["icon-trash-2", "削除", () => deleteEntry(remote, full, f), true]);
  }
  ctx.replaceChildren();
  for (const [icon, label, fn, danger] of items) {
    const b = document.createElement("button");
    const text = document.createElement("span");
    text.textContent = label;
    b.append(iconEl(icon), text);
    if (danger) b.className = "danger";
    b.addEventListener("click", () => {
      hideMenu();
      fn();
    });
    ctx.appendChild(b);
  }
  ctx.hidden = false;
  // 画面の外にはみ出さないよう位置を調整する
  const r = ctx.getBoundingClientRect();
  ctx.style.left = `${Math.max(4, Math.min(x, window.innerWidth - r.width - 4))}px`;
  ctx.style.top = `${Math.max(4, Math.min(y, window.innerHeight - r.height - 4))}px`;
}

const fileList = $("file-area");
fileList.addEventListener("contextmenu", (ev) => {
  const tr = ev.target.closest("tr, .gcard");
  ev.preventDefault();
  showMenu(ev.clientX, ev.clientY, tr && tr._entry ? tr._entry : null);
});

// 長押し(0.5秒)でメニュー。指を動かしたら(スクロールなら)キャンセルする。
let pressTimer = null;
let pressStart = null;
let suppressClick = false;
fileList.addEventListener("touchstart", (ev) => {
  const tr = ev.target.closest("tr, .gcard");
  if (!tr || !tr._entry || ev.touches.length !== 1) return;
  const t = ev.touches[0];
  pressStart = { x: t.clientX, y: t.clientY };
  clearTimeout(pressTimer);
  pressTimer = setTimeout(() => {
    suppressClick = true;
    showMenu(pressStart.x, pressStart.y, tr._entry);
    if (navigator.vibrate) navigator.vibrate(15);
  }, 500);
}, { passive: true });
fileList.addEventListener("touchmove", (ev) => {
  if (!pressStart) return;
  const t = ev.touches[0];
  if (Math.hypot(t.clientX - pressStart.x, t.clientY - pressStart.y) > 10) clearTimeout(pressTimer);
}, { passive: true });
for (const type of ["touchend", "touchcancel"]) {
  fileList.addEventListener(type, () => {
    clearTimeout(pressTimer);
    pressStart = null;
    setTimeout(() => (suppressClick = false), 400);
  });
}
// 長押しのあとに起きるクリック(フォルダを開く)を無効にする
fileList.addEventListener("click", (ev) => {
  if (suppressClick) {
    ev.stopPropagation();
    ev.preventDefault();
  }
}, true);

// メニュー外のクリック・スクロール・Escで閉じる
document.addEventListener("pointerdown", (ev) => {
  if (!ctx.hidden && !ctx.contains(ev.target)) hideMenu();
});
document.addEventListener("keydown", (ev) => {
  if (ev.key === "Escape") hideMenu();
  // ファイル一覧のショートカット(入力欄・ダイアログ操作中は無効)
  const t = ev.target;
  if (t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.tagName === "SELECT")) return;
  if (!document.querySelector("#view-browse.active, #view-browse:not([hidden])") || !listing.remote) return;
  if (document.querySelector("dialog[open], .modal:not([hidden])")) return;
  const mod = ev.ctrlKey || ev.metaKey;
  const sel = selectedEntries();
  const asItems = () => sel.map(({ f, full }) => ({ full, name: f.Name, isDir: f.IsDir }));
  if (mod && ev.key.toLowerCase() === "a") {
    ev.preventDefault();
    for (const f of listing.files) selected.add(joinPath(listing.path, f.Name));
    renderList();
  } else if (mod && ev.key.toLowerCase() === "c" && sel.length) {
    ev.preventDefault();
    setClip(listing.remote, asItems(), false);
  } else if (mod && ev.key.toLowerCase() === "x" && sel.length) {
    ev.preventDefault();
    setClip(listing.remote, asItems(), true);
  } else if (mod && ev.key.toLowerCase() === "v" && clip) {
    ev.preventDefault();
    pasteInto($("path-input").value);
  } else if (ev.key === "F2" && sel.length === 1) {
    ev.preventDefault();
    renameEntry(listing.remote, sel[0].full, sel[0].f);
  } else if (ev.key === "Delete" && sel.length) {
    ev.preventDefault();
    $("bulk-delete").click();
  }
});
window.addEventListener("scroll", hideMenu, true);
window.addEventListener("resize", hideMenu);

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

async function downloadEntry(remote, full, name, isDir = false) {
  if (!isMobile()) {
    // デスクトップ: ダウンロードフォルダへ、rcloneが直接保存する(進捗つき)
    try {
      browseMsg("");
      await startTransferJob("download", remote, full, "", isDir);
    } catch (e) {
      browseMsg(`ダウンロードを開始できません: ${e}`);
    }
    return;
  }
  browseMsg("ダウンロード中...");
  try {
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

// --- アップロード ---
// デスクトップ: OSのファイル選択ダイアログで選び、rcloneが直接送る(大きなファイルもOK、進捗つき)。
// スマホ: ファイルを数MBずつに分けて送る(全体をメモリに載せない)。
async function startTransferJob(direction, remote, path, local, isDir) {
  const [id, title] = await invoke("start_transfer", { direction, remote, path, local, isDir });
  const job = jobFor(id, "transfer");
  job.card.querySelector(".job-title").textContent = `#${id} ${title}`;
}

async function uploadLocalPaths(paths) {
  const remote = $("remote-select").value;
  const dir = $("path-input").value;
  if (!remote || paths.length === 0) return;
  browseMsg("");
  for (const local of paths) {
    try {
      await startTransferJob("upload", remote, dir, local, false);
    } catch (e) {
      browseMsg(`アップロードを開始できません: ${e}`);
    }
  }
}

const CHUNK_BYTES = 3 * 1024 * 1024;

function blobToBase64(blob) {
  return new Promise((resolve, reject) => {
    const r = new FileReader();
    r.onload = () => resolve(String(r.result).split(",")[1] ?? "");
    r.onerror = () => reject(r.error);
    r.readAsDataURL(blob);
  });
}

async function uploadFileInChunks(remote, dir, file, onProgress) {
  const id = await invoke("upload_begin");
  try {
    for (let off = 0; off < file.size; off += CHUNK_BYTES) {
      await invoke("upload_chunk", { id, data: await blobToBase64(file.slice(off, off + CHUNK_BYTES)) });
      onProgress(Math.min(off + CHUNK_BYTES, file.size) / file.size);
    }
    await invoke("upload_finish", { id, remote, dir, name: file.name });
  } catch (e) {
    await invoke("upload_abort", { id }).catch(() => {});
    throw e;
  }
}

$("btn-upload").addEventListener("click", async () => {
  if (isMobile()) return $("upload-input").click();
  const picked = await window.__TAURI__.dialog.open({ multiple: true, directory: false, title: window.t("アップロードするファイルを選択") });
  if (picked) await uploadLocalPaths(Array.isArray(picked) ? picked : [picked]);
});

$("btn-upload-dir").addEventListener("click", async () => {
  const picked = await window.__TAURI__.dialog.open({ multiple: false, directory: true, title: window.t("アップロードするフォルダを選択") });
  if (!picked) return;
  const remote = $("remote-select").value;
  try {
    await startTransferJob("upload", remote, $("path-input").value, picked, true);
  } catch (e) {
    browseMsg(`アップロードを開始できません: ${e}`);
  }
});

// スマホ: ファイル選択(<input type=file>)
$("upload-input").addEventListener("change", async (ev) => {
  const remote = $("remote-select").value;
  const dir = $("path-input").value;
  const files = Array.from(ev.target.files ?? []);
  ev.target.value = "";
  if (!remote || files.length === 0) return;
  await runOp("アップロード", async () => {
    for (const [i, file] of files.entries()) {
      const head = `アップロード中 (${i + 1}/${files.length}) ${file.name}`;
      browseMsg(head);
      await uploadFileInChunks(remote, dir, file, (p) => browseMsg(`${head} ${Math.round(p * 100)}%`));
    }
    return `${files.length} 件`;
  });
});

// --- 同期画面のフォルダ選択 ---
// 「このパソコン」はOSのフォルダ選択ダイアログ、リモートはアプリ内でフォルダをたどって選ぶ。
function pickFolder() {
  const dlg = $("pick-dlg");
  const list = $("pick-list");
  let state = { mode: "root", remote: "", path: "" };
  let finish;
  const result = new Promise((resolve) => (finish = resolve));

  function item(iconEl, text, onClick) {
    const li = document.createElement("li");
    const label = document.createElement("span");
    label.textContent = text;
    li.append(iconEl, label);
    li.addEventListener("click", onClick);
    list.appendChild(li);
  }
  const folderIcon = () => {
    const s = document.createElement("span");
    s.className = "remote-icon small";
    s.appendChild(iconEl("icon-folder", "#f0a500"));
    return s;
  };

  async function render() {
    list.replaceChildren();
    $("pick-up").hidden = state.mode === "root";
    $("pick-ok").hidden = state.mode === "root";
    if (state.mode === "root") {
      $("pick-path").textContent = "場所を選んでください";
      if (!isMobile()) item(remoteIcon("local", true), "このパソコン(フォルダ選択ダイアログ)", async () => {
        dlg.close();
        try {
          const dir = await window.__TAURI__.dialog.open({ directory: true, multiple: false, title: window.t("フォルダを選択") });
          finish(typeof dir === "string" ? dir : null);
        } catch (e) {
          console.error(e);
          finish(null);
        }
      });
      for (const r of remoteList) {
        item(remoteIcon(r.type, true), `${r.name}:`, () => {
          state = { mode: "remote", remote: r.name, path: "" };
          render();
        });
      }
      return;
    }
    $("pick-path").textContent = `${state.remote}:${state.path}`;
    const loading = document.createElement("li");
    loading.textContent = "読み込み中...";
    list.appendChild(loading);
    try {
      const files = await invoke("list_path", { remote: state.remote, path: state.path });
      list.replaceChildren();
      const dirs = files.filter((f) => f.IsDir);
      if (dirs.length === 0) {
        const empty = document.createElement("li");
        empty.textContent = "(フォルダがありません)";
        list.appendChild(empty);
      }
      for (const d of dirs) {
        item(folderIcon(), d.Name, () => {
          state.path = joinPath(state.path, d.Name);
          render();
        });
      }
    } catch (e) {
      list.replaceChildren();
      const err = document.createElement("li");
      err.textContent = `エラー: ${e}`;
      list.appendChild(err);
    }
  }

  $("pick-up").onclick = () => {
    if (state.path === "") state = { mode: "root", remote: "", path: "" };
    else state.path = parentPathKeepAbs(state.path);
    render();
  };
  $("pick-ok").onclick = () => {
    dlg.close();
    finish(`${state.remote}:${state.path}`);
  };
  $("pick-cancel").onclick = () => {
    dlg.close();
    finish(null);
  };
  dlg.addEventListener("cancel", () => finish(null), { once: true });
  render();
  dlg.showModal();
  return result;
}

for (const btn of document.querySelectorAll(".pick-btn")) {
  btn.addEventListener("click", async () => {
    const picked = await pickFolder();
    if (picked) $(btn.dataset.target).value = picked;
  });
}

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

function createJobCard(id, title, watch, container = $("job-list")) {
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
  container.prepend(card);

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
    updateClearButtons();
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
function jobFor(id, kind = "sync") {
  if (jobs.has(id)) return jobs.get(id);
  const container = kind === "transfer" ? $("transfer-list") : $("job-list");
  return createJobCard(id, "", false, container);
}

// 終わったカードをまとめて消すボタン(消せるカードがあるときだけ表示)
function updateClearButtons() {
  for (const [btnId, listId] of [["btn-clear-transfers", "transfer-list"], ["btn-clear-jobs", "job-list"]]) {
    $(btnId).hidden = !$(listId).querySelector(".job-close:not([hidden])");
  }
}
for (const [btnId, listId] of [["btn-clear-transfers", "transfer-list"], ["btn-clear-jobs", "job-list"]]) {
  $(btnId).addEventListener("click", () => {
    $(listId).querySelectorAll(".job-close:not([hidden])").forEach((b) => b.click());
    updateClearButtons();
  });
}

listen("sync-progress", ({ payload }) => {
  const job = jobFor(payload.id, payload.job);
  if (payload.kind === "stats") {
    job.progress.textContent = payload.line;
  } else {
    addLog(job, payload.line);
  }
});
listen("sync-state", ({ payload }) => {
  const job = jobFor(payload.id, payload.job);
  setJobState(job, payload.state);
  lastJobState.set(payload.id, payload.state);
  onProfileJobState(payload.id, payload.state);
  // アップロード/ダウンロードが終わったら、一覧を最新にする
  if (payload.job === "transfer" && payload.state === "done" && !$("browser-panel").hidden) {
    listCache.clear();
    listCurrent(true);
  }
  if (!ACTIVE_STATES.includes(payload.state)) {
    addLog(job, `--- ${STATE_LABEL[payload.state] ?? payload.state} ---`);
  }
  updateClearButtons();
});

$("btn-sync").addEventListener("click", async () => {
  const source = $("sync-source").value.trim();
  const dest = $("sync-dest").value.trim();
  const watch = $("sync-watch").checked;
  const options = formOptions();
  const msg = $("sync-msg");
  msg.textContent = "";
  if (!source || !dest) {
    msg.textContent = "同期元と同期先を入力してください。";
    return;
  }
  try {
    const id = await invoke("start_sync", { source, dest, watch, options });
    const job = jobFor(id);
    // 先にイベントでカードが作られていた場合に備えて、題名を設定する
    job.card.querySelector(".job-title").textContent = `#${id} ${source} → ${dest}${watch ? "(変更検知)" : ""}`;
  } catch (e) {
    msg.textContent = `エラー: ${e}`;
  }
});

// --- 保存した同期(プロファイル。デスクトップのみ) ---
let profiles = [];
let editingProfileId = "";
const profileJob = new Map(); // プロファイルID -> { jobId, state }
const jobProfile = new Map(); // ジョブID -> プロファイルID
const lastJobState = new Map(); // ジョブID -> 最後に届いた状態(開始の返事より先にイベントが届く場合の補正用)

const isProfileActive = (pid) => ACTIVE_STATES.includes(profileJob.get(pid)?.state);

function onProfileJobState(jobId, state) {
  const pid = jobProfile.get(jobId);
  if (!pid) return;
  profileJob.set(pid, { jobId, state });
  if (!ACTIVE_STATES.includes(state)) jobProfile.delete(jobId);
  renderProfiles();
}

async function loadProfiles() {
  try {
    profiles = await invoke("list_profiles");
  } catch (e) {
    profiles = [];
    $("sync-msg").textContent = `${e}`;
  }
  await refreshLastRuns();
  renderProfiles();
}

// 各プロファイルの「最後の実行結果」(履歴から、同じ 同期元 → 同期先 の最新のもの)
let lastRuns = new Map();
async function refreshLastRuns() {
  lastRuns = new Map();
  try {
    const hist = await invoke("list_history");
    for (const e of hist ?? []) {
      if (e.kind === "sync" && !lastRuns.has(e.title)) lastRuns.set(e.title, e);
    }
  } catch {
    // 履歴が読めなくても一覧は表示する
  }
}
// 実行が終わるたびに更新
listen("sync-state", (ev) => {
  if (["done", "idle", "failed", "idle-error", "stopped"].includes(ev.payload?.state)) {
    setTimeout(async () => {
      await refreshLastRuns();
      renderProfiles();
    }, 400);
  }
});

async function startProfile(p) {
  if (isProfileActive(p.id)) return;
  try {
    const id = await invoke("start_sync", { source: p.source, dest: p.dest, watch: p.watch, options: p.options });
    const state = lastJobState.get(id) ?? "running";
    if (ACTIVE_STATES.includes(state)) jobProfile.set(id, p.id);
    profileJob.set(p.id, { jobId: id, state });
    const job = jobFor(id);
    job.card.querySelector(".job-title").textContent = `#${id} ${p.name}(${p.source} → ${p.dest})`;
    renderProfiles();
  } catch (e) {
    $("sync-msg").textContent = `「${p.name}」を開始できません: ${e}`;
  }
}

async function stopProfile(p) {
  const j = profileJob.get(p.id);
  if (!j) return;
  try {
    await invoke("stop_sync", { id: j.jobId });
  } catch (e) {
    $("sync-msg").textContent = `${e}`;
  }
}

function formOptions() {
  return {
    mode: $("sync-mode").value,
    dry_run: $("sync-dryrun").checked,
    bwlimit: $("sync-bwlimit").value,
    interval_secs: Math.max(0, Math.round(Number($("sync-interval").value) || 0)) * 60,
    excludes: $("sync-excludes").value.split("\n"),
  };
}

function fillForm(p) {
  editingProfileId = p?.id ?? "";
  $("profile-name").value = p?.name ?? "";
  $("sync-source").value = p?.source ?? "";
  $("sync-dest").value = p?.dest ?? "";
  $("sync-watch").checked = p?.watch ?? false;
  $("sync-autostart").checked = p?.autostart ?? false;
  const o = p?.options ?? {};
  $("sync-mode").value = o.mode || "sync";
  $("sync-bwlimit").value = o.bwlimit ?? "";
  $("sync-interval").value = Math.round((o.interval_secs ?? 0) / 60);
  $("sync-dryrun").checked = o.dry_run ?? false;
  $("sync-excludes").value = (o.excludes ?? []).join("\n");
  $("form-title").textContent = p ? `「${p.name}」を編集` : "新しい同期";
}

async function deleteProfile(p) {
  const ok = await askDialog({ title: `「${p.name}」を削除しますか?`, message: "保存した設定だけを消します。同期済みのファイルは消えません。", okLabel: "削除" });
  if (!ok) return;
  await stopProfile(p);
  try {
    await invoke("delete_profile", { id: p.id });
    if (editingProfileId === p.id) fillForm(null);
    await loadProfiles();
  } catch (e) {
    $("sync-msg").textContent = `${e}`;
  }
}

function renderProfiles() {
  const box = $("profile-list");
  box.replaceChildren();
  if (profiles.length === 0) {
    const empty = document.createElement("p");
    empty.className = "note";
    empty.textContent = "まだありません。下のフォームに入力して「保存」すると、ここに並びます。";
    box.appendChild(empty);
    return;
  }
  for (const [i, p] of profiles.entries()) {
    const st = profileJob.get(p.id)?.state;
    const active = ACTIVE_STATES.includes(st);
    const row = document.createElement("div");
    row.className = "profile-row";
    row.dataset.profileId = p.id;
    if (st) row.dataset.state = st;

    const main = document.createElement("div");
    main.className = "profile-main";
    const name = document.createElement("div");
    name.className = "profile-name";
    name.textContent = p.name;
    const paths = document.createElement("div");
    paths.className = "profile-paths";
    paths.textContent = `${p.source} → ${p.dest}`;
    const badges = document.createElement("div");
    badges.className = "profile-badges";
    const last = lastRuns.get(`${p.source} → ${p.dest}`);
    if (last) {
      const b = document.createElement("span");
      b.className = "badge last-run";
      b.dataset.result = last.result;
      b.textContent = `前回: ${RESULT_LABEL[last.result] ?? last.result} ${new Date(last.ts_ms).toLocaleString(window.__i18n ? window.__i18n.locale() : "ja-JP")}`;
      if (last.errors?.length) b.title = last.errors.join("\n");
      badges.appendChild(b);
    }
    for (const [on, label] of [
      [p.watch, "変更検知"],
      [p.autostart, "起動時に自動開始"],
      [p.options?.mode === "copy", "コピー(削除しない)"],
      [p.options?.interval_secs, `${Math.round((p.options?.interval_secs ?? 0) / 60)}分ごと`],
      [p.options?.dry_run, "ドライラン"],
      [p.options?.bwlimit, `速度制限 ${p.options?.bwlimit}`],
      [p.options?.excludes?.length, `除外 ${p.options?.excludes?.length} 件`],
    ]) {
      if (!on) continue;
      const b = document.createElement("span");
      b.className = "badge";
      b.textContent = label;
      badges.appendChild(b);
    }
    main.append(name, paths, badges);

    const state = document.createElement("span");
    state.className = "profile-state";
    state.textContent = st ? (STATE_LABEL[st] ?? st) : "";

    const run = document.createElement("button");
    if (active) {
      run.append(iconEl("icon-square"), " 停止");
      run.addEventListener("click", () => stopProfile(p));
    } else {
      run.append(iconEl("icon-play"), " 開始");
      run.addEventListener("click", () => startProfile(p));
    }
    const edit = document.createElement("button");
    edit.className = "secondary";
    edit.append(iconEl("icon-pencil"), " 編集");
    edit.addEventListener("click", () => fillForm(p));
    const del = document.createElement("button");
    del.className = "danger";
    del.append(iconEl("icon-trash-2"));
    del.title = "削除";
    del.addEventListener("click", () => deleteProfile(p));

    const up = document.createElement("button");
    up.className = "secondary";
    up.append(iconEl("icon-chevron-up"));
    up.title = "上へ";
    up.disabled = i === 0;
    up.addEventListener("click", () => moveProfile(p, -1));
    const down = document.createElement("button");
    down.className = "secondary";
    down.append(iconEl("icon-chevron-down"));
    down.title = "下へ";
    down.disabled = i === profiles.length - 1;
    down.addEventListener("click", () => moveProfile(p, 1));
    const dup = document.createElement("button");
    dup.className = "secondary";
    dup.append(iconEl("icon-copy"));
    dup.title = "複製";
    dup.addEventListener("click", () => duplicateProfile(p));

    row.append(main, state, run, edit, up, down, dup, del);
    box.appendChild(row);
  }
}

async function moveProfile(p, delta) {
  try {
    await invoke("move_profile", { id: p.id, delta });
  } catch (e) {
    $("sync-msg").textContent = `${e}`;
  }
  await loadProfiles();
}

async function duplicateProfile(p) {
  try {
    // 変更検知と自動開始は、複製では切っておく(同じ同期が2つ同時に動かないように)
    await invoke("save_profile", { profile: { ...p, id: "", name: `${p.name} (コピー)`, autostart: false, watch: false } });
    $("sync-msg").textContent = "複製しました(変更検知と自動開始はオフになっています)";
  } catch (e) {
    $("sync-msg").textContent = `${e}`;
  }
  await loadProfiles();
}

$("btn-profiles-export").addEventListener("click", async () => {
  const text = JSON.stringify(profiles.map(({ id, ...rest }) => rest), null, 2);
  await copyPath(text);
  $("sync-msg").textContent = `${profiles.length} 件をクリップボードにコピーしました。別のパソコンで「取り込む」に貼り付けてください`;
});
$("btn-profiles-import").addEventListener("click", () => {
  $("profiles-import-box").hidden = !$("profiles-import-box").hidden;
});
$("btn-profiles-import-go").addEventListener("click", async () => {
  const msg = $("sync-msg");
  try {
    const [ok, skipped] = await invoke("import_profiles", { json: $("profiles-import-text").value });
    msg.textContent = `${ok} 件を取り込みました${skipped.length ? `。取り込めなかったもの: ${skipped.join(" / ")}` : ""}`;
    if (ok > 0) {
      $("profiles-import-text").value = "";
      $("profiles-import-box").hidden = true;
    }
  } catch (e) {
    msg.textContent = `${e}`;
  }
  await loadProfiles();
});

$("btn-save-profile").addEventListener("click", async () => {
  const msg = $("sync-msg");
  msg.textContent = "";
  try {
    const saved = await invoke("save_profile", {
      profile: {
        id: editingProfileId,
        name: $("profile-name").value,
        source: $("sync-source").value,
        dest: $("sync-dest").value,
        watch: $("sync-watch").checked,
        autostart: $("sync-autostart").checked,
        options: formOptions(),
      },
    });
    await loadProfiles();
    fillForm(null);
    msg.textContent = `「${saved.name}」を保存しました。`;
  } catch (e) {
    msg.textContent = `保存できません: ${e}`;
  }
});
$("btn-clear-profile").addEventListener("click", () => fillForm(null));

// --- マウント(デスクトップのみ) ---
async function loadMounts() {
  const box = $("mount-list");
  let list = [];
  try {
    list = await invoke("list_mounts");
  } catch (e) {
    box.textContent = `${e}`;
    return;
  }
  box.replaceChildren();
  if (list.length === 0) {
    const p = document.createElement("p");
    p.className = "note";
    p.textContent = "マウント中のものはありません。";
    box.appendChild(p);
    return;
  }
  for (const point of list) {
    const row = document.createElement("div");
    row.className = "profile-row";
    const main = document.createElement("div");
    main.className = "profile-main";
    const name = document.createElement("div");
    name.className = "profile-name";
    name.textContent = point;
    main.appendChild(name);
    const stop = document.createElement("button");
    stop.append(iconEl("icon-square"), " アンマウント");
    stop.addEventListener("click", async () => {
      try {
        await invoke("stop_mount", { mountPoint: point });
        $("mount-status").textContent = `アンマウントしました: ${point}`;
      } catch (e) {
        $("mount-status").textContent = `エラー: ${e}`;
      }
      loadMounts();
    });
    row.append(main, stop);
    box.appendChild(row);
  }
}

$("btn-mount").addEventListener("click", async () => {
  const remote = $("mount-remote-select").value;
  const mountPoint = $("mount-point").value.trim();
  const btn = $("btn-mount");
  $("mount-status").textContent = "マウント中...";
  btn.disabled = true;
  try {
    await invoke("start_mount", {
      remote,
      mountPoint,
      options: { read_only: $("mount-ro").checked, cache_mode: $("mount-cache").value },
    });
    $("mount-status").textContent = `マウントしました: ${remote}: → ${mountPoint}`;
  } catch (e) {
    $("mount-status").textContent = `${e}`;
  } finally {
    btn.disabled = false;
    loadMounts();
  }
});
document.querySelector('[data-view="mount"]')?.addEventListener("click", () => loadMounts());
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

// --- テーマ(自動 / ライト / ダーク) ---
$("theme-select").value = window.__getTheme ? window.__getTheme() : "auto";
$("theme-select").addEventListener("change", (ev) => window.__setTheme(ev.target.value));

// --- 表示言語(自動 / 日本語 / English)。切り替えると再読み込みする ---
$("lang-select").value = window.__i18n ? window.__i18n.pref() : "auto";
$("lang-select").addEventListener("change", (ev) => window.__i18n && window.__i18n.set(ev.target.value));

// --- rclone の場所(デスクトップ) ---
async function checkRclone() {
  const banner = $("rclone-banner");
  try {
    const version = await invoke("check_rclone");
    banner.hidden = true;
    return { ok: true, version };
  } catch (e) {
    banner.replaceChildren();
    const text = document.createElement("span");
    text.textContent = "rclone が見つかりません。インストールするか、設定で rclone.exe の場所を指定してください。";
    const open = document.createElement("button");
    open.textContent = "設定を開く";
    open.addEventListener("click", () => showView("settings"));
    banner.append(text, open);
    banner.hidden = false;
    return { ok: false, error: String(e) };
  }
}

async function loadRcloneSettings() {
  const st = await invoke("get_settings");
  $("rclone-path").value = st.rclone_path ?? "";
  $("set-tray").checked = st.close_to_tray ?? true;
  $("set-notify").checked = st.notify_on_failure ?? true;
  $("set-transfers").value = st.transfers ?? 0;
  $("set-bwlimit").value = st.bwlimit ?? "";
  $("set-cache-dir").value = st.cache_dir ?? "";
  $("set-cache-size").value = st.cache_max_size ?? "";
  $("set-cache-age").value = st.cache_max_age ?? "";
}

invoke("get_launch_at_login").then((v) => ($("set-login").checked = v)).catch(() => {});
$("set-login").addEventListener("change", async () => {
  try {
    await invoke("set_launch_at_login", { enabled: $("set-login").checked });
  } catch (e) {
    $("set-login").checked = !$("set-login").checked;
    $("rclone-msg").textContent = `設定できません: ${e}`;
  }
});

$("set-transfers").addEventListener("change", async () => {
  const n = Math.min(64, Math.max(0, Math.round(Number($("set-transfers").value) || 0)));
  $("set-transfers").value = n;
  try {
    const cur = await invoke("get_settings");
    await invoke("save_settings", { settings: { ...cur, transfers: n } });
  } catch (e) {
    $("rclone-msg").textContent = `保存できません: ${e}`;
  }
});

$("btn-save-bwlimit").addEventListener("click", async () => {
  const v = $("set-bwlimit").value.trim();
  if (v && !/^\d+(\.\d+)?[bBkKMGTP]?$/.test(v) || Number(v.replace(/[^\d.]/g, "")) === 0 && v) {
    $("rclone-msg").textContent = "速度制限は「5M」「500K」のように数字+単位(B/K/M/G)で入力してください";
    return;
  }
  try {
    const cur = await invoke("get_settings");
    await invoke("save_settings", { settings: { ...cur, bwlimit: v } });
    $("rclone-msg").textContent = v ? `全体の速度制限を ${v} にしました` : "全体の速度制限を解除しました";
  } catch (e) {
    $("rclone-msg").textContent = `保存できません: ${e}`;
  }
});

// 一覧のキャッシュ(設定)
function updateCacheInfo() {
  $("cache-info").textContent = `保存中の一覧: ${listCache.size} フォルダ分`;
}
$("set-listcache").checked = listCacheOn();
$("set-listcache").addEventListener("change", () => {
  try {
    localStorage.setItem("listcache", $("set-listcache").checked ? "1" : "0");
  } catch {
    // 保存できなくても、この回だけは反映される
  }
  if (!$("set-listcache").checked) listCache.clear();
  updateCacheInfo();
});
$("btn-clear-cache").addEventListener("click", () => {
  listCache.clear();
  for (const url of thumbCache.values()) URL.revokeObjectURL(url);
  thumbCache.clear();
  updateCacheInfo();
  $("cache-info").textContent += "(消去しました)";
});
document.querySelector('[data-view="settings"]')?.addEventListener("click", updateCacheInfo);

// マウントのキャッシュ(保存先・最大サイズ・保持期間・使用量・消去)
function fmtBytes(n) {
  return formatSizeJa(n);
}
$("btn-save-mountcache").addEventListener("click", async () => {
  const size = $("set-cache-size").value.trim();
  const age = $("set-cache-age").value.trim();
  const msg = $("mountcache-msg");
  if (size && !/^\d+(\.\d+)?[bBkKMGTP]?$/.test(size)) return void (msg.textContent = "最大サイズは「10G」「500M」のように数字+単位で入力してください");
  if (age && !/^(\d+(ms|s|m|h|d|w|M|y))+$/.test(age)) return void (msg.textContent = "保持期間は「1h」「7d」「1h30m」のように数字+単位で入力してください");
  try {
    const cur = await invoke("get_settings");
    await invoke("save_settings", {
      settings: { ...cur, cache_dir: $("set-cache-dir").value.trim(), cache_max_size: size, cache_max_age: age },
    });
    msg.textContent = "保存しました(次のマウントから反映されます)";
  } catch (e) {
    msg.textContent = `保存できません: ${e}`;
  }
});
$("btn-cache-usage").addEventListener("click", async () => {
  const msg = $("mountcache-msg");
  msg.textContent = "調べています...";
  try {
    const info = await invoke("mount_cache_info");
    msg.textContent = `使用中: ${fmtBytes(info.bytes)}(${info.dir})`;
  } catch (e) {
    msg.textContent = `調べられません: ${e}`;
  }
});
$("btn-clear-mountcache").addEventListener("click", async () => {
  const msg = $("mountcache-msg");
  const ok = await askDialog({ title: "マウントのキャッシュを消去しますか?", message: "開いたファイルの一時的な保存分だけが消えます(クラウド上のファイルは消えません)。マウント中は消せません。", okLabel: "消去" });
  if (!ok) return;
  try {
    const freed = await invoke("clear_mount_cache");
    msg.textContent = `消去しました(${fmtBytes(freed)})`;
  } catch (e) {
    msg.textContent = `${e}`;
  }
});

for (const [id, key] of [["set-tray", "close_to_tray"], ["set-notify", "notify_on_failure"]]) {
  $(id).addEventListener("change", async () => {
    try {
      const cur = await invoke("get_settings");
      await invoke("save_settings", { settings: { ...cur, [key]: $(id).checked } });
    } catch (e) {
      $("rclone-msg").textContent = `保存できません: ${e}`;
    }
  });
}

$("btn-rclone-browse").addEventListener("click", async () => {
  const picked = await window.__TAURI__.dialog.open({ multiple: false, directory: false, title: window.t("rclone の実行ファイルを選択") });
  if (typeof picked === "string") $("rclone-path").value = picked;
});

$("btn-rclone-save").addEventListener("click", async () => {
  const msg = $("rclone-msg");
  try {
    const cur = await invoke("get_settings");
    await invoke("save_settings", { settings: { ...cur, rclone_path: $("rclone-path").value.trim() } });
  } catch (e) {
    msg.textContent = `保存できません: ${e}`;
    return;
  }
  const r = await checkRclone();
  msg.textContent = r.ok ? `保存しました。${r.version} を使います。` : `保存しましたが、rclone を起動できません: ${r.error}`;
  if (r.ok) await loadRemotes();
});

// --- 起動時の初期化 ---
// ファイル/フォルダをウィンドウへドラッグ&ドロップして、いま開いているフォルダへアップロードする(デスクトップ)
async function setupDragDrop() {
  try {
    const wv = window.__TAURI__.webview.getCurrentWebview();
    await wv.onDragDropEvent((ev) => {
      const p = ev.payload;
      const browsing = $("view-browse").classList.contains("active") && !!listing.remote;
      if (p.type === "enter" || p.type === "over") {
        document.body.classList.toggle("drop-active", browsing);
      } else if (p.type === "leave") {
        document.body.classList.remove("drop-active");
      } else if (p.type === "drop") {
        document.body.classList.remove("drop-active");
        if (browsing && p.paths?.length) uploadLocalPaths(p.paths);
      }
    });
  } catch (e) {
    console.error("ドラッグ&ドロップを有効にできません:", e);
  }
}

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
  if (!mobile) {
    // 設定の読み込みに失敗しても、他の機能は使えるようにする
    try {
      await loadRcloneSettings();
      await checkRclone();
    } catch (e) {
      console.error("設定の読み込みに失敗:", e);
    }
  }
  await loadRemotes();
  if (!mobile) setupDragDrop();
  if (!mobile) {
    // 保存した同期を読み込み、「起動時に自動開始」のものを開始する
    await loadProfiles();
    for (const p of profiles) if (p.autostart) await startProfile(p);
  } else {
    initPhotoUpload();
  }
})();


// --- 履歴(デスクトップのみ) ---
const RESULT_LABEL = { ok: "成功", failed: "失敗", stopped: "停止" };

async function loadHistory() {
  const box = $("history-list");
  let list = [];
  try {
    list = await invoke("list_history");
  } catch (e) {
    box.textContent = `読み込めません: ${e}`;
    return;
  }
  box.replaceChildren();
  if (list.length === 0) {
    const p = document.createElement("p");
    p.className = "note";
    p.textContent = "まだ履歴はありません。";
    box.appendChild(p);
    return;
  }
  for (const e of list) {
    const row = document.createElement("div");
    row.className = "history-row";
    row.dataset.result = e.result;
    const head = document.createElement("div");
    head.className = "history-head";
    const badge = document.createElement("span");
    badge.className = "badge";
    badge.textContent = RESULT_LABEL[e.result] ?? e.result;
    const when = document.createElement("span");
    when.className = "history-when";
    when.textContent = `${new Date(e.ts_ms).toLocaleString(window.__i18n ? window.__i18n.locale() : "ja-JP")}(${e.secs}秒)`;
    head.append(badge, when);
    const title = document.createElement("div");
    title.className = "profile-paths";
    title.textContent = e.title;
    row.append(head, title);
    if (e.errors?.length) {
      const pre = document.createElement("pre");
      pre.className = "history-errors";
      pre.textContent = e.errors.join("\n");
      row.appendChild(pre);
    }
    box.appendChild(row);
  }
}
$("btn-history-refresh").addEventListener("click", loadHistory);
$("btn-history-clear").addEventListener("click", async () => {
  const ok = await askDialog({ title: "履歴を消去しますか?", message: "実行結果の記録だけが消えます。", okLabel: "消去" });
  if (!ok) return;
  try {
    await invoke("clear_history");
  } catch (e) {
    $("history-list").textContent = `${e}`;
    return;
  }
  loadHistory();
});


// --- プレビュー(画像・テキスト) ---
const IMAGE_EXT = { png: "image/png", jpg: "image/jpeg", jpeg: "image/jpeg", gif: "image/gif", webp: "image/webp", bmp: "image/bmp", svg: "image/svg+xml", avif: "image/avif" };
const TEXT_EXT = new Set(["txt", "md", "log", "json", "yaml", "yml", "toml", "ini", "conf", "cfg", "csv", "tsv", "xml", "html", "css", "js", "ts", "py", "rs", "go", "java", "c", "h", "cpp", "sh", "bat", "ps1", "srt", "ass", "jsx"]);
const VIDEO_EXT = { mp4: "video/mp4", m4v: "video/mp4", mov: "video/mp4", webm: "video/webm", ogv: "video/ogg", mkv: "video/webm" };
const PREVIEW_MAX_BYTES = 20 * 1024 * 1024;
const VIDEO_PREVIEW_MAX_BYTES = 50 * 1024 * 1024;
const VIDEO_HEAD_BYTES = 12 * 1024 * 1024; // サムネイル用に読む先頭部分
const TEXT_MAX_CHARS = 200000;

function previewKind(name) {
  const ext = (name.split(".").pop() ?? "").toLowerCase();
  if (name.indexOf(".") < 0) return "";
  if (IMAGE_EXT[ext]) return "image";
  if (VIDEO_EXT[ext]) return "video";
  if (TEXT_EXT.has(ext)) return "text";
  return "";
}

let previewUrl = "";
function closePreview() {
  if (previewUrl) URL.revokeObjectURL(previewUrl);
  previewUrl = "";
  $("preview-body").replaceChildren();
  $("preview-dlg").close();
}
$("preview-close").addEventListener("click", closePreview);
$("preview-dlg").addEventListener("cancel", () => {
  if (previewUrl) URL.revokeObjectURL(previewUrl);
  previewUrl = "";
});

// いま開いている一覧の中で、前後のプレビューできるファイルへ移る(画像を順に見られる)
function previewNeighbor(delta) {
  const { remote, path } = listing;
  const list = sortedFiles().filter((x) => !x.IsDir && previewKind(x.Name));
  const i = list.findIndex((x) => x.Name === previewCurrent?.name);
  const next = list[i + delta];
  if (next) previewFile(remote, joinPath(path, next.Name), next);
}
let previewCurrent = null;
$("preview-prev").addEventListener("click", () => previewNeighbor(-1));
$("preview-next").addEventListener("click", () => previewNeighbor(1));
$("preview-dlg").addEventListener("keydown", (ev) => {
  if (ev.key === "ArrowLeft") previewNeighbor(-1);
  else if (ev.key === "ArrowRight") previewNeighbor(1);
});

async function previewFile(remote, full, f) {
  const kind = previewKind(f.Name);
  if (!kind) return;
  const maxBytes = kind === "video" ? VIDEO_PREVIEW_MAX_BYTES : PREVIEW_MAX_BYTES;
  if (f.Size > maxBytes) return browseMsg(`大きすぎるのでプレビューできません(${formatSize(f.Size)})。ダウンロードしてください`);
  browseMsg(`「${f.Name}」を読み込み中...`);
  try {
    const b64 = await invoke("read_file", { remote, path: full });
    browseMsg("");
    const bin = atob(b64);
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
    const body = $("preview-body");
    body.replaceChildren();
    if (previewUrl) URL.revokeObjectURL(previewUrl);
    previewUrl = "";
    if (kind === "image") {
      const ext = (f.Name.split(".").pop() ?? "").toLowerCase();
      previewUrl = URL.createObjectURL(new Blob([bytes], { type: IMAGE_EXT[ext] }));
      const img = document.createElement("img");
      img.src = previewUrl;
      img.alt = f.Name;
      body.appendChild(img);
    } else if (kind === "video") {
      const ext = (f.Name.split(".").pop() ?? "").toLowerCase();
      previewUrl = URL.createObjectURL(new Blob([bytes], { type: VIDEO_EXT[ext] }));
      const v = document.createElement("video");
      v.src = previewUrl;
      v.controls = true;
      v.autoplay = true;
      v.style.maxWidth = "100%";
      v.style.maxHeight = "66vh";
      v.addEventListener("error", () => browseMsg("この動画は再生できません(形式が未対応かもしれません)。ダウンロードしてください"));
      body.appendChild(v);
    } else {
      let text = new TextDecoder("utf-8").decode(bytes);
      const cut = text.length > TEXT_MAX_CHARS;
      if (cut) text = text.slice(0, TEXT_MAX_CHARS);
      const pre = document.createElement("pre");
      pre.textContent = text + (cut ? "\n…(長いので途中までです)" : "");
      body.appendChild(pre);
    }
    previewCurrent = { name: f.Name };
    $("preview-title").textContent = f.Name;
    $("preview-download").onclick = () => downloadEntry(remote, full, f.Name, false);
    if (!$("preview-dlg").open) $("preview-dlg").showModal();
  } catch (e) {
    browseMsg(`プレビューできません: ${e}`);
  }
}


// --- フォルダの下を丸ごと検索(デスクトップ) ---
function openSearch() {
  if (!listing.remote) return;
  $("search-status").textContent = `検索場所: ${listing.remote}:${listing.path}`;
  $("search-list").replaceChildren();
  $("search-dlg").showModal();
  $("search-q").focus();
}
$("btn-search").addEventListener("click", openSearch);
$("search-close").addEventListener("click", () => $("search-dlg").close());
async function runSearch() {
  const q = $("search-q").value.trim();
  const st = $("search-status");
  const list = $("search-list");
  if (!q) return;
  const { remote, path } = listing;
  st.textContent = "検索中...";
  list.replaceChildren();
  $("search-go").disabled = true;
  try {
    const hits = await invoke("search_files", { remote, path, query: q, limit: 300 });
    st.textContent = hits.length === 0 ? "見つかりませんでした" : `${hits.length} 件${hits.length >= 300 ? "(多いので300件で打ち切り)" : ""}`;
    for (const h of hits) {
      const isDir = h.endsWith("/");
      const rel = h.replace(/\/$/, "");
      const li = document.createElement("li");
      li.append(iconEl(isDir ? "icon-folder" : "icon-file"), ` ${rel}${isDir ? "/" : ""}`);
      li.addEventListener("click", () => {
        const full = joinPath(path, rel);
        $("search-dlg").close();
        // フォルダならそこを開き、ファイルなら含まれるフォルダを開いて名前で絞り込む
        if (isDir) {
          $("path-input").value = full;
          $("file-filter").value = "";
        } else {
          $("path-input").value = parentPathKeepAbs(full);
          $("file-filter").value = full.split("/").pop();
        }
        listCurrent();
      });
      list.appendChild(li);
    }
  } catch (e) {
    st.textContent = `検索できません: ${e}`;
  } finally {
    $("search-go").disabled = false;
  }
}
$("search-go").addEventListener("click", runSearch);
$("search-q").addEventListener("keydown", (ev) => {
  if (ev.key === "Enter") runSearch();
});


// --- サムネイル(画像ファイルの小さなプレビューを名前の横に表示) ---
const THUMB_MAX_BYTES = 2 * 1024 * 1024;
const thumbCache = new Map(); // "remote:path" -> blob URL(古いものから捨てる)
let thumbActive = 0;
const thumbQueue = [];

function thumbsOn() {
  try {
    return localStorage.getItem("thumbs") === "1";
  } catch {
    return false;
  }
}

function pumpThumbs() {
  while (thumbActive < 3 && thumbQueue.length) {
    const img = thumbQueue.shift();
    if (!img.isConnected) continue;
    const { remote, full, name, video, size } = img._thumbSrc;
    const key = `${remote}:${full}`;
    if (thumbCache.has(key)) {
      img.src = thumbCache.get(key);
      img.classList.add("loaded");
      continue;
    }
    thumbActive++;
    (video ? videoThumb(remote, full, name, size) : invoke("read_file", { remote, path: full }).then((b64) => imageBlobUrl(b64, name)))
      .then((url) => {
        thumbCache.set(key, url);
        if (thumbCache.size > 200) {
          const oldest = thumbCache.keys().next().value;
          URL.revokeObjectURL(thumbCache.get(oldest));
          thumbCache.delete(oldest);
        }
        if (img.isConnected) {
          img.src = url;
          img.classList.add("loaded");
        }
      })
      .catch(() => {})
      .finally(() => {
        thumbActive--;
        pumpThumbs();
      });
  }
}

// 画面に見えたものだけ読み込む
const thumbObserver = new IntersectionObserver(
  (entries) => {
    for (const e of entries) {
      if (e.isIntersecting) {
        thumbObserver.unobserve(e.target);
        thumbQueue.push(e.target);
      }
    }
    pumpThumbs();
  },
  { rootMargin: "100px" },
);

$("btn-thumbs").addEventListener("click", () => {
  try {
    localStorage.setItem("thumbs", thumbsOn() ? "0" : "1");
  } catch {
    // 保存できなくても、この回の表示だけ切り替わる
  }
  $("btn-thumbs").classList.toggle("active", thumbsOn());
  renderList();
});
$("btn-thumbs").classList.toggle("active", thumbsOn());


// --- 共有リンクの一覧(デスクトップのみ) ---
async function loadLinks() {
  const box = $("links-list");
  let list = [];
  try {
    list = await invoke("list_links");
  } catch (e) {
    box.textContent = `読み込めません: ${e}`;
    return;
  }
  box.replaceChildren();
  if (list.length === 0) {
    const p = document.createElement("p");
    p.className = "note";
    p.textContent = "まだ共有リンクはありません。ファイルを右クリック →「共有リンクを作る…」で作れます。";
    box.appendChild(p);
    return;
  }
  const now = Date.now();
  for (const r of list) {
    const expired = r.expires_ms != null && r.expires_ms <= now;
    const row = document.createElement("div");
    row.className = "history-row";
    row.dataset.result = expired ? "failed" : "ok";
    const head = document.createElement("div");
    head.className = "history-head";
    const badge = document.createElement("span");
    badge.className = "badge";
    badge.textContent = expired ? "期限切れ" : r.expires_ms ? `期限 ${new Date(r.expires_ms).toLocaleString(window.__i18n ? window.__i18n.locale() : "ja-JP")}` : "期限なし";
    const when = document.createElement("span");
    when.className = "history-when";
    when.textContent = `作成 ${new Date(r.created_ms).toLocaleString(window.__i18n ? window.__i18n.locale() : "ja-JP")}`;
    head.append(badge, when);
    const title = document.createElement("div");
    title.className = "profile-paths";
    title.textContent = `${r.remote}:${r.path}`;
    const url = document.createElement("input");
    url.type = "text";
    url.readOnly = true;
    url.value = r.url;
    url.className = "link-url-box";
    const actions = document.createElement("div");
    actions.className = "row";
    const copy = document.createElement("button");
    copy.className = "secondary";
    copy.append(iconEl("icon-clipboard-copy"), " コピー");
    copy.addEventListener("click", async () => {
      await copyPath(r.url);
      $("links-msg").textContent = "コピーしました";
    });
    const unlink = document.createElement("button");
    unlink.className = "secondary danger";
    unlink.append(iconEl("icon-link-2-off"), " リンクを無効にする");
    unlink.addEventListener("click", async () => {
      const ok = await askDialog({ title: "リンクを無効にしますか?", message: `${r.remote}:${r.path}\nこのURLでは開けなくなります。`, okLabel: "無効にする" });
      if (!ok) return;
      try {
        await invoke("public_link", { remote: r.remote, path: r.path, options: { expire: "", unlink: true } });
        $("links-msg").textContent = "無効にしました";
      } catch (e) {
        $("links-msg").textContent = `無効にできませんでした: ${e}`;
      }
      loadLinks();
    });
    const forget = document.createElement("button");
    forget.className = "secondary";
    forget.append(iconEl("icon-x"), " 一覧から消す");
    forget.title = "リンク自体は無効になりません";
    forget.addEventListener("click", async () => {
      await invoke("remove_link_record", { id: r.id });
      loadLinks();
    });
    actions.append(copy, unlink, forget);
    row.append(head, title, url, actions);
    box.appendChild(row);
  }
}
$("btn-links-refresh").addEventListener("click", loadLinks);


// --- ギャラリー表示(写真・画像を大きなサムネイルで並べる) ---
const GALLERY_THUMB_MAX = 8 * 1024 * 1024;

function galleryOn() {
  try {
    return localStorage.getItem("gallery") === "1";
  } catch {
    return false;
  }
}

function renderGallery(remote, path, files) {
  const box = $("gallery");
  box.replaceChildren();
  if (listing.files.length === 0) return void box.appendChild(messageDiv("(空です)"));
  if (files.length === 0) return void box.appendChild(messageDiv("(該当するファイルがありません)"));
  for (const f of files) {
    const full = joinPath(path, f.Name);
    const card = document.createElement("div");
    card.className = "gcard";
    card._entry = { remote, full, f };
    card.title = `${remote}:${full}`;

    const check = document.createElement("input");
    check.type = "checkbox";
    check.className = "gcheck";
    check.checked = selected.has(full);
    check.addEventListener("click", (ev) => ev.stopPropagation());
    check.addEventListener("change", () => {
      if (check.checked) selected.add(full);
      else selected.delete(full);
      card.classList.toggle("selected", check.checked);
      updateBulkBar();
    });

    const thumb = document.createElement("div");
    thumb.className = "gthumb";
    const kindOf = f.IsDir ? "" : previewKind(f.Name);
    // 動画は、スマホでは先頭を部分的に読む方法がないので小さいものだけ
    const videoOk = kindOf === "video" && (!isMobile() || f.Size <= VIDEO_HEAD_BYTES);
    const isImage = (kindOf === "image" && f.Size >= 0 && f.Size <= GALLERY_THUMB_MAX) || videoOk;
    if (isImage) {
      const img = document.createElement("img");
      img.className = "thumb gimg";
      img.alt = "";
      img._thumbSrc = { remote, full, name: f.Name, video: kindOf === "video", size: f.Size };
      thumb.append(fileIcon(f), img); // 読み込めるまではアイコンを出しておく
      thumbObserver.observe(img);
    } else {
      thumb.appendChild(fileIcon(f));
    }
    const label = document.createElement("div");
    label.className = "glabel";
    label.textContent = f.Name;
    const sub = document.createElement("div");
    sub.className = "gsub";
    sub.textContent = f.IsDir ? "フォルダ" : formatSize(f.Size);
    if (kindOf === "video") {
      const badge = document.createElement("span");
      badge.className = "gplay";
      badge.appendChild(iconEl("icon-play"));
      thumb.appendChild(badge);
    }
    card.append(check, thumb, label, sub);
    card.classList.toggle("selected", selected.has(full));
    card.classList.toggle("is-dir", f.IsDir);

    if (f.IsDir) {
      card.addEventListener("click", () => {
        $("path-input").value = full;
        listCurrent();
      });
    } else if (previewKind(f.Name)) {
      card.classList.add("previewable");
      card.addEventListener("click", () => previewFile(remote, full, f));
    }
    box.appendChild(card);
  }
  updateBulkBar();
}

function messageDiv(text) {
  const d = document.createElement("p");
  d.className = "note";
  d.textContent = text;
  return d;
}

$("btn-gallery").addEventListener("click", () => {
  try {
    localStorage.setItem("gallery", galleryOn() ? "0" : "1");
  } catch {
    // 保存できなくても、この回の表示だけ切り替わる
  }
  if (listing.remote) renderList();
  else $("btn-gallery").classList.toggle("active", galleryOn());
});
$("btn-gallery").classList.toggle("active", galleryOn());


function b64ToBytes(b64) {
  const bin = atob(b64);
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
  return bytes;
}

function imageBlobUrl(b64, name) {
  const ext = (name.split(".").pop() ?? "").toLowerCase();
  return URL.createObjectURL(new Blob([b64ToBytes(b64)], { type: IMAGE_EXT[ext] }));
}

// 動画の先頭部分を読み込み、少し進んだ場面を1枚だけ切り出してサムネイルにする。
// 先頭に情報がない形式(末尾に情報を持つmp4など)や未対応の形式は失敗し、アイコンのまま残る。
async function videoThumb(remote, full, name, size) {
  const b64 = isMobile()
    ? await invoke("read_file", { remote, path: full })
    : await invoke("read_file_head", { remote, path: full, bytes: VIDEO_HEAD_BYTES });
  const ext = (name.split(".").pop() ?? "").toLowerCase();
  const url = URL.createObjectURL(new Blob([b64ToBytes(b64)], { type: VIDEO_EXT[ext] }));
  try {
    const v = document.createElement("video");
    v.muted = true;
    v.preload = "auto";
    v.src = url;
    await new Promise((resolve, reject) => {
      const t = setTimeout(() => reject(new Error("timeout")), 8000);
      v.addEventListener("error", () => reject(new Error("decode")), { once: true });
      v.addEventListener("loadeddata", () => {
        const d = Number.isFinite(v.duration) ? v.duration : 0;
        v.currentTime = Math.min(1, d * 0.1);
      }, { once: true });
      v.addEventListener("seeked", () => {
        clearTimeout(t);
        resolve();
      }, { once: true });
    });
    const w = 320;
    const h = Math.max(1, Math.round((w * (v.videoHeight || 9)) / (v.videoWidth || 16)));
    const canvas = document.createElement("canvas");
    canvas.width = w;
    canvas.height = h;
    canvas.getContext("2d").drawImage(v, 0, 0, w, h);
    const blob = await new Promise((resolve) => canvas.toBlob(resolve, "image/jpeg", 0.8));
    if (!blob) throw new Error("canvas");
    return URL.createObjectURL(blob);
  } finally {
    URL.revokeObjectURL(url);
  }
}


// --- 写真の自動アップロード(Android) ---
// 設定は端末に保存される。有効なとき、起動時と前面に戻ったときに(10分以上あいていれば)自動で実行する。
const photo = { running: false, lastRun: 0, enabled: false };

function photoMsg(text) {
  $("photo-msg").textContent = text;
}

/** "remote:path" を設定の形に分ける */
function parsePhotoDest(text) {
  const t = text.trim();
  const i = t.indexOf(":");
  if (i <= 0) return { remote: "", path: "" };
  return { remote: t.slice(0, i), path: t.slice(i + 1) };
}

function readPhotoForm() {
  const { remote, path } = parsePhotoDest($("photo-dest").value);
  return {
    enabled: $("photo-enabled").checked,
    remote,
    path,
    folders: $("photo-folders").value.split(/[,、\n]/).map((x) => x.trim()).filter(Boolean),
    include_videos: $("photo-videos").checked,
  };
}

function fillPhotoForm(s) {
  $("photo-enabled").checked = s.enabled;
  $("photo-dest").value = s.remote ? `${s.remote}:${s.path}` : "";
  $("photo-folders").value = s.folders.join(", ");
  $("photo-videos").checked = s.include_videos;
  photo.enabled = s.enabled;
}

/** 写真を読む権限を確保する。ダイアログの答えを最大60秒待つ。 */
async function ensurePhotoPermission() {
  if (await invoke("photo_permission", { request: false })) return true;
  await invoke("photo_permission", { request: true });
  for (let i = 0; i < 60; i++) {
    await new Promise((r) => setTimeout(r, 1000));
    if (await invoke("photo_permission", { request: false })) return true;
  }
  return false;
}

async function savePhotoSettings() {
  const form = readPhotoForm();
  if (form.enabled && !form.remote) {
    $("photo-enabled").checked = false;
    return photoMsg("先にアップロード先を選んでください");
  }
  try {
    if (form.enabled) {
      photoMsg("写真へのアクセスを確認しています...");
      if (!(await ensurePhotoPermission())) {
        $("photo-enabled").checked = false;
        form.enabled = false;
        await invoke("photo_settings_set", { settings: form });
        return photoMsg("写真へのアクセスが許可されていません。端末の設定でこのアプリに「写真と動画」を許可してください");
      }
    }
    const saved = await invoke("photo_settings_set", { settings: form });
    fillPhotoForm(saved);
    photoMsg(saved.enabled ? "保存しました。自動アップロードをオンにしました" : "保存しました(自動アップロードはオフです)");
    if (saved.enabled) runPhotoUpload(true);
  } catch (e) {
    photoMsg(`保存できません: ${e}`);
  }
}

async function runPhotoUpload(manual) {
  if (photo.running) return;
  photo.running = true;
  photo.lastRun = Date.now();
  if (manual) photoMsg("写真を探しています...");
  try {
    // 日時で付けるファイル名・フォルダ名は端末の現地時刻で決めるので、UTC との差(分)を渡す
    const r = await invoke("photo_upload_run", { tzOffsetMinutes: -new Date().getTimezoneOffset() });
    if (r.total === 0) {
      if (manual) photoMsg("新しくアップロードする写真はありません");
    } else {
      const err = r.errors.length ? ` ${r.errors.join(" / ")}` : "";
      photoMsg(`${r.uploaded} 件の写真をアップロードしました${r.failed ? `(${r.failed} 件は失敗)` : ""}${err}`);
    }
  } catch (e) {
    photoMsg(`エラー: ${e}`);
  } finally {
    photo.running = false;
  }
}

async function initPhotoUpload() {
  try {
    if (!(await invoke("photo_supported"))) return;
    $("photo-section").hidden = false;
    fillPhotoForm(await invoke("photo_settings_get"));
  } catch (e) {
    console.error("写真の自動アップロードの設定を読めません:", e);
    return;
  }
  $("photo-enabled").addEventListener("change", savePhotoSettings);
  $("btn-photo-save").addEventListener("click", savePhotoSettings);
  $("btn-photo-run").addEventListener("click", async () => {
    const form = readPhotoForm();
    if (!form.remote) return photoMsg("先にアップロード先を選んでください");
    try {
      // 設定(アップロード先など)を反映してから、有効・無効にかかわらず今すぐ一度だけ実行する
      if (!(await ensurePhotoPermission())) return photoMsg("写真へのアクセスが許可されていません。端末の設定でこのアプリに「写真と動画」を許可してください");
      await invoke("photo_settings_set", { settings: form });
    } catch (e) {
      return photoMsg(`エラー: ${e}`);
    }
    runPhotoUpload(true);
  });
  window.__TAURI__.event.listen("photo-upload", (ev) => {
    const p = ev.payload;
    if (p.phase === "uploading") photoMsg(`アップロード中 (${p.done + 1}/${p.total}) ${p.current}`);
    else if (p.phase === "scanning") photoMsg("写真を探しています...");
  });
  // 起動時と、前面に戻ったとき(10分以上あいていれば)に自動で動かす
  const auto = () => {
    if (photo.enabled && Date.now() - photo.lastRun > 10 * 60 * 1000) runPhotoUpload(false);
  };
  document.addEventListener("visibilitychange", () => document.visibilityState === "visible" && auto());
  auto();
}
