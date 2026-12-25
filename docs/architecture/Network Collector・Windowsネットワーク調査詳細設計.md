# Network Collector・Windowsネットワーク調査詳細設計

- 状態：WMI・IP Helper・WinHTTP・画面・CSVの初期統合
- 対象カテゴリ：`network`
- Collector ID：`network_collector`
- Provider ID：`network_windows`
- 作成日：2026-12-24

## 1. 目的と範囲

SEの一次調査で必要となるローカルPCのネットワーク構成を、読み取り専用で取得する。NIC、IPv4/IPv6、DHCP、DNS、ゲートウェイ、ルーティングテーブル、インターフェースメトリック、Proxy、VPN・仮想NIC、通信統計を対象とする。

本機能はローカルPCの構成情報を列挙するものであり、疎通確認、名前解決テスト、ポートスキャン、パケットキャプチャ、外部接続を行わない。ルート追加・削除、NIC設定変更、DNS変更、Proxy変更、VPN接続・切断も行わない。

## 2. 実装状況

| レイヤー | 状態 |
|---|---|
| カテゴリ定義 | 実装済み |
| 取得項目メタデータ | 実装済み |
| NetworkCollector | 初期実装 |
| WMI Provider（NIC基本情報） | 初期実装 |
| IP Helper（ルート、インターフェース設定、通信統計） | 初期実装 |
| WinHTTP・ユーザープロキシの設定状態 | 初期実装 |
| VPN補助Provider | 未実装 |
| Tauriコマンド統合 | 初期統合済み |
| 画面タブ・結果表示 | 初期統合済み |
| Windows実機検証 | 未実施 |

Collectorは要求項目をProviderへ渡し、返却されたカテゴリID・ItemId・Sourceを検証する。Windows APIの構造体やポインターをCollectorへ持ち込まない。

## 3. 現在の実装範囲

`NetworkWmiProvider` は次の取得系統を分け、要求項目がある系統のみ実行する。失敗は関連する項目に記録し、ほかの取得処理を続ける。

| 取得元 | 現在の対象 |
|---|---|
| Win32_NetworkAdapter | NIC名・説明、InterfaceIndex、種別、接続・管理状態、速度、仮想判定 |
| Win32_NetworkAdapterConfiguration | MTU、IPv4/IPv6、マスク・プレフィックス、DNS、ゲートウェイ、DHCP有効状態・IPv4サーバー・リース取得日時と期限 |
| GetIpForwardTable2 | IPv4/IPv6ルート表 |
| GetIpInterfaceTable | ファミリー別のメトリック、IP転送、Weak Host送受信、ルーター探索 |
| GetIfTable2 | インターフェース別の送受信バイト、ユニキャスト、総パケット、エラー、破棄の累積値 |
| WinHttpGetDefaultProxyConfiguration / WinHttpGetIEProxyConfigForCurrentUser | WinHTTPと現在のユーザーの手動プロキシ設定の有無、ユーザーの自動検出 |

設定のWQLは要求項目に対応する固定列とIndexから組み立てる。結果も選択列だけを読み取る。IPアドレス・ゲートウェイはファミリーで分類し、DNSは配列順を保持する。リース日時はWMIのDMTF形式を検証してUTCに変換する。通信統計は差分や速度に変換せず、総パケット数はユニキャストと非ユニキャストの和とする。WinHTTPが返す文字列バッファは解放し、接続先やPAC URLを結果に残さない。

## 4. Provider構成

初期実装は `network_windows` Providerに集約する。内部実装は責務ごとに分割し、将来は以下の内部モジュールに分離できるようにする。

- `adapter`：アダプター・アドレス・DNS・DHCP情報
- `route`：IPv4/IPv6ルーティングテーブル
- `interface`：MTU・リンク速度・メトリック・統計
- `proxy`：WinHTTPおよびユーザーProxy
- `vpn`：RAS接続状態と仮想アダプター分類
- `convert`：Windows型から共通TypedValueへの変換

取得元の候補はWindows IP Helper API、WinHTTP API、RAS API、読み取り専用レジストリ参照とする。API固有の取得処理は `winview-platform-windows` に限定する。

