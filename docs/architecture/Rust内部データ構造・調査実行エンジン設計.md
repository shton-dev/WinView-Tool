# Rust内部データ構造・調査実行エンジン設計

- 文書ID: WVT-ARCH-003
- 版数: 1.0（詳細設計案）
- 対象: WinView Tool
- 状態: 実装前設計。Rust/Tauri依存バージョンおよびWindows API実機検証前
- 最終更新: 2026-12-24
- 関連文書: 全体基本設計、全カテゴリ取得項目マスター（WVT-DATA-002）、CSV出力仕様、対応OS・互換性設計

---

## 1. 目的

10カテゴリの取得処理を共通データモデルと実行エンジンで管理する。カテゴリ追加・取得API差し替え・項目追加・調査レベル変更が、他カテゴリやUI、CSV出力に波及しないことを最優先とする。

本書ではRust共通型、取得結果・エラー表現、Collector/Provider、Registry、Collection Manager/Session、並列実行・キャンセル・タイムアウト・進捗、メタデータ検証、Tauri Commandとの境界、テスト方針を定義する。

## 2. 設計原則

- 取得・解釈・表示・出力を分離する。
- Windows固有APIはplatform層に閉じ込める。
- Collectorは取得対象カテゴリの調整役とし、API呼び出しの詳細を抱え込まない。
- ProviderはOS情報源との接続を担当し、UIやCSVを知らない。
- 項目定義を唯一の正とし、表示名やCSV列名をCollector内に直書きしない。
- カテゴリ単位で失敗を隔離し、1カテゴリの失敗で全体調査を中断しない。
- 調査結果はSessionに保持し、タブ切替やCSV保存で再取得しない。
- 同一Session内の再調査では、対象カテゴリの結果だけを原子的に置き換える。
- 初期版は静的登録とし、動的DLLプラグイン機構は導入しない。
- 調査は原則読み取り専用。OS設定変更、修復、更新、タスク実行、ネットワーク通信テストを行わない。

## 3. ID体系

### 3.1 正準ID

内部IDは小文字snake_caseを正準値とする。

| 種別 | 例 | 規則 |
|---|---|---|
| CategoryId | network | 固定値。表示名と分離 |
| ItemId | network_adapter_name | 一度公開したIDは原則変更しない |
| ProviderId | ip_helper | 実装方式を表す |
| CollectorId | network_collector | カテゴリ単位 |
| SessionId | UUID | 調査セッションを一意に識別 |
| InstanceId | 決定的文字列 | 同一対象を同じ規則で識別 |

CSV上のCategory表記（例: NETWORK）はExport Schemaで変換する。内部IDをCSV表記に合わせて大文字化しない。

### 3.2 Rust Newtype

~~~rust
#[derive(Clone, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct CategoryId(String);

#[derive(Clone, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct ItemId(String);

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct ProviderId(String);

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct InstanceId(String);
~~~

各Newtypeに共通の検証関数とDisplay/Serialize/Deserializeを実装する。外部入力から直接内部IDを生成せず、メタデータ登録時に検証する。

## 4. 共通データモデル

### 4.1 DataTypeとTypedValueの対応

| DataType | TypedValue | 内部表現 |
|---|---|---|
| String | String | UTF-8文字列 |
| Boolean | Boolean | true / false |
| Int64 | Int64 | 符号付き64bit |
| UInt64 | UInt64 | 符号なし64bit |
| Float64 | Float64 | 有限浮動小数点 |
| DateTime | DateTime | UTC RFC 3339 |
| Duration | DurationMs | ミリ秒 |
| Bytes | Bytes | byte |
| IpAddress | IpAddress | IPv4/IPv6の正規表現 |
| MacAddress | MacAddress | 正規化したアドレス表現 |
| Version | Version | 数値要素＋原表記 |

