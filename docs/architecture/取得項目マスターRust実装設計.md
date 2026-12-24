# 取得項目マスターRust実装設計

- 文書ID: WVT-IMPL-003
- 版数: 1.0
- 対象: WinView Tool
- 状態: 初期実装
- 更新日: 2026-12-24

## 1. 目的

全10カテゴリの取得項目定義をRustコードから一元参照できるようにする。画面表示、調査レベル判定、Provider選択、CSV出力ポリシーが同じメタデータを参照し、各Collectorへの項目名や出力条件のハードコードを避ける。

## 2. 実装構成

- `metadata.rs`: DataType、Cardinality、TypedValue、ItemDefinition
- `metadata_registry.rs`: CategoryDefinition、CollectionLevel、Sensitivity、OS互換性、登録・検索API
- `metadata_registry/builtin_categories.rs`: 10カテゴリの表示順と翻訳キー
- `metadata_registry/builtin_items.rs`: 621項目の静的マスター
- `lib.rs`: 公開API

初期版はRust静的定義とする。項目定義を外部ファイルへ移す場合もItemDefinitionとRegistryの公開契約を維持し、読み込み層だけを交換する。

## 3. 項目定義

ItemDefinitionは次を保持する。

- 安定したItemId、CategoryId
- name_key、description_key
- DataType、Cardinality、unit
- sensitivity
- default_enabled、default_export
- collection_level
- provider_candidates

Provider候補は方式選定のメタデータであり、実装済みProviderの存在を意味しない。実Providerの登録・Capability照合はProviderRegistry側で行う。

## 4. 調査レベル

Basic / Standard / Fullは包含関係とする。BasicはBasic項目、StandardはBasic+Standard、Fullは全レベルを対象とする。default_enabled=falseの項目はレベルに関係なく初期取得対象から除外する。カテゴリ単位の上書き設定は後続のSettings層で適用し、Registryの静的定義を書き換えない。

## 5. 機微情報とCSV既定出力

Personal、Sensitive、Secretは既定CSV出力を禁止する。Secretは将来も通常の調査対象に含めず、取得自体を許可する場合は別途セキュリティレビューを必須とする。CSV出力時はRegistryのdefault_exportだけでなく、ユーザー設定と最終出力ポリシーを再評価する。

## 6. OS互換性

OsTargetはWindows 10、Windows 11、Windows Server 2019/2022/2025を表す。OsSupportStatusはVerified、Conditional、Unsupported、Unverified。個別の互換性記録がない組み合わせは必ずUnverifiedとして扱い、Supportedと推定しない。

初期マスターではOSごとの実機検証が未完了のため、全項目を一律Verifiedにはしない。API仕様・OSビルド・必要権限・Server構成の検証後にItemOsSupportを追加する。

## 7. Provider候補とOS対応の分離

Provider候補はWIN/WMI/REG/COM/EVT/SCM/PDH/FS/PNP/WUA/NET/TPM/PRINT/SHELL/CPUID等の取得方式識別子。OS対応状況とは独立して管理する。候補技術が存在しても、そのOSでAPIが使えることや必要権限があることを保証しない。

## 8. Registry検証

起動時に以下を検証する。

1. CategoryIdとItemIdの重複
2. ItemDefinitionが参照するCategoryIdの存在
3. Provider候補が空でないこと
4. Secret/Personal/Sensitiveの既定出力禁止
5. OS互換性レコードが登録済みItemIdを参照すること
6. 同一ItemId・OsTargetの互換性レコード重複禁止

## 9. テスト

- 10カテゴリ・621項目の登録
- 全項目のカテゴリ参照と翻訳キー
- Route項目の登録
- 機微情報の既定出力除外
- Basic/Standard/Fullの絞り込み
- 未検証OSをVerified扱いしない
- 重複・未登録カテゴリ・不正なOS互換性記録の拒否

## 10. 現時点の制約

この段階では取得API、OS別対応表の実測値、実ProviderとのBinding、UI翻訳辞書は未実装。Provider候補は設計情報であり、取得機能完成の表示には使用しない。Windows実機テストとCI成功確認後に正式な互換性を確定する。
