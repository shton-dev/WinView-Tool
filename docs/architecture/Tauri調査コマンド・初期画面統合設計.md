# Tauri調査コマンド・初期画面統合設計

- 文書ID: WVT-APP-001
- 版数: 1.0
- 更新日: 2026-12-24
- 状態: 初期実装

## 1. 目的

PC情報・CPUのCollectorとProviderをTauriコマンドに接続し、画面からローカル調査を実行して結果を表示できる初期動作経路を作る。

## 2. 処理経路

1. FrontendがcategoryIdを指定してcollect_categoryを呼び出す。
2. Tauri commandはspawn_blockingへ同期WMI/Windows API処理を委譲する。
3. ProviderRegistryへWindowsSystemProvider、WmiHardwareProvider、CpuWmiProviderを登録する。
4. categoryIdに応じてPcCollectorまたはCpuCollectorを実行する。
5. builtin_registryのItemDefinitionを使い、CollectionSession.replace_categoryで全結果を検証する。
6. 検証済みCollectedItemのみをFrontendへ返す。

## 3. 調査レベル

FrontendはBasic / Standard / Fullを選択でき、初期値はStandardとする。Applicationはbuiltin_registryの項目メタデータを参照し、選択レベル以下の項目をCollectorへ渡す。Personal / Sensitive / Secretの項目はこのレベル指定だけでは自動取得せず、別途明示的な同意・選択設計が必要となる。

- Basic: 基本情報
- Standard: 通常のSE調査向け。初期値。
- Full: SystemInfo等の詳細項目を追加する。機微情報は自動取得しない。

## 4. 公開コマンド

- app_status: 初期化状態を返す。
- collect_category(category_id): pcまたはcpuの調査を実行し、検証済み結果を返す。
- 未対応カテゴリは明示的なエラーとする。

## 5. スレッド・応答

WMIおよびWindows API処理は同期処理であるため、Tauriのblocking workerへ委譲しUIスレッドを占有しない。調査は要求時のみ実行し、タブ切替では自動再取得しない。結果はフロントエンドのメモリ上に表示し、永続保存はしない。

## 6. モデル検証規則の補足

Multiple項目でも、対象インスタンス自体が存在しない・問い合わせに失敗した場合はInstanceIdを持たないNotPresent/Error行を許容する。一方、実際の値を持つMultiple項目には必ずInstanceIdを要求する。これにより、存在しないモニターやバッテリーを架空のインスタンスとして表現せず、実データの識別性は維持する。

## 7. 初期画面

- PC情報とCPUのカテゴリタブ
- 調査開始ボタン
- 結果件数・成功件数
- 項目名、InstanceId、値、Status、Sourceの表
- 失敗時のエラー表示
- ライト／ダーク表示

## 8. セキュリティ

調査コマンドは読み取り専用。外部通信、設定変更、サービス操作、タスク実行は行わない。画面への値出力はDOMのtextContentを使い、収集値をHTMLとして解釈させない。管理者権限は要求しない。

## 9. 制約・次工程

現時点で画面から実行できるのはPC情報とCPUのみ。他カテゴリはCollector実装・Provider登録後に順次公開する。CSV保存は別工程で実装し、取得済みデータを再取得せずにエクスポートする。
