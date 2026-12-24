# Windows API取得方式・OS互換性マトリクス

- 文書ID: WVT-PLATFORM-004
- 版数: 1.0（実装前詳細設計）
- 対象: WinView Tool
- 状態: 設計案。対象OS実機・SDK・権限別の検証前
- 最終更新: 2026-12-24
- 関連文書: 全体基本設計、全カテゴリ取得項目マスター、Rust内部データ構造・調査実行エンジン設計

---

## 1. 目的

10カテゴリの取得項目について、Windowsの情報源、API、必要権限、代替手段、OS対応の確認方法を整理する。

本書はAPIの採用候補と責務を定める設計書であり、全項目の取得成功や全OSでの完全な互換性を保証するものではない。APIの最小対応OS、Windows SDKの宣言、対象OSの実機動作、権限差を実装前・CI・実機試験で確認する。

## 2. 対応OSの前提

| OS | 製品方針 | 検証対象 |
|---|---|---|
| Windows 10 x64 | 対応目標 | 対象ビルド・エディションを定義して検証 |
| Windows 11 Home x64 | 対応目標 | Home固有の機能差を確認 |
| Windows 11 Pro x64 | 対応目標 | Pro固有のポリシー・管理機能を確認 |
| Windows Server 2019 x64 | 対応目標 | Server/Desktop Experienceの差を確認 |
| Windows Server 2022 x64 | 対応目標 | Server/Desktop Experienceの差を確認 |
| Windows Server 2025 x64 | 対応目標 | Server/Desktop Experienceの差を確認 |
| Windows 7 | 対象外 | 動作保証・互換コードを設けない |
| ARM64 | 対象外 | x64専用ビルド |

### 2.1 OS判定のルール

- OS名・バージョン・ビルド・UBR・エディション・製品種別を別々に取得する。
- バージョン判定をUIやCollector内に散在させない。
- 起動時にOS情報を一度取得し、OS Capabilityとして共有する。
- APIが利用できない場合はUnsupported、情報源が停止している場合はUnavailable、権限不足はAccessDeniedとする。
- Windows 10のサービスチャネル・ビルド範囲はリリース方針で明記する。Windows 10という名称だけで全ビルドを保証しない。
- Server CoreとDesktop Experienceは別Capabilityとして扱う。GUIの有無で利用できない情報源を誤判定しない。

## 3. Provider分類

| Provider ID | 情報源 | 主な用途 | 注意 |
|---|---|---|---|
| win32_system | Win32 API | OS・メモリ・電源・システム | APIごとの最小OSを確認 |
| ip_helper | IP Helper / NetIO API | NIC・IP・Route・統計 | IPv4/IPv6を分けて処理 |
| registry | Windows Registry | OS設定・アプリ登録・ポリシー | 32/64bitビューを明示 |
| wmi_cim | WMI / CIM | OS・CPU・デバイス・BitLocker補助 | Namespace・Class・Property単位でCapability管理 |
| setupapi | SetupAPI / CfgMgr32 | PnPデバイス・ドライバー | レジストリ直接走査でPnP一覧を作らない |
| print_spooler | Print Spooler API | プリンター・ポート・ドライバー | Spooler停止・接続先不通を区別 |
| task_scheduler | Task Scheduler COM | タスク定義・状態・履歴 | 読み取り専用。タスクを実行しない |
| windows_update | Windows Update Agent / CBS情報 | 更新履歴・更新状態 | オンライン検索・更新操作を呼ばない |
| event_log | Windows Event Log API | Update・Task・Security診断 | ログ保持期間・アクセス権に依存 |
| service_control | Service Control Manager | サービス状態 | サービス構成を変更しない |
| security_center | Windows Security Center | セキュリティ製品状態 | 製品登録状態と実際の保護状態を混同しない |
| firewall_com | Windows Firewall COM | Firewallプロファイル | ルール変更APIを呼ばない |
| firmware | Firmware / UEFI関連API | Secure Boot補助 | UEFIでない環境ではNotApplicable |
| tpm | TPM Base Services / WMI | TPM状態 | 鍵素材・秘密情報を取得しない |
| appx | AppX / Windows Package API | Storeアプリ | 全ユーザー情報の取得範囲を検証 |

## 4. カテゴリ別取得方式

### 4.1 PC情報

