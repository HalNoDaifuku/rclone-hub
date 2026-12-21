// Androidエミュレーター上でAPKを実際に起動し、画面(WebView)をChrome DevTools Protocol経由で操作して
// 設定の取り込み / ブラウズ / 同期 / 並列同期 を検証する。実機が無くてもCIで動作確認できるようにするためのもの。
//
// 使い方(adbが使える状態で): node tools/android-e2e.mjs <path/to/app.apk>
// 出力: E2E_OUT(既定 e2e-report)にスクリーンショット・logcat・summary.md を保存する。

import { execFileSync } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const PKG = "com.halnodaifuku.rclonehub";
const APK = process.argv[2];
const OUT = process.env.E2E_OUT || "e2e-report";
const BASE = `/data/data/${PKG}/files/rh`;

if (!APK) {
  console.error("usage: node tools/android-e2e.mjs <apk>");
  process.exit(2);
}
mkdirSync(OUT, { recursive: true });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const adb = (args, opts = {}) => execFileSync("adb", args, { encoding: "utf8", ...opts });
const sh = (cmd) => adb(["shell", cmd]);
const asApp = (cmd) => sh(`run-as ${PKG} sh -c '${cmd}'`);

function shot(name) {
  const buf = execFileSync("adb", ["exec-out", "screencap", "-p"], { maxBuffer: 64 * 1024 * 1024 });
  writeFileSync(join(OUT, `${name}.png`), buf);
}

const results = [];
async function step(name, fn) {
  try {
    await fn();
    results.push({ name, ok: true });
    console.log(`✔ ${name}`);
  } catch (e) {
    results.push({ name, ok: false, detail: String(e?.message ?? e) });
    console.log(`✘ ${name}: ${e?.message ?? e}`);
    try {
      shot(`fail-${name.replace(/\W+/g, "_")}`);
    } catch {
      /* 画面が取れなくても続行 */
    }
  }
}

function assert(cond, msg) {
  if (!cond) throw new Error(msg);
}

async function waitFor(fn, timeoutMs, what) {
  const end = Date.now() + timeoutMs;
  let last;
  while (Date.now() < end) {
    try {
      const v = await fn();
      if (v) return v;
    } catch (e) {
      last = e;
    }
    await sleep(1000);
  }
  throw new Error(`タイムアウト: ${what}${last ? ` (${last.message ?? last})` : ""}`);
}

// ---- Chrome DevTools Protocol(WebViewのデバッグソケット経由) ----
let cdp;
async function connectCdp(pid) {
  adb(["forward", "tcp:9222", `localabstract:webview_devtools_remote_${pid}`]);
  const targets = await waitFor(
    async () => {
      const t = await (await fetch("http://127.0.0.1:9222/json")).json();
      return t.some((x) => x.type === "page") ? t : null;
    },
    60_000,
    "WebViewのデバッグ接続(デバッグビルドでWebViewのデバッグが有効か確認)",
  );
  const page = targets.find((x) => x.type === "page");
  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((res, rej) => {
    ws.onopen = res;
    ws.onerror = () => rej(new Error("WebSocket接続に失敗"));
  });
  let id = 0;
  const pending = new Map();
  ws.onmessage = (ev) => {
    const m = JSON.parse(ev.data);
    if (m.id && pending.has(m.id)) {
      pending.get(m.id)(m);
      pending.delete(m.id);
    }
  };
  cdp = {
    send: (method, params = {}) =>
      new Promise((res) => {
        const i = ++id;
        pending.set(i, res);
        ws.send(JSON.stringify({ id: i, method, params }));
      }),
  };
}

/** ページ内でJSを実行して結果を返す(Promiseも待つ) */
async function js(expression) {
  const m = await cdp.send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
  if (m.error) throw new Error(JSON.stringify(m.error));
  const r = m.result;
  if (r.exceptionDetails) {
    throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text || "JS error");
  }
  return r.result.value;
}
const invoke = (cmd, args = {}) =>
  js(`window.__TAURI__.core.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args)})`);
const text = (id) => js(`document.getElementById(${JSON.stringify(id)}).textContent`);

