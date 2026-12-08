// バンドラーを使わないため、Tauriが注入するグローバルAPI(withGlobalTauri)を使う
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

// --- サイドバー切り替え ---
const navItems = document.querySelectorAll(".nav-item");
const views = document.querySelectorAll(".view");
navItems.forEach((btn) => {
  btn.addEventListener("click", () => {
    navItems.forEach((b) => b.classList.remove("active"));
    views.forEach((v) => v.classList.remove("active"));
    btn.classList.add("active");
    document.getElementById(`view-${btn.dataset.view}`).classList.add("active");
  });
});

// --- リモート一覧の読み込み(ブラウズ/マウント両方の<select>に反映) ---
async function loadRemotes() {
  try {
    const remotes = await invoke("list_remotes");
    for (const sel of [document.getElementById("remote-select"), document.getElementById("mount-remote-select")]) {
      sel.innerHTML = "";
      for (const r of remotes) {
        const opt = document.createElement("option");
        opt.value = r;
        opt.textContent = r;
        sel.appendChild(opt);
      }
    }
  } catch (e) {
    console.error("リモート一覧の取得に失敗:", e);
  }
}
loadRemotes();

// --- ブラウズ機能 ---
document.getElementById("btn-list").addEventListener("click", async () => {
  const remote = document.getElementById("remote-select").value;
  const path = document.getElementById("path-input").value;
  const tbody = document.getElementById("file-list");
  tbody.innerHTML = "<tr><td colspan='4'>読み込み中...</td></tr>";
  try {
    const files = await invoke("list_path", { remote, path });
    tbody.innerHTML = "";
    for (const f of files) {
      const tr = document.createElement("tr");
      tr.innerHTML = `
        <td>${f.Name ?? f.name}</td>
        <td>${(f.IsDir ?? f.is_dir) ? "フォルダ" : "ファイル"}</td>
        <td>${(f.IsDir ?? f.is_dir) ? "-" : (f.Size ?? f.size)}</td>
        <td>${f.ModTime ?? f.mod_time ?? ""}</td>`;
      tbody.appendChild(tr);
    }
  } catch (e) {
    tbody.innerHTML = `<tr><td colspan="4">エラー: ${e}</td></tr>`;
  }
});

// --- 同期機能 ---
const syncLog = document.getElementById("sync-log");
listen("sync-progress", (event) => {
  syncLog.textContent += event.payload + "\n";
  syncLog.scrollTop = syncLog.scrollHeight;
});
listen("sync-finished", () => {
  syncLog.textContent += "--- 同期完了 ---\n";
});

document.getElementById("btn-sync").addEventListener("click", async () => {
  const source = document.getElementById("sync-source").value;
  const dest = document.getElementById("sync-dest").value;
  syncLog.textContent = "";
  try {
    await invoke("start_sync", { source, dest });
  } catch (e) {
    syncLog.textContent += `エラー: ${e}\n`;
  }
});

// --- マウント機能 ---
document.getElementById("btn-mount").addEventListener("click", async () => {
  const remote = document.getElementById("mount-remote-select").value;
  const mountPoint = document.getElementById("mount-point").value;
  const status = document.getElementById("mount-status");
  try {
    await invoke("start_mount", { remote, mountPoint });
    status.textContent = `マウントしました: ${remote}: -> ${mountPoint}`;
  } catch (e) {
    status.textContent = `エラー: ${e}`;
  }
});

document.getElementById("btn-unmount").addEventListener("click", async () => {
  const mountPoint = document.getElementById("mount-point").value;
  const status = document.getElementById("mount-status");
  try {
    await invoke("stop_mount", { mountPoint });
    status.textContent = `アンマウントしました: ${mountPoint}`;
  } catch (e) {
    status.textContent = `エラー: ${e}`;
  }
});