| 項目群 | 主Provider / API | 補助情報源 | 取得・実装上の注意 |
|---|---|---|---|
| OS名・エディション・ビルド | Registry（CurrentVersion）、WMI Win32_OperatingSystem | Version Helper | 表示名・DisplayVersion・CurrentBuild・UBRを別項目化 |
| コンピューター名・ドメイン | GetComputerNameExW | Win32_ComputerSystem | NetBIOS名とDNS名を区別 |
| メーカー・モデル・BIOS | WMI Win32_ComputerSystem / Win32_BIOS | SMBIOS | 仮想マシンでは仮想環境の値になり得る |
| メモリ | GlobalMemoryStatusEx | WMI Win32_OperatingSystem | 物理メモリ容量と使用可能な仮想メモリを混同しない |
| ドライブ | GetLogicalDrives、GetDriveTypeW、GetDiskFreeSpaceExW | Volume API、WMI | ネットワークドライブ・リムーバブルを区別 |
| ディスプレイ | QueryDisplayConfig、EnumDisplayDevicesW | WMI Win32_VideoController | 論理ディスプレイと物理モニターを区別 |
| 電源・バッテリー | GetSystemPowerStatus | Power API、WMI | デスクトップでバッテリーなしはNotPresent |
| 起動時刻・稼働時間 | GetTickCount64、WMI | Event Log | 高速スタートアップや休止状態の意味を明記 |
| ロケール・タイムゾーン | GetUserDefaultLocaleName、GetTimeZoneInformation | Registry | システムとユーザーの設定を区別 |
| 環境変数 | GetEnvironmentStringsW | Registry | 秘密情報の可能性があるため既定では値の一括出力をしない |

### 4.2 CPU

| 項目群 | 主Provider / API | 補助情報源 | 取得・実装上の注意 |
|---|---|---|---|
| CPU名称・ベンダー | CPUID、WMI Win32_Processor | Registry | 仮想環境ではゲストに公開された情報 |
| コア・論理CPU | GetLogicalProcessorInformationEx | GetActiveProcessorCount | Processor Groupを考慮 |
| NUMA | GetLogicalProcessorInformationEx | WMI | Node・Group・Processorの関係を保持 |
| クロック | WMI Win32_Processor、PDH | CPUID | Base/Max/Currentを混同しない。瞬間値と定格値を区別 |
| キャッシュ | GetLogicalProcessorInformationEx | CPUID | 共有範囲とレベルを保持 |
| CPU使用率 | GetSystemTimes、PDH | Performance Counters | 差分測定。初回値だけで使用率を算出しない |
| 仮想化・命令セット | CPUID、Windows API | WMI | CPU対応とOSが利用可能な状態を分離 |

CPU使用率の測定は短時間の2点サンプリングとする。測定間隔は設定値とし、取得に時間がかかる環境ではPartialを返す。Processor Groupを無視した論理CPU番号を生成しない。

### 4.3 Network

| 項目群 | 主Provider / API | 補助情報源 | 取得・実装上の注意 |
|---|---|---|---|
| NIC一覧・アドレス | GetAdaptersAddresses | GetIfTable2 | IPv4/IPv6、切断NIC、仮想NICを区別 |
| インターフェース状態・速度 | GetIfTable2 | GetIfEntry2 | Admin/Oper状態を分離 |
| IPv4/IPv6アドレス | GetAdaptersAddresses | GetUnicastIpAddressTable | 一時IPv6アドレス・Scope IDを保持 |
| Route | GetIpForwardTable2 | GetIpForwardEntry2 | IPv4/IPv6両方。FreeMibTableで解放 |
| Interface Metric | GetIpInterfaceTable | GetIpInterfaceEntry | Route Metricと別項目で保持 |
| DNS | GetAdaptersAddresses | GetNetworkParams、Registry | NIC別DNSと検索サフィックスを区別 |
| DHCP | IP Helper API | Registry / WMI | 固定IPとDHCPを混同しない |
| Proxy | WinHTTP API | ユーザーInternet Settings Registry | WinHTTPとユーザー単位設定を別管理 |
| VPN | RAS API | Adapter情報 | VPNプロファイルと接続中インターフェースを区別 |
| 統計 | GetIfTable2 | PDH | 累積カウンターと測定期間内差分を区別 |