// ---- テスト本体 ----
console.log(`APK: ${APK}`);
adb(["wait-for-device"]);
adb(["install", "-r", APK]);

await step("アプリを起動できる", async () => {
  adb(["shell", "monkey", "-p", PKG, "-c", "android.intent.category.LAUNCHER", "1"]);
  const pid = await waitFor(() => sh(`pidof ${PKG}`).trim().split(/\s+/)[0], 30_000, "アプリのプロセス");
  await connectCdp(pid);
  await waitFor(() => js("typeof window.__TAURI__ === 'object' && document.readyState === 'complete'"), 30_000, "画面の読み込み");
  // エミュレーターの言語は英語なので、画面の文言で確かめるテストのために日本語表示に固定して読み込み直す
  await js(`localStorage.setItem('lang', 'ja'); location.reload()`);
  await sleep(1500);
  await waitFor(
    () => js("typeof window.__TAURI__ === 'object' && document.readyState === 'complete' && document.documentElement.lang === 'ja'"),
    30_000,
    "日本語表示での再読み込み",
  );
});

await step("モバイル版として動作する(マウント非表示・設定画面あり)", async () => {
  const info = await invoke("platform_info");
  assert(info.mobile === true, `platform_info.mobile が true ではない: ${JSON.stringify(info)}`);
  const hidden = await js(
    `getComputedStyle(document.querySelector('[data-view=mount]')).display === 'none' && getComputedStyle(document.querySelector('[data-view=settings]')).display !== 'none'`,
  );
  assert(hidden, "マウントが非表示、設定が表示になっていない");
});

await step("設定が無い初回は取り込み画面が出る", async () => {
  await waitFor(() => js(`document.getElementById('view-settings').classList.contains('active')`), 30_000, "設定画面の表示");
  shot("01-settings");
});

await step("rclone.conf を取り込める(librclone が動く)", async () => {
  await js(`(() => {
    document.getElementById('conf-text').value = '[local]\\ntype = local\\n\\n[web]\\ntype = http\\nurl = https://downloads.rclone.org/\\n';
    document.getElementById('btn-import').click();
  })()`);
  await waitFor(async () => (await text("conf-msg")).includes("リモート 2 件"), 60_000, "取り込み完了のメッセージ");
  const remotes = await invoke("list_remotes");
  assert(remotes.includes("local"), `list_remotes に local が無い: ${JSON.stringify(remotes)}`);
  shot("02-imported");
});

await step("ネットワーク: HTTPSのリモート(DNS/TLS証明書)を一覧できる", async () => {
  const files = await waitFor(() => invoke("list_path", { remote: "web", path: "" }), 60_000, "https://downloads.rclone.org/ の一覧取得");
  assert(Array.isArray(files) && files.length > 0, `一覧が空: ${JSON.stringify(files)}`);
});

await step("テスト用ファイルを用意する", async () => {
  asApp(`mkdir -p files/rh/src files/rh/dst1 files/rh/dst2 files/rh/dst3 && echo hello > files/rh/src/a.txt`);
});

await step("ブラウズ: リモートがアイコン付きの一覧で出る", async () => {
  await js(`document.querySelector('[data-view=browse]').click()`);
  const cards = await js(`Array.from(document.querySelectorAll('.remote-card')).map(c => c.dataset.remote + ':' + c.querySelector('small').textContent + ':' + (c.querySelector('.remote-icon')?.textContent ?? ''))`);
  assert(cards.length === 2, `リモートのカードが2つではない: ${JSON.stringify(cards)}`);
  assert(cards.some((c) => c.startsWith("local:local:")), `local のカードが無い: ${JSON.stringify(cards)}`);
  assert(cards.some((c) => c.startsWith("web:http:")), `web(http) のカードが無い: ${JSON.stringify(cards)}`);
  shot("03a-remotes");
});

