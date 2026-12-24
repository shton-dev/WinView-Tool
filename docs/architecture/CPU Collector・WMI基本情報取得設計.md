# CPU Collector・WMI基本情報取得設計

- 文書ID: WVT-CPU-001
- 版数: 1.0
- 更新日: 2026-12-24
- 状態: 初期実装

## 1. 目的

CPUカテゴリの基本情報をCPUパッケージ単位で取得する。Collectorは要求項目と結果検証を担当し、WMI接続・クエリ・型変換はWindows Platform Providerに閉じ込める。

## 2. 実装範囲

| Item ID | 内容 | 取得元 | 多重度 |
|---|---|---|---|
| cpu_name | CPU名称 | Win32_Processor.Name | Multiple |
| cpu_vendor | ベンダー識別文字列 | Manufacturer | Multiple |
| cpu_vendor_name | Intel/AMD等の表示名 | Manufacturer変換 | Multiple |
| cpu_architecture | CPUアーキテクチャ | Architecture | Multiple |
| cpu_socket | ソケット表記 | SocketDesignation | Multiple |
| cpu_package_count | CPUパッケージ数 | WMI行数 | Single |
| cpu_physical_cores | 物理コア合計 | NumberOfCores合計 | Single |
| cpu_logical_processors | 論理プロセッサ合計 | NumberOfLogicalProcessors合計 | Single |
| cpu_max_clock | 最大クロック | MaxClockSpeed | Multiple |
| cpu_current_clock | 現在クロック | CurrentClockSpeed | Multiple |
| cpu_l2_cache | L2キャッシュ容量 | L2CacheSize | Multiple |
| cpu_l3_cache | L3キャッシュ容量 | L3CacheSize | Multiple |
| cpu_virtualization_supported | 仮想化支援機能 | VMMonitorModeExtensions | Multiple |
| cpu_virtualization_enabled | Firmwareでの仮想化有効状態 | VirtualizationFirmwareEnabled | Multiple |

WMIのクロック値はMHz、L2/L3キャッシュ値はKBとして返されるため、キャッシュはbyteへ変換する。CPUのProcessorIdは機器識別性が高いためクエリ対象に含めない。

## 3. アーキテクチャ

- CpuCollector: cpuカテゴリの項目をcpu_wmiへ要求し、category/item/sourceを検証する。
- CpuWmiProvider: Win32_Processorを明示列挙で問い合わせ、CPUパッケージ単位の結果を返す。
- Provider ID: cpu_wmi
- Collector ID: cpu_collector
- InstanceId: cpu_0、cpu_1等。取得順序に依存するため、将来はProcessor DeviceID等の安定キーを機微情報を含まない形で正規化する設計を検討する。

## 4. 集計規則

cpu_package_countは取得行数、cpu_physical_coresとcpu_logical_processorsは各パッケージの値の合計とする。いずれかのパッケージで必要な値が欠落した場合、誤った部分合計を出さず当該集計値をNotPresentとする。

## 5. エラー処理

WMI接続・クエリ失敗はError/Wmiとして項目ごとに返す。値がNULLの場合はNotPresent。非Windows環境ではWMI非対応を明示する。CPU情報の取得に管理者権限は要求しない。

## 6. 初期版の制約

- Processor Groupを含む論理プロセッサの詳細配置は未実装。
- NUMA、コアごとの性能コア/効率コア区別、SMT詳細は未実装。
- CPUIDによる命令セット（SSE/AVX/AES等）は未実装。
- PDHによるCPU使用率は未実装。CPU使用率は後続工程でサンプリング間隔・キャンセル・タイムアウトを設計する。
- CurrentClockSpeedはWMIの観測値であり、瞬間クロックや全コアの実効クロックを保証しない。
- VirtualizationFirmwareEnabledはFirmware設定の状態であり、OSのHypervisorPresentとは意味が異なる。

## 7. テスト

ベンダー名変換、Architectureコード変換、未対応ItemId拒否、Collectorの要求項目・Provider ID検証を単体テストする。Windows実機では複数ソケット、仮想マシン、仮想化無効、WMI値NULLのケースを追加確認する。
