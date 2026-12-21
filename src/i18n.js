// 表示言語の切り替え(日本語 / English)。
// 画面の文言は日本語で書いてあり、英語のときだけ、DOMに出た日本語をこの辞書で英語に差し替える。
// - 完全一致の辞書(EXACT)と、数字や名前を含む文のための規則(RULES)の二段構え
// - 後から書き換えられた文言も MutationObserver で拾って翻訳する
// - 日本語に戻すときは、保存しておいた元の文言に戻す
// 辞書にない文言は日本語のまま表示される(壊れはしない)。
(function () {
  "use strict";

  var LANG_KEY = "lang";
  var pref = "auto";
  try { pref = localStorage.getItem(LANG_KEY) || "auto"; } catch (e) {}

  function resolve(p) {
    if (p === "ja" || p === "en") return p;
    var n = (navigator.language || "ja").toLowerCase();
    return n.indexOf("ja") === 0 ? "ja" : "en";
  }
  var lang = resolve(pref);

  // ---------- 完全一致の辞書(空白は1つにまとめて照合する) ----------
  var EXACT_SRC = {
    // サイドバー・見出し
    "ブラウズ": "Browse", "同期": "Sync", "共有リンク": "Share links", "履歴": "History",
    "マウント": "Mount", "設定": "Settings",
    "リモートをブラウズ": "Browse remotes", "接続を確認": "Check connections",
    "リモート一覧": "Remotes", "上へ": "Up", "一覧取得": "Reload", "フォルダ": "Folder",
    "貼り付け": "Paste", "アップロード": "Upload", "フォルダを送る": "Upload folder",
    "全体検索": "Search all", "ダウンロード": "Download", "削除": "Delete",
    "選択を解除": "Clear selection", "完了した転送を消去": "Clear finished transfers",
    "右クリック": "Right-click", "長押し": "Long-press",
    "でダウンロード・コピー・移動・名前変更・削除・プレビューができます。ファイルをクリックでプレビュー。":
      " to download, copy, move, rename, delete or preview. Click a file to preview it.",
    "名前": "Name", "種別": "Type", "サイズ": "Size", "更新日時": "Modified",
    "同期(Sync)": "Sync",
    "方式が「同期」のとき、同期先は同期元と同じ内容になります(同期先にだけあるファイルは削除されます)。削除したくないときは「コピー」を選んでください。":
      "In \"Sync\" mode the destination is made identical to the source (files only in the destination are deleted). Choose \"Copy\" if you don't want deletions.",
    "保存した同期": "Saved syncs", "書き出す(コピー)": "Export (copy)", "取り込む…": "Import…",
    "取り込む": "Import", "新しい同期": "New sync", "選択": "Pick", "同期開始": "Start sync",
    "方式": "Mode",
    "同期(同期先を同期元に合わせる。不要なファイルは削除)": "Sync (make the destination match the source; extra files are deleted)",
    "コピー(追加・更新のみ。削除しない)": "Copy (add and update only; never delete)",
    "速度制限": "Speed limit", "定期実行": "Run every", "分ごと(0で無効)": "minutes (0 = off)",
    "ドライラン(実際には変更せず、何が起きるかだけ確認する)": "Dry run (change nothing; just show what would happen)",
    "同期元の変更を検知して自動で同期し続ける(同期元がこのパソコンのフォルダのとき)":
      "Keep syncing automatically when the source changes (when the source is a folder on this computer)",
    "アプリを起動したときに、この同期を自動で開始する(保存したとき有効)":
      "Start this sync automatically when the app launches (takes effect on save)",
    "保存": "Save", "入力をクリア": "Clear form", "終了した同期を消去": "Clear finished syncs",
    "このアプリで作った共有リンクの一覧です(rclone には作成済みリンクを調べる機能がないため、作成時に控えを残しています。他の場所で作ったリンクは表示されません)。":
      "Share links created with this app. (rclone can't look up existing links, so a record is kept when each is created. Links made elsewhere are not shown.)",
    "更新": "Refresh", "履歴を消去": "Clear history",
    "同期・アップロード・ダウンロード・コピーの結果を、新しい順に最大300件まで残します。":
      "Results of syncs, uploads, downloads and copies are kept, newest first, up to 300 entries.",
    "リモートをドライブやフォルダとして使えるようにします。Windows は WinFsp、macOS は macFUSE、Linux は FUSE が必要です。":
      "Use a remote as a drive or folder. Requires WinFsp on Windows, macFUSE on macOS, FUSE on Linux.",
    "キャッシュ": "Cache", "書き込みのみ(おすすめ)": "Writes only (recommended)",
    "すべて(高速・容量を使う)": "Full (fast, uses disk space)", "最小限": "Minimal", "なし": "Off",
    "読み取り専用": "Read-only", "マウント中": "Mounted",
    "表示": "Appearance", "テーマ": "Theme", "言語": "Language",
    "自動(OSの設定に合わせる)": "Auto (follow the OS)", "ライト": "Light", "ダーク": "Dark",
    "自動": "Auto",
    "フォルダの一覧を保存して、次に開くときすぐ表示する(裏で最新を確認して差し替えます)":
      "Remember folder listings and show them instantly next time (the latest is fetched in the background)",
    "キャッシュを消去": "Clear cache", "マウントのキャッシュ": "Mount cache",
    "マウントしたドライブで開いたファイルを、このパソコンに一時的に残して速くします。次にマウントするときから反映されます。":
      "Files opened on a mounted drive are kept temporarily on this computer to speed things up. Applies from the next mount.",
    "最大サイズ": "Max size", "保持期間": "Keep for", "使用量を調べる": "Check usage",
    "マウントのキャッシュを消去": "Clear mount cache",
    "アプリを閉じるとフォルダ一覧のキャッシュは消えます。サムネイルの画像も同じく消去されます。マウントのキャッシュ方式は、マウント画面で選べます。":
      "The folder listing cache is discarded when the app closes, and so are thumbnails. The mount cache mode is chosen on the Mount screen.",
    "常駐と通知": "Background and notifications",
    "ウィンドウを閉じてもタスクトレイに残る(常時同期や定期同期を続けます。終了はトレイのメニューから)":
      "Keep running in the tray when the window is closed (continuous and scheduled syncs keep going; quit from the tray menu)",
    "パソコンにログインしたときに rclonehub を自動で起動する(トレイに隠れて始まります)":
      "Launch rclonehub automatically when you log in (starts hidden in the tray)",
    "同時に転送するファイル数": "Files transferred at once",
    "(0 = 標準の4。増やすと小さなファイルが速くなります)": "(0 = default of 4. Raising it speeds up many small files)",
    "全体の速度制限": "Global speed limit", "(プロファイルごとの設定が優先されます)": "(per-profile settings take priority)",
    "同期や転送が失敗したときにデスクトップ通知を出す": "Show a desktop notification when a sync or transfer fails",
    "rclone の実行ファイルの場所です。空欄なら、PATH などから自動で探します。":
      "Location of the rclone executable. If empty, it is looked up from PATH and similar.",
    "参照": "Browse", "保存して確認": "Save and verify",
    "パソコンで作った": "Import the ", "を取り込みます。 ファイルを選ぶか、中身を貼り付けてください。 設定にはパスワードやトークンが含まれるので、取り扱いに注意してください。":
      " you made on your computer. Pick the file or paste its contents. It contains passwords and tokens, so handle it with care.",
    "フォルダを選択": "Choose a folder", "キャンセル": "Cancel", "ここを選択": "Choose this folder",
    "有効期限": "Expires", "なし(サービスの既定)": "None (service default)", "1時間": "1 hour",
    "1日": "1 day", "7日": "7 days", "30日": "30 days", "指定する…": "Custom…",
    "リンクを新しく作る代わりに、既存のリンクを無効にする": "Disable the existing link instead of creating a new one",
    "有効期限や無効化に対応していないサービスもあります(その場合はエラーが表示されます)。パスワード付きなどのサービス固有の設定は、各サービスの画面で行ってください。":
      "Some services don't support expiry or disabling links (an error is shown then). Service-specific options such as passwords must be set in that service itself.",
    "コピー": "Copy", "作成": "Create", "閉じる": "Close", "検索": "Search",

    // 属性(title / placeholder)
    "リモートの一覧に戻る": "Back to the remote list", "現在のフルパス": "Current full path",
    "一つ上のフォルダへ": "Up one folder", "再読み込み": "Reload", "新しいフォルダを作る": "Create a new folder",
    "ファイルをアップロード": "Upload files", "フォルダをアップロード": "Upload a folder",
    "パス(空欄でルート)": "Path (empty = root)", "名前で絞り込み": "Filter by name",
    "ギャラリー表示(写真・画像向け)": "Gallery view (for photos and images)",
    "画像のサムネイルを表示": "Show image thumbnails", "このフォルダの下をすべて検索": "Search everything under this folder",
    "すべて選択": "Select all", "書き出した内容をここに貼り付けてください": "Paste the exported content here",
    "名前(保存するときに使います)": "Name (used when saving)",
    "同期元 (例: remote:path または /local/path)": "Source (e.g. remote:path or /local/path)",
    "フォルダを選ぶ": "Choose a folder",
    "同期先 (例: remote:path または /local/path)": "Destination (e.g. remote:path or /local/path)",
    "例: 2M(空欄で無制限)": "e.g. 2M (empty = unlimited)",
    "除外するファイル(1行に1つ。例: *.tmp / node_modules/** / .git/**)": "Files to exclude (one per line, e.g. *.tmp / node_modules/** / .git/**)",
    "マウント先(例: X: / /mnt/cloud / 空のフォルダ)": "Mount point (e.g. X: / /mnt/cloud / an empty folder)",
    "保存先(空欄で標準の場所)": "Location (empty = default)",
    "例: 10G(空欄で無制限)": "e.g. 10G (empty = unlimited)",
    "例: 7d(空欄で標準の1時間)": "e.g. 7d (empty = default of 1 hour)",
    "例: 5M(空欄で無制限)": "e.g. 5M (empty = unlimited)",
    "空欄で自動検出(例: C:\\tools\\rclone.exe)": "Empty = auto-detect (e.g. C:\\tools\\rclone.exe)",
    "例: 12h / 2w / 1h30m": "e.g. 12h / 2w / 1h30m",
    "ファイル名の一部(例: report)": "Part of a file name (e.g. report)",
    "前へ(←)": "Previous (←)", "次へ(→)": "Next (→)",

    // JS: 一般
    "接続OK": "Connected", "接続できません": "Unreachable", "確認中...": "Checking...",
    "(空です)": "(empty)", "(該当するファイルがありません)": "(no matching files)",
    "ファイル": "File", "読み込み中...": "Loading...",
    "リモートがありません。rclone の設定を確認してください。": "No remotes found. Check your rclone configuration.",
    "フォルダは中身ごと削除されます。元に戻せません。": "Folders are deleted with their contents. This cannot be undone.",
    "ここに貼り付け": "Paste here", "開く": "Open", "プレビュー": "Preview", "切り取り": "Cut",
    "このフォルダに貼り付け": "Paste into this folder", "パスをコピー": "Copy path",
    "共有リンクを作る…": "Create share link…", "サイズを計算": "Calculate size", "名前変更": "Rename",
    "名前を変更": "Rename", "削除しますか?": "Delete?", "名前に / は使えません": "A name cannot contain /",
    "新しいフォルダ": "New folder", "フォルダ作成": "Create folder", "移動": "Move",
    "ダウンロード中...": "Downloading...", "アップロードするファイルを選択": "Choose files to upload",
    "アップロードするフォルダを選択": "Choose a folder to upload", "場所を選んでください": "Choose a location",
    "このパソコン(フォルダ選択ダイアログ)": "This computer (folder picker)",
    "(フォルダがありません)": "(no folders)",
    "同期中": "Syncing", "変更を監視中": "Watching for changes",
    "変更を監視中(前回の同期でエラー)": "Watching for changes (last sync had errors)",
    "同期完了": "Sync complete", "失敗": "Failed", "停止しました": "Stopped", "停止": "Stop",
    "成功": "Succeeded", "(変更検知)": " (watching)",
    "同期元と同期先を入力してください。": "Enter a source and a destination.",
    "保存した設定だけを消します。同期済みのファイルは消えません。": "Only the saved settings are removed. Files already synced are kept.",
    "まだありません。下のフォームに入力して「保存」すると、ここに並びます。": "Nothing yet. Fill in the form below and press Save to list it here.",
    "変更検知": "Watch for changes", "起動時に自動開始": "Start at launch", "コピー(削除しない)": "Copy (no deletion)",
    "ドライラン": "Dry run", "開始": "Start", "編集": "Edit", "下へ": "Down", "複製": "Duplicate",
    "複製しました(変更検知と自動開始はオフになっています)": "Duplicated (watching and auto-start are turned off)",
    "マウント中のものはありません。": "Nothing is mounted.", "アンマウント": "Unmount", "マウント中...": "Mounting...",
    "rclone.conf の内容が空です。": "The rclone.conf content is empty.",
    "rclone が見つかりません。インストールするか、設定で rclone.exe の場所を指定してください。":
      "rclone was not found. Install it, or set the location of rclone.exe in Settings.",
    "設定を開く": "Open settings",
    "速度制限は「5M」「500K」のように数字+単位(B/K/M/G)で入力してください": "Enter the speed limit as a number plus unit (B/K/M/G), e.g. 5M or 500K",
    "(消去しました)": " (cleared)",
    "最大サイズは「10G」「500M」のように数字+単位で入力してください": "Enter the max size as a number plus unit, e.g. 10G or 500M",
    "保持期間は「1h」「7d」「1h30m」のように数字+単位で入力してください": "Enter the retention as a number plus unit, e.g. 1h, 7d or 1h30m",
    "保存しました(次のマウントから反映されます)": "Saved (applies from the next mount)",
    "調べています...": "Checking...",
    "マウントのキャッシュを消去しますか?": "Clear the mount cache?",
    "開いたファイルの一時的な保存分だけが消えます(クラウド上のファイルは消えません)。マウント中は消せません。":
      "Only temporary copies of opened files are removed (files in the cloud are kept). It can't be cleared while mounted.",
    "消去": "Clear", "rclone の実行ファイルを選択": "Choose the rclone executable",
    "最初に rclone.conf を取り込んでください。": "Import rclone.conf first.",
    "まだ履歴はありません。": "No history yet.", "履歴を消去しますか?": "Clear history?",
    "実行結果の記録だけが消えます。": "Only the records of results are removed.",
    "この動画は再生できません(形式が未対応かもしれません)。ダウンロードしてください": "This video can't be played (the format may be unsupported). Please download it.",
    "検索中...": "Searching...", "見つかりませんでした": "Nothing found",
    "まだ共有リンクはありません。ファイルを右クリック →「共有リンクを作る…」で作れます。": "No share links yet. Right-click a file → \"Create share link…\".",
    "期限切れ": "Expired", "期限なし": "No expiry", "リンクを無効にしますか?": "Disable this link?",
    "無効にする": "Disable", "リンクを無効にする": "Disable link", "一覧から消す": "Remove from list",
    "リンク自体は無効になりません": "The link itself stays active", "コピーしました": "Copied",
    "無効にしました": "Disabled", "リンクを無効にしました": "Link disabled", "無効にしています...": "Disabling...",
    "作成中...": "Creating...", "作成して": "Create", "無効": "Disable",
    "\n…(長いので途中までです)": "\n… (truncated)"
  };

  var EXACT = {};
  function norm(s) { return s.replace(/\s+/g, " ").trim(); }
  Object.keys(EXACT_SRC).forEach(function (k) { EXACT[norm(k)] = EXACT_SRC[k]; });

  // ---------- 規則(数字・名前を含む文) ----------
  // [正規表現, 置換関数]。match 全体が日本語の文のときだけ当てる。
  function R(re, fn) { return [re, fn]; }
  var tr; // translate への前方参照
  var RULES = [
    R(/^(\d+) 件選択中$/, function (m) { return m[1] + " selected"; }),
    R(/^(\d+) 件を削除しますか\?$/, function (m) { return "Delete " + m[1] + " items?"; }),
    R(/^(\d+) 件を削除できませんでした$/, function (m) { return m[1] + " items could not be deleted"; }),
    R(/^(\d+) 件$/, function (m) { return m[1] + " items"; }),
    R(/^使用 (.+)$/, function (m) { return "Used " + m[1]; }),
    R(/^容量 (.+)$/, function (m) { return "Capacity " + m[1]; }),
    R(/^(.+) バイト$/, function (m) { return m[1] + " bytes"; }),
    R(/^リモート一覧の取得に失敗しました: (.*)$/, function (m) { return "Failed to load the remote list: " + m[1]; }),
    R(/^エラー: (.*)$/, function (m) { return "Error: " + m[1]; }),
    R(/^保存済みの一覧を表示中\((\d+)秒前\)。最新を確認しています\.\.\.$/, function (m) { return "Showing a saved listing (" + m[1] + "s ago). Checking for the latest..."; }),
    R(/^最新を取得できませんでした\(保存済みの一覧を表示中\): (.*)$/, function (m) { return "Couldn't fetch the latest (showing the saved listing): " + m[1]; }),
    R(/^パスをコピーしました: (.*)$/, function (m) { return "Path copied: " + m[1]; }),
    R(/^パス: (.*)$/, function (m) { return "Path: " + m[1]; }),
    R(/^(\d+) 件を(切り取り|コピー)しました。貼り付け先のフォルダを開いて「貼り付け」を押してください$/, function (m) {
      return (m[2] === "コピー" ? "Copied " : "Cut ") + m[1] + " items. Open the destination folder and press Paste";
    }),
    R(/^(\d+) 件を(移動|コピー)して貼り付け$/, function (m) { return (m[2] === "コピー" ? "Paste (copy " : "Paste (move ") + m[1] + " items)"; }),
    R(/^作成してコピーしました(?:\(有効期限 (.+)\))?。「共有リンク」画面で一覧できます$/, function (m) {
      return "Created and copied" + (m[1] ? " (expires " + m[1] + ")" : "") + ". See all links on the Share links screen";
    }),
    R(/^できませんでした\(このサービスは非対応かもしれません\): (.*)$/, function (m) { return "Failed (this service may not support it): " + m[1]; }),
    R(/^「(.+)」のサイズを計算中\.\.\.$/, function (m) { return "Calculating the size of \"" + m[1] + "\"..."; }),
    R(/^「(.+)」: (.+)\((\d+) ファイル\)$/, function (m) { return "\"" + m[1] + "\": " + m[2] + " (" + m[3] + " files)"; }),
    R(/^サイズを計算できませんでした: (.*)$/, function (m) { return "Couldn't calculate the size: " + m[1]; }),
    R(/^フォルダ「(.+)」を中身ごと削除します。元に戻せません。$/, function (m) { return "Delete the folder \"" + m[1] + "\" with its contents. This cannot be undone."; }),
    R(/^「(.+)」を削除します。元に戻せません。$/, function (m) { return "Delete \"" + m[1] + "\". This cannot be undone."; }),
    R(/^ダウンロードを開始できません: (.*)$/, function (m) { return "Can't start the download: " + m[1]; }),
    R(/^アップロードを開始できません: (.*)$/, function (m) { return "Can't start the upload: " + m[1]; }),
    R(/^(.+) を共有しました$/, function (m) { return "Shared " + m[1]; }),
    R(/^(.+) を保存しました$/, function (m) { return "Saved " + m[1]; }),
    R(/^ダウンロードに失敗しました: (.*)$/, function (m) { return "Download failed: " + m[1]; }),
    R(/^アップロード中 \((\d+)\/(\d+)\) (.*)$/, function (m) { return "Uploading (" + m[1] + "/" + m[2] + ") " + m[3]; }),
    R(/^(\d+) 件を(.+)$/, null),
    R(/^停止できませんでした: (.*)$/, function (m) { return "Couldn't stop: " + m[1]; }),
    R(/^(#\d+ .*?)\(変更検知\)$/, function (m) { return m[1] + " (watching)"; }),
    R(/^「(.+)」を開始できません: (.*)$/, function (m) { return "Can't start \"" + m[1] + "\": " + m[2]; }),
    R(/^「(.+)」を編集$/, function (m) { return "Edit \"" + m[1] + "\""; }),
    R(/^「(.+)」を削除しますか\?$/, function (m) { return "Delete \"" + m[1] + "\"?"; }),
    R(/^前回: (.+) (\d{4}\/.*|\d.*)$/, function (m) { return "Last: " + tr(m[1]) + " " + m[2]; }),
    R(/^(\d+)分ごと$/, function (m) { return "Every " + m[1] + " min"; }),
    R(/^速度制限 (.+)$/, function (m) { return "Limit " + m[1]; }),
    R(/^除外 (\d+) 件$/, function (m) { return m[1] + " excluded"; }),
    R(/^(.+) \(コピー\)$/, function (m) { return m[1] + " (copy)"; }),
    R(/^(\d+) 件をクリップボードにコピーしました。別のパソコンで「取り込む」に貼り付けてください$/, function (m) {
      return "Copied " + m[1] + " profiles to the clipboard. Paste them into Import on another computer";
    }),
    R(/^(\d+) 件を取り込みました(?:。取り込めなかったもの: (.*))?$/, function (m) {
      return "Imported " + m[1] + (m[2] ? ". Skipped: " + m[2] : "");
    }),
    R(/^「(.+)」を保存しました。$/, function (m) { return "Saved \"" + m[1] + "\"."; }),
    R(/^保存できません: (.*)$/, function (m) { return "Can't save: " + m[1]; }),
    R(/^アンマウントしました: (.*)$/, function (m) { return "Unmounted: " + m[1]; }),
    R(/^マウントしました: (.*)$/, function (m) { return "Mounted: " + m[1]; }),
    R(/^設定できません: (.*)$/, function (m) { return "Can't apply: " + m[1]; }),
    R(/^全体の速度制限を (.+) にしました$/, function (m) { return "Global speed limit set to " + m[1]; }),
    R(/^全体の速度制限を解除しました$/, function () { return "Global speed limit removed"; }),
    R(/^保存中の一覧: (\d+) フォルダ分$/, function (m) { return "Saved listings: " + m[1] + " folders"; }),
    R(/^使用中: (.*)$/, function (m) { return "In use: " + m[1]; }),
    R(/^調べられません: (.*)$/, function (m) { return "Couldn't check: " + m[1]; }),
    R(/^消去しました\((.*)\)$/, function (m) { return "Cleared (" + m[1] + ")"; }),
    R(/^保存しました。(.+) を使います。$/, function (m) { return "Saved. Using " + m[1] + "."; }),
    R(/^保存しましたが、rclone を起動できません: (.*)$/, function (m) { return "Saved, but rclone can't be started: " + m[1]; }),
    R(/^読み込めません: (.*)$/, function (m) { return "Can't load: " + m[1]; }),
    R(/^(.+)\((\d+)秒\)$/, function (m) { return m[1] + " (" + m[2] + "s)"; }),
    R(/^大きすぎるのでプレビューできません\((.+)\)。ダウンロードしてください$/, function (m) { return "Too large to preview (" + m[1] + "). Please download it."; }),
    R(/^「(.+)」を読み込み中\.\.\.$/, function (m) { return "Loading \"" + m[1] + "\"..."; }),
    R(/^プレビューできません: (.*)$/, function (m) { return "Can't preview: " + m[1]; }),
    R(/^検索場所: (.*)$/, function (m) { return "Searching in: " + m[1]; }),
    R(/^(\d+) 件(?:\(多いので300件で打ち切り\))?$/, function (m, s) { return m[1] + " results" + (/打ち切り/.test(s) ? " (stopped at 300)" : ""); }),
    R(/^検索できません: (.*)$/, function (m) { return "Search failed: " + m[1]; }),
    R(/^期限 (.*)$/, function (m) { return "Expires " + m[1]; }),
    R(/^作成 (.*)$/, function (m) { return "Created " + m[1]; }),
    R(/^(.+)\n このURLでは開けなくなります。$/, null),
    R(/^無効にできませんでした: (.*)$/, function (m) { return "Couldn't disable: " + m[1]; }),
    R(/^(.+)\nこのURLでは開けなくなります。$/, function (m) { return m[1] + "\nThis URL will stop working."; }),
    // 汎用の規則は、個別の規則に当たらなかった文だけに使うので最後に置く
    R(/^(.+)に失敗しました: (.*)$/, function (m) { return tr(m[1]) + " failed: " + m[2]; }),
    R(/^(.+)しました$/, function (m) {
      var t = tr(m[1]);
      return t === m[1] ? null : t + " done";
    }),
    R(/^(.+): (.+)$/, function (m) {
      if (!/[ぁ-んァ-ン一-龥]/.test(m[1])) return null;
      var a = tr(m[1]);
      return a === m[1] ? null : a + ": " + tr(m[2]);
    })
  ];
  // 「(\d+) 件を…」「…\n…」のような未使用の穴は null 関数なので無視される

  function translateOne(s) {
    var lead = s.match(/^\s*/)[0];
    var trail = s.match(/\s*$/)[0];
    var core = s.slice(lead.length, s.length - trail.length);
    if (!core) return s;
    var key = norm(core);
    if (Object.prototype.hasOwnProperty.call(EXACT, key)) return lead + EXACT[key] + trail;
    for (var i = 0; i < RULES.length; i++) {
      var fn = RULES[i][1];
      if (!fn) continue;
      var m = core.match(RULES[i][0]);
      if (m) {
        var out = fn(m, core);
        if (out != null) return lead + out + trail;
      }
    }
    return s;
  }
  tr = translateOne;

  function translate(s) {
    if (!/[ぁ-んァ-ン一-龥]/.test(s)) return s;
    var r = translateOne(s);
    if (r !== s) return r;
    // 複数行は1行ずつ
    if (s.indexOf("\n") >= 0 && s.trim().indexOf("\n") >= 0) {
      return s.split("\n").map(translateOne).join("\n");
    }
    return s;
  }

  // ---------- DOM への適用 ----------
  var ATTRS = ["title", "placeholder", "aria-label", "alt"];
  var textOrig = new WeakMap(); // Text -> 元の日本語
  var textSet = new WeakMap(); // Text -> 最後に自分が書いた英語
  var attrOrig = new WeakMap(); // Element -> { attr: 元の日本語 }
  var attrSet = new WeakMap(); // Element -> { attr: 最後に自分が書いた英語 }
  var busy = false;

  function skip(node) {
    var p = node.parentNode;
    return !p || p.nodeName === "SCRIPT" || p.nodeName === "STYLE" || p.nodeName === "TEXTAREA";
  }

  function applyText(node) {
    if (skip(node)) return;
    var cur = node.data;
    var set = textSet.get(node);
    if (set !== undefined && cur === set) return; // 自分が書いたまま
    if (lang === "en") {
      var out = translate(cur);
      if (out !== cur) {
        textOrig.set(node, cur);
        textSet.set(node, out);
        node.data = out;
      } else {
        textOrig.delete(node);
        textSet.delete(node);
      }
    } else {
      textOrig.delete(node);
      textSet.delete(node);
    }
  }

  function applyAttrs(el) {
    for (var i = 0; i < ATTRS.length; i++) {
      var a = ATTRS[i];
      if (!el.hasAttribute || !el.hasAttribute(a)) continue;
      var cur = el.getAttribute(a);
      var sets = attrSet.get(el);
      if (sets && sets[a] !== undefined && sets[a] === cur) continue;
      if (lang === "en") {
        var out = translate(cur);
        if (out !== cur) {
          var o = attrOrig.get(el) || {};
          var s = attrSet.get(el) || {};
          o[a] = cur; s[a] = out;
          attrOrig.set(el, o); attrSet.set(el, s);
          el.setAttribute(a, out);
        }
      } else if (sets) {
        delete sets[a];
      }
    }
  }

  function walk(root) {
    if (root.nodeType === 3) return applyText(root);
    if (root.nodeType !== 1) return;
    applyAttrs(root);
    for (var c = root.firstChild; c; c = c.nextSibling) walk(c);
  }

  function restore(root) {
    if (root.nodeType === 3) {
      var o = textOrig.get(root);
      if (o !== undefined && root.data === textSet.get(root)) root.data = o;
      textOrig.delete(root); textSet.delete(root);
      return;
    }
    if (root.nodeType !== 1) return;
    var ao = attrOrig.get(root), as = attrSet.get(root);
    if (ao && as) {
      Object.keys(ao).forEach(function (a) {
        if (root.getAttribute(a) === as[a]) root.setAttribute(a, ao[a]);
      });
      attrOrig.delete(root); attrSet.delete(root);
    }
    for (var c = root.firstChild; c; c = c.nextSibling) restore(c);
  }

  var observer = null;
  function onMutations(list) {
    if (lang !== "en" || busy) return;
    busy = true;
    try {
      for (var i = 0; i < list.length; i++) {
        var r = list[i];
        if (r.type === "characterData") applyText(r.target);
        else if (r.type === "attributes") applyAttrs(r.target);
        else for (var j = 0; j < r.addedNodes.length; j++) walk(r.addedNodes[j]);
      }
    } finally {
      busy = false;
      if (observer) observer.takeRecords(); // 自分の書き換えは無視する
    }
  }

  function start() {
    document.documentElement.lang = lang;
    if (lang !== "en") return;
    document.title = "rclonehub";
    busy = true;
    walk(document.body);
    busy = false;
    observer = new MutationObserver(onMutations);
    observer.observe(document.body, {
      subtree: true, childList: true, characterData: true,
      attributes: true, attributeFilter: ATTRS
    });
  }

  // 公開API
  window.__i18n = {
    lang: function () { return lang; },
    pref: function () { return pref; },
    locale: function () { return lang === "en" ? "en-US" : "ja-JP"; },
    t: translate,
    set: function (p) {
      pref = p;
      try { localStorage.setItem(LANG_KEY, p); } catch (e) {}
      location.reload(); // 日付の書式なども含めて確実に切り替えるため再読み込みする
    }
  };
  window.t = translate;

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", start);
  else start();
})();