await step("ブラウズ: リモートを押すと中身を見られる", async () => {
  await js(`document.querySelector('.remote-card[data-remote=local]').click()`);
  await waitFor(() => js(`!document.getElementById('browser-panel').hidden && document.getElementById('remote-grid').hidden`), 10_000, "ブラウズ画面への切り替え");
  await js(`(() => {
    document.getElementById('path-input').value = ${JSON.stringify(`${BASE}/src`)};
    document.getElementById('btn-list').click();
  })()`);
  await waitFor(async () => (await text("file-list")).includes("a.txt"), 30_000, "a.txt が一覧に出る");
  const row = await js(`Array.from(document.querySelectorAll('#file-list tr')).find(t => t.textContent.includes('a.txt')).textContent`);
  assert(row.includes("6 B"), `サイズが読みやすい形式で出ていない: ${row}`);
  await js(`(() => { const f = document.getElementById('file-filter'); f.value = 'zzz'; f.dispatchEvent(new Event('input')); })()`);
  assert((await text("file-list")).includes("該当するファイルがありません"), "絞り込みが効かない");
  await js(`(() => { const f = document.getElementById('file-filter'); f.value = 'A.T'; f.dispatchEvent(new Event('input')); })()`);
  assert((await text("file-list")).includes("a.txt"), "絞り込み(大文字小文字を区別しない)が効かない");
  await js(`(() => { const f = document.getElementById('file-filter'); f.value = ''; f.dispatchEvent(new Event('input')); })()`);
  // 選択すると一括操作バーが出る
  await js(`document.querySelector('#file-list input[type=checkbox]').click()`);
  assert(await js(`!document.getElementById('bulk-bar').hidden && document.getElementById('bulk-count').textContent.includes('1')`), "選択しても一括操作バーが出ない");
  await js(`document.getElementById('bulk-clear').click()`);
  const crumb = await text("breadcrumb");
  assert(crumb.startsWith("local:/") && crumb.endsWith("src") && crumb.includes("data/data"), `フルパスが表示されていない: ${crumb}`);
  shot("03-browse");
});

await step("ブラウズ: 長押し/右クリックのメニューが出る", async () => {
  // 右クリック相当(contextmenuイベント)
  await js(`(() => {
    const tr = Array.from(document.querySelectorAll('#file-list tr')).find(t => t.textContent.includes('a.txt'));
    tr.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 40, clientY: 40 }));
  })()`);
  const labels = await js(`Array.from(document.querySelectorAll('#ctx-menu button')).map(b => b.textContent)`);
  assert(labels.some((l) => l.includes("ダウンロード")) && labels.some((l) => l.includes("名前変更")) && labels.some((l) => l.includes("削除")), `メニュー項目が足りない: ${JSON.stringify(labels)}`);
  shot("03b-menu");
  await js(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))`);
  assert(await js(`document.getElementById('ctx-menu').hidden`), "Escでメニューが閉じない");
  // 長押し(touchstartから0.5秒)
  await js(`(() => {
    const tr = Array.from(document.querySelectorAll('#file-list tr')).find(t => t.textContent.includes('a.txt'));
    const t = new Touch({ identifier: 1, target: tr, clientX: 50, clientY: 50 });
    tr.dispatchEvent(new TouchEvent('touchstart', { bubbles: true, touches: [t], targetTouches: [t], changedTouches: [t] }));
  })()`);
  await waitFor(() => js(`!document.getElementById('ctx-menu').hidden`), 3_000, "長押しメニューの表示");
  await js(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))`);
});

await step("スマホでは同期タブが表示されない", async () => {
  const hidden = await js(
    `getComputedStyle(document.querySelector('[data-view=sync]')).display === 'none'`,
  );
  assert(hidden, "同期タブがモバイルで表示されている");
});

await step("同じ同期を同時に2つ実行できる(並列ジョブ)", async () => {
  await js(`(() => {
    window.__done = 0;
    window.__TAURI__.event.listen('sync-state', (e) => { if (e.payload.state === 'done' || e.payload.state === 'failed') window.__done++; });
  })()`);
  const ids = await Promise.all([
    invoke("start_sync", { source: `${BASE}/src`, dest: `${BASE}/dst2` }),
    invoke("start_sync", { source: `${BASE}/src`, dest: `${BASE}/dst3` }),
  ]);
  assert(ids[0] !== ids[1], `ジョブIDが重複: ${ids}`);
  await waitFor(() => js("window.__done >= 2"), 60_000, "2つの同期ジョブの完了");
  for (const d of ["dst2", "dst3"]) {
    const files = await invoke("list_path", { remote: "local", path: `${BASE}/${d}` });
    assert(files.some((f) => f.Name === "a.txt"), `${d} に a.txt が無い`);
  }
});