## 5. 取得APIと項目対応

### 4.1 NIC・アドレス

主なAPI：

- `GetAdaptersAddresses(AF_UNSPEC)`
- `GetIfTable2`
- `GetIfEntry2`

取得対象：

- アダプター名・説明・Index・LUID・種類
- 管理状態・動作状態・リンク速度・MTU
- IPv4/IPv6ユニキャストアドレスとプレフィックス
- ゲートウェイ・DNSサーバー
- DHCP有効状態・DHCPサーバー
- 送受信バイト・パケット・エラー・破棄数

アダプター識別にはIndexとLUIDを利用する。表示名だけをキーにしない。GUID・MACアドレスは機微情報扱いとし、既定収集対象から除外する。

### 4.2 IPv4/IPv6ルートテーブル

主なAPI：

- `GetIpForwardTable2(AF_INET)`
- `GetIpForwardTable2(AF_INET6)`
- `FreeMibTable`

IPv4とIPv6を別々に取得し、結果を共通モデルへ変換する。各ルートは少なくとも次の属性を持つ。

- アドレスファミリー
- 宛先プレフィックス・プレフィックス長
- 次ホップ
- インターフェースIndex・LUID
- ルートメトリック
- プロトコル・Origin
- ValidLifetime・PreferredLifetime
- デフォルトルート判定

デフォルトルートはIPv4の `0.0.0.0/0`、IPv6の `::/0` として識別する。手動追加されたルートも、APIが返す現在のルーティングテーブルに含まれる場合は対象とする。プロトコル・Originを保持し、動的・手動管理などの由来を判別できる範囲で表示する。ルートの追加・削除はしない。

ルートメトリックとインターフェースメトリックは別項目として保存する。両者を混同した単一値に変換しない。ルートとNICの関連付けはIndex/LUIDを優先する。

### 4.3 インターフェース設定

主なAPI：

- `GetIpInterfaceTable(AF_INET)`
- `GetIpInterfaceTable(AF_INET6)`

IPv4/IPv6ごとにインターフェースメトリック、転送設定、Router Discoveryなどを取得する。IPv4とIPv6の値を同一視せず、ファミリー別のインスタンスとして扱う。

### 4.4 DNS・DHCP

主なAPI：

- `GetAdaptersAddresses`
- `GetNetworkParams`
- 必要な場合に限り読み取り専用レジストリ参照

NIC単位のDNSサーバー・検索サフィックスと、システム全体のDNS検索リストを区別する。DHCPリース情報はAPIから取得できる範囲に限定し、取得できない日時を推測しない。

### 4.5 Proxy

取得対象：

- WinHTTP Proxy設定
- 現在のユーザーのInternet Settings Proxy設定
- 自動検出・PAC設定の有効状態

WinHTTPとユーザーProxyは異なる設定領域として別項目にする。Proxyサーバー名、バイパスリスト、PAC URLは組織内部情報を含む可能性があるため、既定収集対象から除外する。

### 4.6 VPN・仮想NIC

RAS APIで取得可能なVPNプロファイル・接続状態を調査する。VPN接続の開始・終了や認証情報取得は行わない。仮想NICはアダプター情報と取得可能なドライバー情報から分類し、名称だけでVPNと断定しない。

## 5. InstanceId規約

複数インスタンスの識別子は次の形式を基本とする。

- NIC・設定はWMIのIndexを用いた `adapter_{index}` とする。別項目の `network_adapter_index` がIP Helperとの対応に使うInterfaceIndexを示す。
- アドレス・マスクは `adapter_{index}_ip_{n}`、DNSは `adapter_{index}_dns_{n}`、ゲートウェイは `adapter_{index}_gateway_{n}` とする。nはWMIの配列位置を1から数える。
- ルートは `route_{family}_if{interface_index}_{ordinal}` とする。ordinalは同一ファミリー・同一インターフェース内の0始まりの連番で、調査間の同一性を保証しない。
- 統計とメトリックは `interface_{interface_index}` とし、ファミリー共通の項目IDを使う転送設定などでは末尾に `_ipv4` または `_ipv6` を付ける。
- プロキシ設定状態はスコープごとに別の単一項目とする。