Route取得はGetIpForwardTable2を第一候補とする。返却テーブルはFreeMibTableで解放する。ルートのメトリックとインターフェースのメトリックを別々に保存し、最適経路を独自推測しない。

### 4.4 Appli

| 項目群 | 主Provider / API | 補助情報源 | 取得・実装上の注意 |
|---|---|---|---|
| Win32インストールアプリ | Registry Uninstallキー | 32/64bit Registry View | HKLM/HKCUとRegistry Viewを別記録 |
| アプリ版・発行元 | Uninstall Registry値 | 実行ファイルVersion Resource | DisplayVersionとファイル版を混同しない |
| Storeアプリ | AppX Package API | Package Registry | 現在ユーザーと全ユーザーの取得範囲を区別 |
| Startup | Run / RunOnce Registry | Startup Folder、Task Scheduler | 起動元を区別。実行しない |
| Startup Folder | Known Folder API、Shell API | ファイルシステム | ショートカットのリンク先と引数は機微情報 |
| 実行ファイル情報 | Version Resource / PE Header | ファイル属性 | 全ディスクを検索しない |
| アプリ登録 | Registry / AppX | Shell Associations | 登録情報を実際の起動可否と同一視しない |

注意:
- Win32_Product WMIクラスは初期版で使用しない。インストーラー整合性確認等の副作用や遅延を避けるため、インストールアプリ一覧はUninstall RegistryとAppX APIを使用する。
- HKLM/HKCU、32bit/64bit、ユーザー範囲を記録する。
- 他ユーザーのプロファイルを無条件に走査しない。

### 4.5 Printer

| 項目群 | 主Provider / API | 補助情報源 | 取得・実装上の注意 |
|---|---|---|---|
| プリンター一覧 | EnumPrintersW | GetDefaultPrinterW | Local/Network/Shared/Virtualを区別 |
| プリンター詳細 | OpenPrinterW、GetPrinterW | Registry | ハンドルを確実にClosePrinter |
| ポート | EnumPortsW | GetPrinterDriverW | ローカルポート・TCP/IP・WSD等を区別 |
| ドライバー | EnumPrinterDriversW | GetPrinterDriverW | Driver Version・Environmentを保持 |
| 印刷プロセッサ | EnumPrintProcessorsW | EnumPrintProcessorDatatypesW | 機能情報のみ。印刷内容を取得しない |
| 既定プリンター | GetDefaultPrinterW | ユーザー設定 | ユーザー単位の値 |
| 状態 | GetPrinterW | Spooler Service | 状態ビットを保持し、印刷可能とは断定しない |

Print Spooler停止時はUnavailableとし、プリンターが存在しないNotPresentと区別する。ネットワークプリンターの接続先到達性テストやテスト印刷は実行しない。

### 4.6 Device

| 項目群 | 主Provider / API | 補助情報源 | 取得・実装上の注意 |
|---|---|---|---|
| PnPデバイス列挙 | SetupDiGetClassDevsW、SetupDiEnumDeviceInfo | CM_Get_Device_ID_ListW | Present/非Presentを別条件で列挙 |
| デバイスプロパティ | SetupDiGetDevicePropertyW | CM_Get_DevNode_PropertyW | Property Keyごとに取得状態を記録 |
| Hardware/Compatible ID | SetupDiGetDeviceRegistryPropertyW | CfgMgr32 | 複数値として保持 |
| Problem Code | CM_Get_DevNode_Status | SetupAPI | Codeと状態説明を分離 |
| ドライバー | SetupDiGetDriverInfoDetailW | Registry | Provider・Version・INFを区別 |
| 親子関係 | CM_Get_Parent、CM_Get_Child、CM_Get_Sibling | Device Property | 列挙中のデバイス状態変化に対応 |
| 非Presentデバイス | SetupDiGetClassDevsW（DIGCF_PRESENTなし） | CfgMgr32 | 現在接続中と過去に登録されたデバイスを区別 |

PnPデバイス列挙のためにRegistryを直接走査しない。Microsoftのデバイス列挙ガイダンスに従い、SetupAPIまたはConfiguration Managerを使用する。デバイスの有効化・無効化、ドライバー更新・削除は行わない。

### 4.7 WMI

