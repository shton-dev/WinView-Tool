# PC情報Collector・メモリ・稼働時間取得設計

- 文書ID: WVT-COL-002
- 版数: 1.0
- 更新日: 2026-12-24
- 状態: 初期実装

## 1. 目的

PC情報Collectorを拡張し、Windows APIを通じて物理メモリ統計とOS稼働時間を読み取り専用で取得する。Windows固有APIはwinview-platform-windowsに閉じ込める。

## 2. 追加項目

| ItemId | 型 | 取得元 | 定義 |
|---|---|---|---|
| os_uptime | Duration | GetTickCount64 | OS起動後の経過ミリ秒 |
| memory_total | Bytes | GlobalMemoryStatusEx | 物理メモリ総量 |
| memory_available | Bytes | GlobalMemoryStatusEx | 現在利用可能な物理メモリ |
| memory_used | Bytes | total - available | 物理メモリ使用量の算出値 |
| memory_load | Float64 | GlobalMemoryStatusEx | Windowsが報告するメモリ負荷率（%） |

## 3. API仕様と注意点

- GlobalMemoryStatusExはMEMORYSTATUSEXを受け取り、物理メモリ総量・利用可能量・負荷率を返す。
- GetTickCount64はシステム起動後のミリ秒を返す。32bit GetTickCountのラップアラウンド問題を避ける。
- memory_usedは総量から利用可能量を引いた派生値。プロセスのWorking Setやコミット量とは異なる。
- memory_loadはWindows APIのdwMemoryLoadをそのまま数値化する。独自計算値と混同しない。
- API失敗時は0を捏造せずUnavailableと理由コードを返す。
- 取得は読み取り専用で、管理者権限を要求しない。

## 4. ProviderとCollector

Providerは要求された項目だけを返す。CollectorはPCカテゴリ、要求項目、Provider IDを検証する。Provider未登録・API未対応・要求外項目を明示的に扱う。

## 5. 非Windows環境

非Windowsの開発環境ではWindows APIを呼ばず、対象項目をUnavailableとして返す。Windows固有コードはcfg(target_os = "windows")で隔離し、CoreとCollectorのテストを他OSでも実行可能にする。

## 6. テスト

- Providerが要求された項目だけを返す
- メモリ値が取得できた場合、total > 0、available <= total、load <= 100を確認
- API失敗時にUnavailableとなる
- Collectorが9項目だけを要求する
- Provider未登録時にpanicせずエラーとなる

## 7. 制約・次工程

この段階ではドライブ一覧・空き容量、OSの正確な製品名/エディション/build、メーカー/モデル/BIOS、ディスプレイ、電源情報は未実装。ドライブはボリュームAPI、OS詳細と機器情報はバージョン互換性を確認したうえでWMI/Registry/Win32 API Providerに分けて追加する。