await step("ファイル操作: フォルダ作成・アップロード・名前変更・ダウンロード・削除", async () => {
  const r = "local";
  const dir = `${BASE}/ops`;
  const ls = async (p) => (await invoke("list_path", { remote: r, path: p })).map((f) => f.Name).sort();
  await invoke("make_dir", { remote: r, path: dir });
  await invoke("make_dir", { remote: r, path: `${dir}/sub` });
  const b64 = Buffer.from("こんにちは").toString("base64");
  await invoke("upload_file", { remote: r, dir, name: "up.txt", data: b64 });
  assert((await ls(dir)).join() === "sub,up.txt", `作成/アップロード後の一覧が違う: ${await ls(dir)}`);
  await invoke("rename_entry", { remote: r, from: `${dir}/up.txt`, to: `${dir}/renamed.txt`, isDir: false });
  assert((await ls(dir)).join() === "renamed.txt,sub", `ファイル名変更後の一覧が違う: ${await ls(dir)}`);
  await invoke("rename_entry", { remote: r, from: `${dir}/sub`, to: `${dir}/sub2`, isDir: true });
  assert((await ls(dir)).join() === "renamed.txt,sub2", `フォルダ名変更後の一覧が違う: ${await ls(dir)}`);
  // 分割アップロード(大きなファイル用): 3回に分けて送り、つなげた内容になる
  const up = await invoke("upload_begin");
  for (const part of ["AAA", "BBB", "CCC"]) {
    await invoke("upload_chunk", { id: up, data: Buffer.from(part).toString("base64") });
  }
  await invoke("upload_finish", { id: up, remote: r, dir, name: "chunked.txt" });
  const chunked = await invoke("read_file", { remote: r, path: `${dir}/chunked.txt` });
  assert(Buffer.from(chunked, "base64").toString() === "AAABBBCCC", "分割アップロードの内容が一致しない");
  assert(await invoke("upload_chunk", { id: "../etc", data: "" }).then(() => false, () => true), "不正なアップロードIDを拒否していない");
  await invoke("delete_entry", { remote: r, path: `${dir}/chunked.txt`, isDir: false });
  const got = await invoke("read_file", { remote: r, path: `${dir}/renamed.txt` });
  assert(got === b64, "ダウンロードした内容が一致しない");
  await invoke("delete_entry", { remote: r, path: `${dir}/renamed.txt`, isDir: false });
  await invoke("delete_entry", { remote: r, path: `${dir}/sub2`, isDir: true });
  assert((await ls(dir)).length === 0, `削除後も残っている: ${await ls(dir)}`);
});