| 項目群 | 主Provider / API | 取得対象例 | 注意 |
|---|---|---|---|
| OS | WMI COM / IWbemServices | ROOT\CIMV2: Win32_OperatingSystem | OS情報の補助 |
| CPU | WMI COM | Win32_Processor | CPU情報の補助 |
| Computer | WMI COM | Win32_ComputerSystem、Win32_BIOS | 仮想環境を考慮 |
| Device | WMI COM | Win32_PnPEntity | SetupAPIを主、WMIを補助とする |
| Storage | WMI COM | Win32_DiskDrive、Win32_LogicalDisk | APIとの重複取得を避ける |
| Namespace | IWbemServices | __Namespace | 深い再帰列挙に上限を設ける |
| Class/Property | IWbemServices | __Class、Class metadata | メタデータ照会に限定 |
| Service状態 | WMI / SCM | Win32_Service | SCMを基本情報源とする |

- 初期版は事前定義された安全なWQLのみ実行する。
- 任意WQL入力機能を設けない。
- Query Timeout、最大件数、キャンセル、取得時間を記録する。
- WMI Repositoryの修復・リセットを行わない。
- 同じ項目を他Collectorと二重取得しない。WMI専用カテゴリはWMIの構造・状態・診断情報を中心にする。

### 4.8 Update

| 項目群 | 主Provider / API | 補助情報源 | 取得・実装上の注意 |
|---|---|---|---|
| 更新履歴 | WUA COM（IUpdateSearcherの履歴取得メソッド） | Event Log | 履歴取得APIのみ。Searchは実行しない |
| インストール済みKB | QFE情報 / WMI Win32_QuickFixEngineering | CBS / DISM関連情報 | QFEにすべての更新が載るとは限らない |
| 更新サービス | SCM | Registry | サービス状態と更新の成功を混同しない |
| 更新ポリシー | Registry / Policy | WUA設定 | 管理ポリシーと実効設定を分ける |
| 再起動待ち | CBS・Windows Update関連状態 | Registry | 複数根拠と検出元を記録 |
| 更新診断 | Event Log | CBSログ情報 | 期間・件数を制限 |

重要:
- WUA APIには更新の検索・ダウンロード・インストール機能があるため、初期版は履歴取得など読み取り専用のメソッドに限定する。
- IUpdateSearcher::Search、BeginSearchなど、オンライン照会につながり得る操作を呼ばない。
- 更新確認・ダウンロード・インストール・アンインストール・再起動を行わない。
- Windows Update画面の履歴とWUA履歴が必ず同一とは限らない。情報源をCSVに記録し、取得範囲を説明する。
- CBSやイベントログの保持期間による欠落を考慮する。

### 4.9 Task

| 項目群 | 主Provider / API | 補助情報源 | 取得・実装上の注意 |
|---|---|---|---|
| タスク一覧 | Task Scheduler COM: ITaskService / ITaskFolder | なし | フォルダー階層を列挙 |
| タスク定義 | IRegisteredTask / ITaskDefinition | XML取得 | XML全文を無条件に出力しない |
| Trigger | ITriggerCollection / ITrigger | 定義XML | 複数Triggerを別Instanceとして扱う |
| Action | IActionCollection / IAction | 定義XML | 引数・作業ディレクトリは機微情報 |
| Principal | IPrincipal | 定義XML | UserId等の出力ポリシーを適用 |
| 実行状態 | IRegisteredTask / IRunningTaskCollection | Scheduler Event Log | 状態取得と実行操作を分離 |
| 履歴 | Event Log | Task Scheduler Operational | ログが無効・欠落の場合を区別 |
| サービス | SCM | なし | Scheduleサービスの状態を読む |

タスクの実行・登録・変更・削除・有効化・無効化を行わない。COM呼び出しのスレッドモデルをProvider内部で管理する。履歴の存在はログ設定・保持期間に依存する。

### 4.10 Security

