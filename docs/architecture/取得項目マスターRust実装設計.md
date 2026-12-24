# 取得項目マスター Rust実装設計

- 文書ID: WVT-DATA-003
- 版数: 1.0
- 状態: 初期実装
- 最終更新: 2026-12-24

## 1. 目的

全カテゴリ取得項目マスターをRustの型付きメタデータへ変換し、Collector・UI・CSV Exportが同一の定義を参照する。項目名や型を取得処理へ直接埋め込まず、変更箇所をマスターへ集約する。

## 2. 実装規模

元の「全カテゴリ取得項目マスター.md」から10カテゴリ・621項目を登録する。カテゴリ別件数はPC 62、CPU 56、Network 95、Appli 72、Printer 30、Device 30、WMI 17、Update 73、Task 92、Security 94。

## 3. 型定義

- CategoryDefinition: ID、名称キー、説明キー、表示順
- ItemDefinition: ID、CategoryId、名称キー、説明キー、DataType、Cardinality、Unit、Sensitivity、既定有効、既定CSV出力、CollectionLevel、Provider候補
- CollectionLevel: Basic / Standard / Full
- Sensitivity: Public / SystemInfo / Personal / Sensitive / Secret

初期既定有効はBasic/Standard項目をtrue、Full項目をfalseとする。これはStandard調査を初期値とする方針に基づく。カテゴリ別設定で変更できるよう、項目定義自体は不変の初期値として扱う。

## 4. 機微情報ポリシー

Personal / Sensitive / Secretは既定CSV出力を禁止する。Secretは取得禁止項目として扱い、将来の登録時にも明示的に拒否する。ユーザーが明示的に出力対象を選択する機能を追加する場合も、Secretは対象外とする。

## 5. Provider候補

マスターに記載されたProvider略号を候補配列として保持する。これは取得実装の確定を意味しない。OS/Build/Edition対応、必要権限、優先順位、タイムアウト、件数上限、InstanceId生成規則は別のCapability/Binding定義で管理する。

## 6. Registry検証

起動時またはテスト時に以下を検証する。
- CategoryIdとItemIdの重複
- 未登録CategoryIdへのItem参照
- Secretの既定CSV出力
- Personal/Sensitiveの既定CSV出力
- Provider候補の空欄
- 全10カテゴリと621項目の登録件数

## 7. 変更容易性

初期版はRust静的定義とし、動的プラグインや外部メタデータ読み込みは導入しない。カテゴリ・項目の追加は定義ファイルの追加で行い、Registryが整合性を検証する。CSV列順や翻訳文はItemDefinitionとは別管理とする。

## 8. 既知の制約

元マスターの型・単位・多重度・Provider候補は設計候補であり、Windows実機検証済みではない。Provider略号は候補として保持し、Windows APIの呼び出しコードやOS互換性を自動的に保証しない。型・単位の見直しは元マスターとRust定義の両方を更新し、テストで差分を検出する。

## 9. 次工程

Provider BindingとOS Capability定義を追加し、各項目がどのProviderでどのWindowsバージョンから取得可能かを表現する。その後、Collector実装へ接続する。