MAC・GUIDなどの機微情報をInstanceIdへ直接埋め込まない。値が機微情報に該当する場合はメタデータのSensitivity制御を必ず通す。

## 6. 調査レベルとプライバシー

現在の共通方針に従い、Sensitive / Personal / Secret項目はBasic・Standard・Fullのいずれでも自動取得しない。Fullは深い調査を意味するが、機微情報の自動取得を許可するものではない。

Networkの許可グループはPCのIPv4・IPv6、DNSサーバー、ゲートウェイ、DHCPサーバーIPv4、ルート宛先・次ホップの5種類。調査レベルとは独立した明示許可とし、Rust側が取得時と保存時に同じ許可リストを照合する。MAC・GUID・プロキシ接続先はどのグループにも含めない。

チェック解除で該当グループを、別タブへの移動で全グループを解除し、保持結果から削除する。一括調査の待機中や取得中に解除された結果も残さない。既存のCSVには影響しない。

## 7. IPv4 / IPv6ルートテーブル初期実装

`GetIpForwardTable2(AF_UNSPEC)` でIPv4・IPv6のルートをまとめて読み取り、APIが返したテーブルは `FreeMibTable` で解放する。宛先・次ホップ・プレフィックス長・インターフェースIndex・ルートメトリック・プロトコル・Origin・Age・Lifetime・デフォルトルート判定を取得する。ルート追加・削除APIは呼び出さない。

宛先と次ホップのIPアドレスは機微情報として、Network画面の明示チェックがある場合のみ結果へ追加する。許可しない場合も、IP値を除いたルート属性を表示できる。Lifetimeの `0xffffffff` はWindows API上の無期限を表し、画面では「無期限」と表示する。

## 8. エラーと部分取得

- NICが存在しない：対象なし
- アドレスファミリーが無効・利用不可：非対応または利用不可
- APIアクセス拒否：AccessDenied
- 一部NIC・一部フィールドのみ取得：Partial
- API全体の失敗：Error
- 空テーブル：正常な空結果として扱い、架空の行を作らない

IPv4取得に失敗してもIPv6取得を試行し、その逆も同様とする。個別NICの取得失敗で他NICの調査を停止しない。

## 9. メモリ管理・安全性

- IP Helper APIが返すテーブルは、対応するAPIで必ず解放する。
- `GetIpForwardTable2` の結果は `FreeMibTable` で解放する。
- バッファサイズはAPIの戻り値に従って再確保し、固定長バッファへの切り詰めを避ける。
- 不正なポインター・長さ・アドレスファミリーを検証してから変換する。
- 取得タイムアウトを設け、キャンセル要求に対応できる構造にする。
- 取得処理は読み取り専用とし、通信パケットを送出するAPIを利用しない。

## 10. テスト計画

### Collector単体テスト

- Network項目だけをProviderへ渡す
- 調査レベルで選択された項目だけを要求する
- Provider未登録を明示的なエラーにする
- 他カテゴリのItemIdを拒否する
- 要求外ItemIdを拒否する
- SourceとProvider IDの不一致を拒否する

### 変換テスト

- IPv4 / IPv6アドレスとプレフィックス
- IPv4 / IPv6デフォルトルート
- ルートメトリックとインターフェースメトリックの分離
- 空テーブル・複数NIC・同一宛先の複数経路
- 無限・期限切れLifetimeの表現
- 不正なアドレスファミリー・不正な長さ

### Windows実機テスト

- 有線LAN・Wi-Fi
- DHCP・固定IP
- IPv4のみ・IPv6有効・IPv6無効
- VPN接続中・切断中
- 仮想NICあり・なし
- 手動追加ルートを含む環境
- 管理者権限なしでの取得可否

## 11. 次の実装順序

1. 複数NIC・複数アドレス・DHCPと固定IP混在時の取得結果、同意解除とCSVの実機検証
2. VPN / 仮想NICの状態取得
3. DNS登録設定・IPv6アドレス属性の拡充
4. CSV全カテゴリ統合とWindows 10 / 11 / Serverでの検証

---

この設計では、取得値を推測で補完せず、APIの取得可否・権限・プライバシー状態を結果へ反映する。
