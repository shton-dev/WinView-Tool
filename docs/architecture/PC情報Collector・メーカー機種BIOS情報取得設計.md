# PC情報Collector・メーカー／機種／BIOS情報取得設計

- 文書ID: WVT-COL-005
- 版数: 1.0
- 更新日: 2026-12-24
- 状態: 初期実装

## 1. 目的
PCメーカー・モデル・システム種別とBIOS情報をWMIから読み取り専用で取得する。Windows API系Providerとは独立したWMI Providerを設ける。

## 2. Provider構成
- windows_system: Windows API／レジストリ／メモリ／ドライブ
- wmi_hardware: WMIによるメーカー・モデル・BIOS情報
- pc_collector: 2つのProviderへ項目を振り分け、結果を統合

WMI初期化、クエリ、型変換はwmi.rsに閉じ込め、UIとCollectorはWMI APIに依存しない。

## 3. 取得項目

| ItemId | WMIクラス | プロパティ | 型 |
|---|---|---|---|
| manufacturer | Win32_ComputerSystem | Manufacturer | String |
| model | Win32_ComputerSystem | Model | String |
| system_type | Win32_ComputerSystem | SystemType | String |
| bios_manufacturer | Win32_BIOS | Manufacturer | String |
| bios_version | Win32_BIOS | SMBIOSBIOSVersion | String |
| bios_release_date | Win32_BIOS | ReleaseDate | DateTime（UTC） |

必要なプロパティだけをSELECTし、SELECT *は使わない。複数行の場合は初期版では先頭の代表行を採用する。

## 4. BIOS日時
Win32_BIOS.ReleaseDateのDMTF datetimeを検証し、UTCのISO 8601へ変換する。不正値・ワイルドカード・未提供値は推測せずNotPresentとする。

## 5. 機微情報
今回のWMIクエリではシステム／BIOSシリアル番号、UUID、資産タグ、プロダクトキーを問い合わせない。既存system_serial項目は既定取得・CSV出力を無効のまま維持する。

## 6. エラー処理
- WMI接続・クエリ失敗はWMIエラーとして項目単位に記録する。
- プロパティがNULLの場合はNotPresentとする。
- WMI失敗でWindows API系のPC情報取得を中断しない。
- 管理者権限を要求しない。WMIサービス停止等はエラーとして記録する。

## 7. 依存関係
Windowsターゲットに限りwmi crateとserde deriveを使用する。WMIConnectionがCOMを初期化し、ローカルROOT\\CIMV2へ接続する。リモート接続・任意WQL入力は提供しない。

## 8. テスト
DMTF日時変換とUTCオフセット、無効日時の拒否、Provider振り分け、WMI失敗時の項目単位エラーを検証する。
