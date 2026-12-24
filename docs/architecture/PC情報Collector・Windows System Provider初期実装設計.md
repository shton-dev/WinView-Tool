# PC情報Collector・Windows System Provider初期実装設計

- 文書ID: WVT-COL-001
- 版数: 1.0
- 更新日: 2026-12-24
- 状態: 初期実装

## 1. 目的

PCカテゴリのCollectorを実装し、CollectorとWindows固有Providerを共通契約で接続する。初回は安全かつ依存の少ない基本情報4項目を対象とし、後続でWin32 API、WMI、Registry Providerを段階的に追加する。

## 2. 責務

- PcCollector: PCカテゴリの対象項目を選び、Providerへ要求し、カテゴリ・項目・Sourceの境界を検証する。
- WindowsSystemProvider: OS環境から取得できる基本値を読み取り、CollectedItemへ変換する。
- Core: ID、型、取得状態、Provider/Collector契約を提供する。

CollectorはWindows APIを直接呼ばない。ProviderはUI・CSV出力・セッション管理を知らない。

## 3. 初期対象項目

| ItemId | 型 | 取得方法 |
|---|---|---|
| os_name | String | Windowsプラットフォーム判定 |
| os_architecture | String | Rust標準環境定数 |
| computer_name | String | COMPUTERNAME環境値 |
| system_processor_count | UInt64 | available_parallelism |

環境値が得られない場合は空文字や推定値を返さず、Unavailableとして理由コードを付与する。論理プロセッサ数はOSが現在のプロセスに利用可能と報告する並列度であり、物理コア数や全Processor Groupの厳密な総数とは区別する。

## 4. Provider契約

Provider IDはwindows_system。要求されたItemIdだけを返す。要求外項目、別カテゴリの結果、Source不一致はCollector境界で拒否する。Providerが未登録の場合はCollectorErrorとして返し、panicしない。

## 5. 時刻

CollectedAtはUTC RFC3339形式。システム時刻がUNIX epoch以前の場合は安全な既定値にフォールバックする。将来的に共通Clock抽象を導入してテスト時刻を注入可能にする。

## 6. 権限・安全性

本Providerは読み取り専用で、管理者権限を要求しない。外部通信、レジストリ変更、サービス変更、ユーザー設定変更を行わない。環境変数全件の列挙はせず、必要なCOMPUTERNAMEのみ参照する。

## 7. テスト

- Collectorが要求項目を限定してProviderへ渡す
- Provider未登録時にエラーを返す
- Providerが要求外項目を返した場合に拒否する
- Source/categoryの整合性を検証する
- UTC timestampの形式を検証する
- Providerが要求された値だけを返す

## 8. 次段階

次にWin32 APIを用いたOSバージョン・ビルド、メモリ、起動時刻、ドライブ情報を追加する。WMIによる製造元・モデル・BIOS情報は別Providerとして追加し、取得元と権限・OS条件を項目単位で管理する。