| 項目群 | 主Provider / API | 補助情報源 | 取得・実装上の注意 |
|---|---|---|---|
| Defender | Defender管理用読み取りインターフェース / WMI | Security Center | 他社AVと共存する状態を考慮 |
| Firewall | INetFwPolicy2 | Registry / Event Log | Domain/Private/Publicを分離 |
| Security Center | WSC API | Security Center情報 | 登録状態を実際の保護能力と混同しない |
| Secure Boot | UEFI Firmware API / OS情報 | WMI・Registry | Legacy BIOSはNotApplicable |
| TPM | TPM Base Services / Win32_Tpm | Device情報 | 鍵素材・秘密情報・所有者秘密情報を取得しない |
| BitLocker | Win32_EncryptableVolume | manage-bde出力を解析しない | 回復キー・プロテクター秘密情報は取得禁止 |
| UAC | Registry / Policy | Security Policy | 実効値とポリシー元を分ける |
| WDAC / App Control | Code Integrity情報 / Event Log | Policy情報 | ポリシー状態と実際のブロック履歴を区別 |
| SmartScreen | Policy / Registry | Security Event Log | 管理ポリシーによる設定を考慮 |
| Security Service | SCM | WMI | サービスの有無・状態・起動種類を記録 |
| 診断 | Event Log | 各Provider診断 | メッセージに個人情報が含まれる可能性 |

セキュリティ機能を変更・停止しない。Firewallルール変更、TPM初期化・クリア、BitLocker操作、UAC変更、SmartScreen変更、WDACポリシー変更、ログ削除を行わない。BitLocker回復キー、TPM鍵素材、秘密鍵、資格情報は取得しない。

## 5. 権限マトリクス

権限はAPI単位・OS構成・ポリシー単位で変化する。次表は設計時の初期見積もりであり、実機試験で確定する。

| カテゴリ | 一般ユーザーでの取得方針 | 管理者権限が必要になり得る範囲 |
|---|---|---|
| PC | 基本情報は一般ユーザーを基本 | 一部システム詳細・他ユーザー情報 |
| CPU | 基本情報・負荷情報は一般ユーザーを基本 | 制限された性能情報など |
| Network | ローカルNIC・IP・Routeの読み取りを基本 | 一部ポリシー・システム全体設定 |
| Appli | 現在ユーザーと公開済みマシン情報 | 全ユーザー範囲・保護されたキー |
| Printer | 現在ユーザーから参照可能な情報 | サーバー・ドライバー詳細の一部 |
| Device | 公開されているPnPプロパティ | 一部デバイス・ドライバー詳細 |
| WMI | Namespace ACLで許可されたQuery | 保護Namespace・クラス |
| Update | ローカル履歴・公開情報 | 一部システム診断情報 |
| Task | 現在ユーザーが参照可能なタスク | 他ユーザー・SYSTEM所有タスクの詳細 |
| Security | 公開されている保護状態 | 一部ポリシー・保護された状態情報 |

アプリ全体を常時管理者として起動する設計にはしない。AccessDeniedを正常な取得状態として表示し、昇格しなければならない理由を項目単位で示す。初期版では自動UAC昇格を行わない。

## 6. OS Capability設計

OSのバージョン分岐をCollectorに直書きせず、起動時にCapabilityを解決する。

~~~rust
pub struct OsCapabilities {
    pub os_version: OsVersion,
    pub architecture: Architecture,
    pub edition: OsEdition,
    pub product_type: ProductType,
    pub features: std::collections::HashSet<CapabilityId>,
}

pub struct CapabilityDefinition {
    pub id: CapabilityId,
    pub minimum_os: Option<OsVersion>,
    pub maximum_os: Option<OsVersion>,
    pub required_components: Vec<ComponentId>,
    pub required_permissions: Vec<PermissionId>,
}
~~~

Capability例:
- ip.route_table_v2
- network.ipv6
- device.setupapi
- device.non_present_enumeration
- printer.spooler
- wmi.cimv2
- update.wua_history
- task.scheduler_com
- security.firewall_com
- security.tpm
- security.bitlocker
- security.uefi_secure_boot

CapabilityはOSバージョンだけでなく、機能の存在、サービス状態、API呼び出し結果、権限を組み合わせて確定する。OS名だけで「対応」と断定しない。

## 7. 取得方式の優先順位とFallback

1. 目的に最も適した公式Windows APIを第一候補とする。
2. 公式APIで不足する情報のみWMI/Registry/Event Logを補助利用する。
3. 複数Providerの値が食い違う場合、値を無条件に統合せずSource別に保持する。
4. Fallbackで値を得た場合もsourceを実際の取得元にする。
5. 情報源が利用できない場合に、別の意味の値で穴埋めしない。
6. 取得値の信頼性・鮮度・取得時刻を保持する。
7. 読み取り専用であることが確認できないAPIは初期版で採用しない。

