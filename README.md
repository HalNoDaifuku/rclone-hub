# rclonehub

rcloneをGUIで使うためのアプリです。Filen Desktop風の左サイドバーUIで、Windows / macOS / Linux / Android で動きます(Rust + Tauri)。

> **rclonehubは非公式プロジェクトです。** rclone本体の作者・プロジェクトとは関係ありません。
> "rclone"は、rcloneの作者であるNick Craig-Wood氏の商標です。

## 特長
- 左サイドバーで「ブラウズ」「同期」「マウント」を切り替え(スマホでは下部のタブ)
- **同じ同期を何個でも同時に実行**できる(ジョブごとに進捗・ログ・停止ボタン)
- **常時同期**: 同期元のフォルダの変更を検知して、自動で同期し続ける(デスクトップ)
- **保存した同期**: 名前を付けて保存し、ワンクリックで開始。「アプリ起動時に自動開始」も選べる(デスクトップ)
- **同期オプション**: 同期/コピー(削除しない)の切替、ドライラン、速度制限、除外パターン、N分ごとの定期実行(プロファイルごと)
- **履歴**: 同期・転送の結果とエラーを新しい順に保存(デスクトップ)
- **トレイ常駐と通知**: ウィンドウを閉じても動き続け、失敗したらデスクトップ通知(設定でオフ可)
- **ブラウズの操作**: 右クリック/長押しメニュー、コピー・切り取り・貼り付け(リモート間も可)、共有リンク、フォルダサイズ、ショートカット(Ctrl+A/C/X/V、F2、Delete)、ダークテーマ、リモートの使用量表示
- **マウント**: 失敗をきちんと表示、読み取り専用・キャッシュ方式、マウント中の一覧、アプリ終了時に自動でアンマウント
- デスクトップ版はrcloneをコマンドとして都度実行(rcデーモンは使わない)
- Android版はrcloneを `librclone` としてアプリに同梱(rcloneのインストール不要)

## ダウンロード
GitHub Actions の最新の実行結果(Actions タブ → Build → Artifacts)から取得できます。

| 名前 | 内容 |
|---|---|
| `rclonehub-windows` / `rclonehub-windows-portable` | インストーラー / 単体exe(WebView2が必要) |
| `rclonehub-macos` | dmg(Apple Silicon) |
| `rclonehub-linux` | deb / AppImage |
| `rclonehub-android` | APK(arm64、デバッグ署名。提供元不明アプリのインストールを許可して入れる) |

署名していないため、Windows/macOSでは警告が出ることがあります。

## 使い方
### デスクトップ
- `rclone` がPATHにあり、`rclone config` でリモートを設定済みであること
- **ブラウズ**: リモートを選んでフォルダをたどる
- **同期**: 同期元と同期先(`remote:path` または ローカルパス)を入力して開始。
  「同期元の変更を検知して自動で同期し続ける」をオンにすると常時同期になる(同期元がこのパソコンのフォルダのとき)。
  同期先は同期元と同じ内容になる(同期先だけにあるファイルは削除される)ので注意。
- **マウント**: リモートをフォルダとしてマウント(Windowsは WinFsp、macOSは macFUSE が必要)

### Android
1. パソコンで作った `rclone.conf` を、設定タブでファイル選択または貼り付けして取り込む
   (パスワードやトークンが含まれるので取り扱いに注意)
2. ブラウズ・同期が使える。マウントと常時同期はAndroid版では未対応

## 他のアプリとの違い
- rclone-ui / RClone-Manager: 同じコマンドを複数同時に実行できない
- RcloneBrowser: 常時同期がない
- rclone-ui のスマホアプリは、パソコン上のrcloneを遠隔操作する方式。rclonehubのAndroid版は単体で動く

## 開発
```bash
npm install
npm run dev     # 開発モードで起動
npm run build   # 本番ビルド
```
前提: Rust、Node.js、Tauriのシステム依存関係(https://tauri.app/start/prerequisites/ 、Windowsは「C++によるデスクトップ開発」)。
ローカルでビルドしなくても、GitHub Actionsがpushのたびに全OSをビルドします。

### 自動テスト(CI)
- Linux: 実際のrcloneを使った同期ジョブのテスト(同時実行・変更検知・停止)
- Android: エミュレーターでAPKを起動し、設定取り込み・HTTPSリモート・ブラウズ・同期・並列同期を画面操作で確認

## 構成
```
rclone-hub/
├── src/                  # フロントエンド(Vanilla JS、バンドラーなし)
├── src-tauri/src/
│   ├── lib.rs            # エントリポイント、コマンド登録
│   ├── desktop.rs        # デスクトップ: rclone CLI呼び出し、同期ジョブ管理
│   ├── mobile.rs         # モバイル: librclone をロードして呼び出し
│   └── types.rs
├── tools/android-e2e.mjs # Androidエミュレーター上のE2Eテスト
├── tools/build_icons.py  # 画面で使うアイコンだけのフォントを作る(Lucide + Simple Icons)
├── design/app-icon.svg   # アプリのアイコンの元図(`npx tauri icon design/app-icon.svg` で全サイズ生成)
└── .github/workflows/build.yml
```

## 今後の予定
- Windows / macOS でも同期ジョブのテスト
- Androidのリリースビルドと署名、Intel Mac向けビルド
- iOS(署名なしIPA + AltStore/SideStore)
- リモート追加/編集UI、パソコン起動時にアプリを自動起動

## アイコンについて
- 画面のアイコンは [Lucide](https://lucide.dev/)(ISC)、各サービスのロゴは [Simple Icons](https://simpleicons.org/)(CC0)のフォントを、使うものだけに絞って `src/fonts/` に入れています。
- ロゴそのものは各社の商標です。rclonehubは非公式で、各サービスとは関係ありません(`src/fonts/DISCLAIMER-simple-icons.md` 参照)。
- アイコンを足したら `tools/build_icons.py` を再実行します(使い方はファイルの先頭に書いてあります)。
