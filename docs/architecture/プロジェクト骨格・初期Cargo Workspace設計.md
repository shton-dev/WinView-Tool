# プロジェクト骨格・初期Cargo Workspace設計

- 文書ID: WVT-DEV-006
- 版数: 1.0
- 状態: 初期骨格作成
- 最終更新: 2026-12-24

## 1. 目的

WinView Toolの初期ソース構造を定義し、Rust Workspace・Tauri 2・Vite・TypeScriptを最小構成で接続する。調査機能はまだ実装せず、各層の依存方向と起動経路を確立する。

## 2. 初期構成

- winview-core: Windows/Tauriに依存しない共通モデル層
- winview-collectors: 10カテゴリの調査処理を配置する層
- winview-platform-windows: Windows固有APIの実装層
- winview-export-csv: CSV出力層
- src-tauri: Tauri起動・Command・アプリ状態
- src: Vite/TypeScript UI

依存方向はFrontend → Tauri Command → Application/Core → Collector → Provider契約 → Windows Platformとする。CoreはTauriやWindows APIを参照しない。

## 3. 初期ファイル

初期コミットではWorkspace定義、各crateのCargo.toml/lib.rs、Tauri設定、最小Command、Vite/TypeScript設定、GitHub ActionsのCI雛形を配置する。Windows APIの取得実装、CSV本体、各カテゴリのCollectorは後続工程で追加する。

## 4. バージョン方針

Cargo.tomlとpackage.jsonは互換系列を指定し、Cargo.lockとpackage-lock.jsonを生成して固定する。初期骨格の作成時点ではロックファイルを捏造しない。Node.js/npmで依存解決を実行した後にpackage-lock.jsonをコミットし、CIをnpm ciへ切り替える。

Rust toolchainはstable channelを使用する初期設定とし、初回WindowsビルドでTauriと依存crateのMSRVを確認後、検証済みバージョンへ固定する。

## 5. 初期Command

app_statusのみを登録し、Tauri IPCがFrontendからRustへ到達することを確認する。調査Commandは入力・出力モデルが実装された後に追加する。

## 6. 初期検証

- cargo fmt --all -- --check
- cargo check --workspace
- cargo test --workspace
- npm run typecheck
- npm run build
- Windows x64でTauri dev/build

この環境からGitHubへファイルを登録しただけでは、Windows SDK・WebView2を用いた実機ビルド成功を意味しない。CI実行結果を確認してからビルド可能と判断する。

## 7. 次工程

依存関係のロックファイル生成、Tauri初回ビルド、Windows CI実行、最小アプリの起動確認を行う。その後、共通モデル・ItemId・CollectionStatusをwinview-coreへ実装する。