## 8. 実装時の必須ルール

- Windows APIのハンドル・COMインターフェース・API割り当てメモリはRAIIで解放する。
- バッファ不足時はAPI仕様に従って再試行し、上限を設定する。
- 列挙中にデバイスやネットワーク状態が変化する前提で実装する。
- Registryは明示的に32bit/64bit Viewを選択する。
- WMIはQuery Timeoutと結果件数上限を設定する。
- Event Logは期間と件数を設定可能にする。
- すべての取得結果にSourceとCollectedAtを設定する。
- API失敗を空文字や0に置き換えない。
- 管理者権限がない場合も取得可能な項目を継続する。
- APIの副作用・ネットワークアクセス・サービス起動の有無を実装レビューで確認する。

## 9. 検証マトリクス

| 検証軸 | 最低限のケース |
|---|---|
| OS | Windows 10、11 Home、11 Pro、Server 2019/2022/2025 |
| Server構成 | Desktop Experience、Server Core |
| 権限 | 標準ユーザー、管理者 |
| Network | IPv4のみ、IPv6有効、複数NIC、VPN/仮想NIC、切断NIC |
| Storage | 内蔵、外付け、ネットワークドライブ、空き容量取得不可 |
| Device | 正常、Problem Codeあり、非Present |
| Printer | Spooler稼働、停止、ローカル、ネットワーク、仮想 |
| WMI | 正常、サービス停止、Namespaceアクセス拒否、Query Timeout |
| Update | 履歴あり、履歴なし、WSUS管理、ログ欠落 |
| Task | 標準ユーザー可視、アクセス拒否、履歴ログ無効 |
| Security | Defender、他社AV、Firewall各Profile、TPMなし、UEFIなし、BitLocker未使用 |
| 仮想環境 | Hyper-V等のゲスト環境、仮想CPU・仮想NIC |

各テスト結果はOSビルド・エディション・権限・Capability・Provider・Statusを記録する。未検証OSを正式対応として表示しない。

## 10. 採用APIの一次参照資料

以下は設計時に確認したMicrosoft公式資料。実装時には対象SDKの最新宣言・要件を再確認する。

- GetAdaptersAddresses: https://learn.microsoft.com/en-us/windows/win32/api/iphlpapi/nf-iphlpapi-getadaptersaddresses
- GetIpForwardTable2: https://learn.microsoft.com/en-us/windows/win32/api/netioapi/nf-netioapi-getipforwardtable2
- SetupDiGetClassDevs: https://learn.microsoft.com/en-us/windows/win32/api/setupapi/nf-setupapi-setupdigetclassdevsw
- デバイス列挙ガイダンス: https://learn.microsoft.com/ja-jp/windows-hardware/drivers/install/enumerating-installed-devices
- EnumPrinters: https://learn.microsoft.com/en-us/windows/win32/printdocs/enumprinters
- Win32_OperatingSystem: https://learn.microsoft.com/en-us/windows/win32/cimwin32prov/win32-operatingsystem
- Win32_Processor: https://learn.microsoft.com/en-us/windows/win32/cimwin32prov/win32-processor
- Windows Update Agent API: https://learn.microsoft.com/en-us/windows/win32/wua_sdk/portal-client
- IUpdateSearcher::Search: https://learn.microsoft.com/ja-jp/windows/win32/api/wuapi/nf-wuapi-iupdatesearcher-search

## 11. 未確定事項

- 各APIの対象OSごとの正確な最小バージョン・SDK要件
- Windows 10の正式サポートビルド範囲
- Server Coreでの各Provider利用可否
- 各WMI Namespace/ClassのOS別存在状況
- 一般ユーザーで取得できるSecurity/Task/Device情報の実測範囲
- WUA履歴APIのOS別差異と履歴の網羅性
- Tauri 2/WebView2の対象OS互換性
- Windows APIを利用するRust crateのバージョン固定

未確定事項は互換性試験で確定し、推測値を保証値として扱わない。

## 12. 次工程

次はTauri 2の標準プロジェクト構成、Rust toolchain、Windows向けビルド設定、Cargo依存関係、署名・配布方式を整理する「開発基盤・ビルド構成設計」を作成する。その後、空のプロジェクト骨格とCIでコンパイル・静的検証を通す。
