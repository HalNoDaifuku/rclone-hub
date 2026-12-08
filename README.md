# rclonehub

rcloneのCLIをサブプロセスとして呼び出す、Filen Desktop風の左サイドバーGUIです(Rust + Tauri)。

> **rclonehubは非公式プロジェクトです。** rclone本体の作者・プロジェクトとは関係ありません。
> "rclone"は、rcloneの作者であるNick Craig-Wood氏の商標です。

## 特長
- 左サイドバーで「ブラウズ」「同期」「マウント」の3カテゴリを切り替え
- rclone本体はCLIを都度実行する方式(rcデーモンは使わない)
- Windows / macOS / Linux に対応(Tauri)

## 前提条件
- Rust (`rustup`経由でインストール)
- Node.js (npm)
- `rclone`本体がPATHに通っていること(事前に`rclone config`でリモート設定済みであること)
- Tauriのシステム依存関係(OSごと):
  - Windows: WebView2 と Visual Studio Build Tools(「C++によるデスクトップ開発」)
  - macOS: Xcode Command Line Tools
  - Linux: `libwebkit2gtk-4.1-dev`, `build-essential`, `libssl-dev` など
  - 詳細: https://tauri.app/start/prerequisites/

## セットアップ
```bash
npm install
npm run dev     # 開発モードで起動
npm run build   # 本番ビルド(各OS向けバイナリを生成)
```

## 構成
```
rclone-hub/
├── src/                  # フロントエンド(Vanilla JS、バンドラーなし)
│   ├── index.html
│   ├── main.js
│   └── styles.css
└── src-tauri/            # Rustバックエンド
    ├── Cargo.toml
    ├── build.rs
    ├── tauri.conf.json
    └── src/
        ├── main.rs       # エントリポイント、コマンド登録
        └── rclone.rs     # rclone CLI呼び出しロジック
```

## 実装済みの機能(MVP)
- **ブラウズ**: `rclone listremotes` / `rclone lsjson` でリモートとファイル一覧を取得
- **同期**: `rclone sync --use-json-log` を実行し、ログをイベントでリアルタイム表示
- **マウント**: `rclone mount` をバックグラウンド起動し、プロセスを管理してアンマウント可能

## 今後の拡張候補
- 同じコマンドの複数同時実行(ジョブ管理)
- 常時同期(バックグラウンドで継続するsync)
- 進捗のパーセンテージ表示
- リモート追加/編集UI(`rclone config create`のラップ)
- 同期プロファイルの保存・スケジュール実行