~~~rust
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "type", content = "value")]
pub enum TypedValue {
    String(String),
    Boolean(bool),
    Int64(i64),
    UInt64(u64),
    Float64(f64),
    DateTime(String),
    DurationMs(u64),
    Bytes(u64),
    IpAddress(String),
    MacAddress(String),
    Version(VersionValue),
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct VersionValue {
    pub display: String,
    pub parts: Vec<u64>,
}
~~~

Float64はNaN/Infinityを許可しない。DateTimeはUTCに正規化する。単位換算はProvider境界で行い、内部値の単位を統一する。DateTime文字列は生成時に妥当性検証する。

### 4.2 CollectionStatus

「値がない」ことと「取得に失敗した」ことを混同しない。

~~~rust
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CollectionStatus {
    Success,
    Partial,
    Unavailable,
    AccessDenied,
    Unsupported,
    NotPresent,
    NotApplicable,
    TimedOut,
    Cancelled,
    Error,
}
~~~

- Success: 値を正常取得
- Partial: 一部情報のみ取得
- Unavailable: 情報源やサービスが利用できない
- AccessDenied: 権限不足
- Unsupported: OS/API/機器が非対応
- NotPresent: 対象機器・機能が存在しない
- NotApplicable: 当該環境では適用対象外
- TimedOut: 制限時間超過
- Cancelled: 利用者またはアプリからキャンセル
- Error: 上記に分類できない失敗

NotPresentやNotApplicableは通常の環境状態であり、障害として扱わない。

### 4.3 取得結果

~~~rust
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct CollectedItem {
    pub item_id: ItemId,
    pub instance_id: Option<InstanceId>,
    pub value: Option<TypedValue>,
    pub status: CollectionStatus,
    pub source: ProviderId,
    pub collected_at: String,
    pub duration_ms: Option<u64>,
    pub error: Option<CollectionErrorInfo>,
}
~~~

不変条件:
1. Successでは原則valueがSomeである。
2. Partialではvalueを保持してよいが、欠落内容をerrorまたは補助診断で説明する。
3. NotPresent / NotApplicable / Unsupported等はvalue=Noneを許可する。
4. errorは失敗理由がある場合のみ設定する。
5. item_idは必ずマスターに存在する。
6. Multiple項目はinstance_id必須。Single項目はinstance_id=None。
7. 同一Session・ItemId・InstanceIdの重複レコードを許可しない。

### 4.4 エラー型

~~~rust
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct CollectionErrorInfo {
    pub code: String,
    pub domain: ErrorDomain,
    pub message_key: String,
    pub detail: Option<String>,
    pub retryable: bool,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorDomain {
    Win32,
    HResult,
    Wmi,
    Registry,
    Com,
    EventLog,
    Permission,
    Timeout,
    Validation,
    Internal,
}
~~~

内部ではOSエラーコードを保持し、画面向けメッセージはmessage_keyから翻訳する。生のOSメッセージや詳細情報は機微情報を含む可能性があるため、CSV出力可否を別途判定する。エラー文字列を使って処理分岐しない。

## 5. メタデータ構造

取得項目マスターの基本情報と、OS別取得可能性・Provider候補・CSV仕様を分離する。

~~~rust
pub struct ItemDefinition {
    pub id: ItemId,
    pub category_id: CategoryId,
    pub name_key: String,
    pub description_key: String,
    pub data_type: DataType,
    pub unit: Option<Unit>,
    pub cardinality: Cardinality,
    pub sensitivity: Sensitivity,
    pub default_enabled: bool,
    pub default_export: bool,
    pub collection_level: CollectionLevel,
}

pub enum Cardinality {
    Single,
    Multiple,
}

pub enum Sensitivity {
    Public,
    SystemInfo,
    Personal,
    Sensitive,
    Secret,
}
~~~

Availabilityは別定義とする。

~~~rust
pub struct ItemAvailability {
    pub item_id: ItemId,
    pub os_family: OsFamily,
    pub min_version: Option<OsVersion>,
    pub max_version: Option<OsVersion>,
    pub editions: Vec<OsEdition>,
    pub requirement: Requirement,
    pub notes_key: Option<String>,
}
~~~

Providerとの関連も別定義とする。

~~~rust
pub struct ItemProviderBinding {
    pub item_id: ItemId,
    pub provider_id: ProviderId,
    pub priority: u16,
    pub fallback: bool,
}
~~~

これにより、同じItemIdの取得方法をOSごとに切り替えられる。取得項目の意味・型を変えずにProviderだけを差し替えられる。

## 6. Provider設計

ProviderはWindows API、WMI、Registry、COM、Event Log、SCM等の具体的な取得処理を担当する。カテゴリ横断で再利用できる。

~~~rust
pub trait Provider: Send + Sync {
    fn id(&self) -> ProviderId;
    fn capabilities(&self) -> ProviderCapabilities;

    fn collect(
        &self,
        request: &ProviderRequest,
        context: &ProviderContext,
    ) -> Result<ProviderResponse, ProviderError>;
}
~~~

- ProviderRequest: 取得対象、フィルター、上限件数など
- ProviderContext: OS情報、キャンセル状態、タイムアウト、ログ出力先
- ProviderResponse: 型検証済みのProvider DTO
- ProviderError: OSエラーコードと分類を含む構造化エラー

ProviderはCSV列、画面表示名、Tauriイベントを参照しない。Provider内部で他カテゴリのCollectorを呼び出さない。

## 7. Collector設計

Collectorは1カテゴリの取得手順を組み立て、Providerを呼び、ItemIdに対応するCollectedItemを生成する。

~~~rust
pub trait Collector: Send + Sync {
    fn id(&self) -> CollectorId;
    fn category_id(&self) -> CategoryId;

    fn collect(
        &self,
        context: &CollectionContext,
        providers: &ProviderRegistry,
    ) -> Result<CategoryCollection, CollectorError>;
}

pub struct CategoryCollection {
    pub category_id: CategoryId,
    pub items: Vec<CollectedItem>,
    pub diagnostics: Vec<CollectionDiagnostic>,
    pub outcome: CategoryOutcome,
}

pub enum CategoryOutcome {
    Completed,
    CompletedWithWarnings,
    Failed,
    Cancelled,
}
~~~

Collectorは項目マスターを参照して、登録外ItemIdや型不一致を返さない。項目ごとの失敗は可能な限りCollectedItemのStatusへ変換し、カテゴリ全体の失敗は初期化不能など継続不能な場合に限定する。

## 8. Registry

初期版は起動時に静的登録する。

~~~rust
pub struct CollectorRegistry {
    collectors: HashMap<CategoryId, Box<dyn Collector>>,
}

pub struct ProviderRegistry {
    providers: HashMap<ProviderId, Box<dyn Provider>>,
}
~~~

起動時検証:
- CategoryId重複なし
- CollectorのCategoryIdがCategory Masterに存在
- ItemId重複なし
- ItemDefinitionのCategoryIdが存在
- Provider BindingのItemId/ProviderIdが存在
- Multiple項目にInstance ID生成規則がある
- Secret項目は取得・出力ポリシーで禁止
- default_export=trueでもSensitivityに応じたポリシーを満たす
- 未登録項目をCollectorが返さない

不整合があれば起動時に明確な内部エラーを記録する。安全性に関わる不整合がある場合は該当Collectorを実行不可にする。

## 9. Collection Manager

Collection Managerは全体調査の開始・停止・再調査・進捗・Session更新を統括する。

~~~rust
pub struct CollectionManager {
    registry: CollectorRegistry,
    sessions: SessionStore,
    settings: SettingsService,
}
~~~

責務:
1. 調査要求の検証
2. 対象カテゴリ・ItemIdの解決
3. OS Capabilityと権限の確認
4. Session作成または既存Session選択
5. Collector実行のスケジューリング
6. 進捗通知
7. キャンセル処理
8. 結果検証
9. Sessionへの結果反映
10. 完了状態の確定

ManagerはWindows APIを直接呼び出さない。

## 10. Collection Session

~~~rust
pub struct CollectionSession {
    pub session_id: String,
    pub started_at: String,
    pub completed_at: Option<String>,
    pub state: SessionState,
    pub results: Vec<CollectedItem>,
    pub categories: Vec<CategoryResult>,
}

pub struct CategoryResult {
    pub category_id: CategoryId,
    pub state: CategoryState,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
    pub item_count: usize,
    pub success_count: usize,
    pub warning_count: usize,
    pub error_count: usize,
}
~~~

SessionState: Pending / Running / Completed / CompletedWithWarnings / Failed / Cancelled。

結果保持ルール:
- Sessionはメモリ上に保持する。DBは導入しない。
- タブ切替でSessionを再作成しない。
- CSV保存はSessionのスナップショットを使用する。
- カテゴリ再調査は対象カテゴリの結果だけを置換する。
- 置換はカテゴリ単位で一括反映し、途中状態をUIに見せない。
- 取得中のSessionをCSV保存する場合は、完了済みカテゴリだけを含めるか、保存前に確認する。
- Sessionの最大保持数・メモリ上限は設定化し、初期値を実測で決める。無制限に保持しない。

## 11. 実行制御

### 11.1 並列実行

- 初期値はカテゴリ単位の限定並列とする。
- CPU負荷・WMI/COM・Event Logへの負荷を考慮し、全Collectorを無制限に並列化しない。
- Provider単位にも同時実行上限を設定できる。
- COMを利用するProviderはスレッドモデルとApartment要件をProvider内で管理する。
- SessionやRegistryのロックを保持したまま外部API呼び出しを行わない。

### 11.2 タイムアウト

- Collection全体、カテゴリ、Provider呼び出しに別々の上限を設ける。
- 初期値候補は設定で管理し、実測で確定する。
- タイムアウト時は対象項目をTimedOutにし、他カテゴリの実行を継続する。
- API自体がキャンセル不能な場合は、呼び出しスレッドの結果を破棄できる設計にする。ただし無制限にスレッドを増やさない。

### 11.3 キャンセル

~~~rust
pub struct CollectionContext {
    pub session_id: String,
    pub level: CollectionLevel,
    pub enabled_items: HashSet<ItemId>,
    pub cancellation: CancellationToken,
    pub deadline: Instant,
}
~~~

CancellationTokenは実装時に採用する非同期ランタイムと整合するライブラリを選定する。キャンセルは協調的に行い、Provider呼び出し前後・ループ内・待機中に確認する。

### 11.4 進捗

~~~rust
pub struct CollectionProgress {
    pub session_id: String,
    pub category_id: Option<CategoryId>,
    pub phase: ProgressPhase,
    pub completed: u32,
    pub total: Option<u32>,
    pub message_key: String,
}
~~~

イベント名:
- collection-started
- collection-progress
- category-started
- category-completed
- category-failed
- collection-completed
- collection-cancelled

進捗率の分母が不明な場合はtotal=Noneとし、根拠のないパーセント表示をしない。

## 12. InstanceId規約

複数レコードの識別には、対象の性質に応じた決定的キーを用いる。

| 対象 | InstanceId候補 |
|---|---|
| NIC | Interface LUIDまたはGUID |
| IPアドレス | Interface ID + Address Family + Address |
| Route | Family + Destination Prefix + Next Hop + Interface LUID |
| Printer | Server Name + Printer Name |
| Device | Device Instance IDの保護された正規化値 |
| Scheduled Task | Task URI |
| Event | Channel + Record ID |
| CPU論理プロセッサ | Group ID + Processor Number |
| Drive | Volume GUIDまたはVolume識別子 |

機微情報を含む値をそのままCSVに露出させない。InstanceIdは内部識別用とし、CSV出力時はExport Policyを通す。OS再起動や再列挙で変わるIndexだけを長期識別子として使わない。

## 13. Tauri Command境界

Commandは引数検証とApplication Service呼び出しだけを担当する。

| Command | 責務 |
|---|---|
| start_collection | 全体調査開始 |
| start_category_collection | カテゴリ再調査 |
| cancel_collection | Sessionキャンセル |
| get_collection_status | Session/カテゴリ状態取得 |
| get_collection_results | 結果取得 |
| get_category_metadata | カテゴリ定義取得 |
| get_item_metadata | 項目定義取得 |
| get_settings | 設定取得 |
| update_settings | 設定更新 |
| get_export_preview | CSVプレビュー |
| export_csv | CSV保存 |

CommandからCollectorやProviderを直接呼ばない。TauriのイベントpayloadはUI向けDTOとし、内部Rust型を無加工で公開しない。長時間処理はTauriの非同期実行方式に合わせ、UIスレッドをブロックしない。

## 14. モジュール構成

~~~text
src-tauri/src/
├── app/
│   ├── bootstrap.rs
│   └── state.rs
├── commands/
│   ├── collection.rs
│   ├── metadata.rs
│   ├── settings.rs
│   └── export.rs
├── core/
│   ├── ids.rs
│   ├── values.rs
│   ├── status.rs
│   ├── errors.rs
│   ├── context.rs
│   └── progress.rs
├── metadata/
│   ├── categories.rs
│   ├── items/
│   ├── providers.rs
│   └── validation.rs
├── collection/
│   ├── manager.rs
│   ├── session.rs
│   ├── scheduler.rs
│   ├── registry.rs
│   └── cancellation.rs
├── providers/
│   ├── mod.rs
│   └── registry.rs
├── collectors/
│   ├── pc/
│   ├── cpu/
│   ├── network/
│   ├── appli/
│   ├── printer/
│   ├── device/
│   ├── wmi/
│   ├── update/
│   ├── task/
│   └── security/
├── platform/
│   └── windows/
│       ├── api/
│       ├── wmi/
│       ├── registry/
│       ├── com/
│       ├── event_log/
│       ├── service/
│       └── device/
├── services/
│   ├── settings/
│   └── export/
└── models/
    └── dto/
~~~

実装時は責務ごとに分割し、巨大なmod.rsや単一collector.rsに全機能を集約しない。初期段階で過剰なcrate分割はせず、単一crate内のmodule境界を優先する。

## 15. テスト設計

### Unit Test
- ID形式・重複検証
- TypedValueとDataTypeの整合性
- DateTime/Version/IP/MACの正規化
- Statusとvalueの不変条件
- InstanceId生成
- ErrorDomain変換

### Registry / Metadata Test
- 全CategoryIdが一意
- 全ItemIdが一意
- 全Provider Bindingが解決可能
- 全Multiple項目にInstanceId規則がある
- Secret項目が取得・出力されない
- CSV定義に存在しない項目がない

### Collection Engine Test
- 1カテゴリの失敗で他カテゴリが継続する
- キャンセルが伝播する
- タイムアウトで結果が確定する
- 再調査で対象カテゴリだけが置換される
- 同一Sessionで重複レコードが発生しない
- 進捗イベントの順序とSessionIdが正しい

### Provider Test
- Windows API結果をDTOへ変換
- APIエラーコードを分類
- バッファ不足・列挙中の状態変化への対応
- COM初期化/解放
- ハンドル・メモリの解放

### Integration Test
- Collector → Provider → Model → Session
- Session → Preview → CSV
- OS CapabilityによるUnsupported判定
- 権限不足とNotPresentの区別

## 16. セキュリティ・プライバシー

- 取得は読み取り専用を基本とする。
- パスワード、秘密鍵、BitLocker回復キー、TPM鍵素材、資格情報は取得しない。
- 環境変数、コマンド引数、ユーザー名、IP/MAC、GUID、Serial、イベントメッセージ等は機微度に応じて既定出力を制御する。
- ログに生データや秘密情報を出さない。
- Tauri Commandの引数は必ず検証する。
- UIから受け取ったItemIdをそのままOSコマンドや任意WQLへ連結しない。
- 任意コマンド実行・任意WQL実行機能は初期版に設けない。

## 17. 依存ライブラリ選定方針

採用バージョンは実装開始時点でTauri 2、Rust toolchain、対象Windowsの互換性を確認して固定する。候補ライブラリは役割単位で評価し、必要最小限にする。

| 用途 | 候補・方針 |
|---|---|
| Serialization | serde |
| DateTime | time または chrono。どちらか一方を選定 |
| Error | thiserror等。内部エラー型を統一 |
| Async | Tauriが提供する実行環境との整合を優先 |
| Cancellation | 選定したAsync Runtimeと整合するToken |
| Windows API | windows crate |
| CSV | csv crate |
| Logging | 機微情報をマスクできる構成 |
| UUID | Session ID用途。必要性を確認して採用 |

候補名だけで採用確定とはしない。依存関係の更新で対象OS互換性が変わらないようCargo.lockを管理し、更新時にビルド・テストを実施する。

## 18. 実装順序

1. coreのID・値・Status・Error型
2. Category / Item Metadata
3. Metadata Validator
4. Provider TraitとProvider Registry
5. Collector TraitとCollector Registry
6. Session Store
7. Collection Manager
8. 進捗・キャンセル・タイムアウト
9. Mock Providerによるテスト
10. PC Collectorを縦断実装
11. Network等のカテゴリへ展開
12. Tauri CommandsとFrontend接続
13. CSV Export接続
14. OS別互換性テスト

最初にPC Collectorを使って一連の流れを完成させ、その後ほかのカテゴリを追加する。10カテゴリを同時に実装しない。

## 19. 本設計で未確定の事項

- Tauri 2とRustの具体的なバージョン固定
- 非同期ランタイム・キャンセルTokenの最終選定
- COMを利用するProviderのスレッドモデル
- カテゴリ並列数・タイムアウト・Session保持上限の実測値
- Windows 10/11およびServer各版のAPI Capability
- 各Providerの必要権限と管理者権限なしでの取得範囲

これらは公式API仕様と対象OS実機で検証して確定する。設計段階で未検証値を保証値として扱わない。

## 20. 次工程

次は、Windows API・WMI・Registry・COM・Event Log・SCMごとに、取得項目との対応、必要権限、対象OS、代替Provider、取得上の制約を整理した「Windows API取得方式・OS互換性マトリクス」を作成する。その後、Cargo依存関係とTauri 2標準構成を確定し、実装可能なプロジェクト骨格へ進む。