await step("写真の自動アップロード: 初期はオフ、撮影日の年/月フォルダに振り分けて送り、2回目は送らない", async () => {
  assert((await invoke("photo_supported")) === true, "photo_supported が true ではない");
  const initial = await invoke("photo_settings_get");
  assert(initial.enabled === false, `初期設定がオフではない: ${JSON.stringify(initial)}`);

  // 端末の写真フォルダにテスト用の写真を置く(中身は何でもよい。日付はファイル名・更新日時から決まる)
  for (const perm of ["READ_MEDIA_IMAGES", "READ_MEDIA_VIDEO", "READ_EXTERNAL_STORAGE"]) {
    try {
      adb(["shell", "pm", "grant", PKG, `android.permission.${perm}`]);
    } catch {
      /* その端末のバージョンに無い権限は無視する */
    }
  }
  const tmp = join(OUT, "photo-fixture.jpg");
  writeFileSync(tmp, "not-really-a-jpeg");
  const cam = "/sdcard/DCIM/Camera";
  sh(`mkdir -p ${cam}`);
  const put = (name, when) => {
    adb(["push", tmp, `${cam}/${name}`]);
    sh(`touch -d "${when}" "${cam}/${name}"`);
  };
  put("PXL_20261203_101010.jpg", "2026-12-04 10:00:00"); // ファイル名の日時が優先 → 2026/12/2026_12_03_10_10_10.jpg
  put("PXL_20261203_101010999.jpg", "2026-12-04 10:00:01"); // 同じ秒の別の写真 → 末尾に _1
  put("IMG_20250315_090000.jpg", "2025-03-16 09:00:00"); // → 2025/03/2025_03_15_09_00_00.jpg
  put("plain.jpg", "2024-07-09 12:00:00"); // 日時の無い名前は更新日時(端末の現地時刻)→ 2024/07/2024_07_09_12_00_00.jpg
  put(".trashed-1-old.jpg", "2024-01-01 12:00:00"); // ごみ箱の中身は送らない
  put("notes.txt", "2024-01-01 12:00:00"); // 写真ではない

  assert((await invoke("photo_permission", { request: false })) === true, "写真を読む権限が付いていない");
  const dest = `/data/data/${PKG}/files/rh/photos`;
  asApp("mkdir -p files/rh/photos");
  await invoke("photo_settings_set", {
    settings: { enabled: true, remote: "local", path: dest, folders: ["DCIM"], include_videos: false },
  });

  const run = () => js("window.__TAURI__.core.invoke('photo_upload_run', { tzOffsetMinutes: -new Date().getTimezoneOffset() })");
  const first = await run();
  assert(first.uploaded >= 4 && first.failed === 0, `アップロード結果が想定外: ${JSON.stringify(first)}`);
  const listing = (d) => asApp(`ls files/rh/photos/${d} 2>&1`).trim();
  const l1 = listing("2026/12");
  assert(l1.includes("2026_12_03_10_10_10.jpg") && l1.includes("2026_12_03_10_10_10_1.jpg"), `2026/12 の名前が想定と違う: ${l1}`);
  assert(listing("2025/03").includes("2025_03_15_09_00_00.jpg"), `2025/03 の名前が想定と違う: ${listing("2025/03")}`);
  assert(listing("2024/07").includes("2024_07_09_12_00_00.jpg"), `2024/07 の名前が想定と違う: ${listing("2024/07")}`);
  const all = asApp("find files/rh/photos -type f").trim();
  assert(!all.includes("trashed") && !all.includes("notes.txt"), `送らないはずのファイルが送られた: ${all}`);

  const second = await run();
  assert(second.total === 0 && second.uploaded === 0, `2回目に同じ写真を送り直した: ${JSON.stringify(second)}`);
  sh(`rm -f ${cam}/PXL_20261203_101010.jpg ${cam}/PXL_20261203_101010999.jpg ${cam}/IMG_20250315_090000.jpg ${cam}/plain.jpg ${cam}/.trashed-1-old.jpg ${cam}/notes.txt`);
});

await step("アプリが落ちていない", async () => {
  const pid = sh(`pidof ${PKG}`).trim();
  assert(pid, "アプリのプロセスが終了している");
});

// ---- レポート ----
try {
  const log = adb(["logcat", "-d", "-v", "time"], { maxBuffer: 256 * 1024 * 1024 });
  writeFileSync(join(OUT, "logcat.txt"), log);
  const key = log
    .split("\n")
    .filter((l) => /rclone|RustStdoutStderr|AndroidRuntime|FATAL|librclone|DEBUG|tombstone/i.test(l))
    .join("\n");
  writeFileSync(join(OUT, "logcat-key.txt"), key);
} catch (e) {
  console.log("logcat の取得に失敗:", e.message ?? e);
}

const failed = results.filter((r) => !r.ok);
const summary =
  `# Android E2E: ${failed.length === 0 ? "ALL PASSED" : `${failed.length} FAILED`}\n\n` +
  results.map((r) => `- ${r.ok ? "✅" : "❌"} ${r.name}${r.detail ? `\n  - ${r.detail}` : ""}`).join("\n") +
  "\n";
writeFileSync(join(OUT, "summary.md"), summary);
console.log("\n" + summary);
process.exit(failed.length === 0 ? 0 : 1);
