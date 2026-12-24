# PC情報Collector・ディスプレイ／GPU／電源／起動方式調査設計

- 文書ID: WVT-COL-006
- 版数: 1.0
- 更新日: 2026-12-24
- 状態: 初期実装

## 1. 目的
PC情報カテゴリの表示デバイス、グラフィックス、電源、バッテリー、ファームウェア起動方式、ハイパーバイザー情報を読み取り専用で収集する。既存のWindows API ProviderとWMI Providerの分担を維持し、Collectorから取得APIを直接呼ばない。

## 2. 取得方式と責務

| 領域 | Provider | 取得方式 |
|---|---|---|
| 電源接続状態 | windows_system | GetSystemPowerStatus |
| バッテリー搭載有無 | windows_system | SYSTEM_POWER_STATUS |
| BIOS/UEFI起動方式 | windows_system | PEFirmwareTypeレジストリ値 |
| メーカー・モデル・Hypervisor | wmi_hardware | Win32_ComputerSystem |
| GPU名・ベンダー・ドライバー | wmi_hardware | Win32_VideoController |
| モニター名・解像度 | wmi_hardware | Win32_DesktopMonitor |
| バッテリー状態・容量情報 | wmi_hardware | Win32_Battery |

## 3. 取得項目

- power_source: ac / battery。ACLineStatusが不明の場合は未取得。
- battery_present: BatteryFlagから搭載有無を判定。不明値255は未取得。
- system_boot_mode: PEFirmwareType=1をBIOS、2をUEFIとして扱う。
- system_hypervisor: Win32_ComputerSystem.HypervisorPresent。
- gpu_name / gpu_vendor / gpu_driver_version: GPUごとにgpu_0等のInstanceIdを付与。
- display_name / display_resolution: Win32_DesktopMonitorの各行をmonitor_0等で識別。
- display_refresh_rate / display_adapter: Win32_VideoControllerのアダプター単位でgpu_0等を識別。
- battery_status / battery_percent / battery_full_capacity / battery_design_capacity: Win32_Batteryの各行をbattery_0等で識別。

GPUのAdapterRAMは32bit制約があり大容量GPUで誤った値になり得るため初期版では採用しない。バッテリー容量値はWMIが返すmWh値としてUInt64で保持し、Bytesとして扱わない。

## 4. 表示情報の解釈上の制約

Win32_DesktopMonitorは物理モニターの完全な列挙・接続方式・プライマリ判定を保証しない。Win32_VideoControllerのCurrentRefreshRateはビデオコントローラーの現在値であり、個々の物理モニターの詳細モードを保証しない。したがって display_connection、display_primary、display_orientationは今回の実装対象外とし、取得したように見せかけない。将来は QueryDisplayConfig を使う専用DisplayConfigProviderへ交換できる設計とする。

## 5. バッテリーの扱い

デスクトップPCなどバッテリーが存在しない機器ではbattery_present=falseを返す。WMIクエリ失敗と、バッテリー行が存在しない状態は区別する。容量値はmWhであり、共通メタデータもUInt64/mWhとする。充放電サイクル数はWin32_Batteryの標準プロパティとして安定取得できないため初期版では未実装。

## 6. セキュリティ・権限

すべて読み取り専用。GPUドライバー更新、ディスプレイ設定変更、電源プラン変更、BIOS設定変更、バッテリー制御は行わない。管理者権限を要求しない。シリアル番号、PNPDeviceID、UUIDなど識別性の高い値は今回問い合わせない。

## 7. エラーと複数インスタンス

WMIクエリは領域別に実行し、一つのクラスの失敗で他領域を中断しない。複数GPU、モニター、バッテリーはInstanceIdで区別する。WMI接続・クエリ失敗はError、値がNULLまたは対象行が存在しない場合はNotPresentとする。非WindowsビルドではWMI項目を未取得扱いにする。

## 8. テスト計画

- BIOS/UEFIレジストリ値の既知値・未知値を検証
- AC/バッテリー/不明状態の変換を検証
- BatteryFlagの非搭載・不明判定を検証
- WMIバッテリー状態コード変換を検証
- DMTF日時変換の既存テストを維持
- 複数インスタンスのIDが安定形式で生成されることを確認
- Windows 10/11およびServer 2019/2022/2025でWMIクラスとプロパティの実機差を検証する
