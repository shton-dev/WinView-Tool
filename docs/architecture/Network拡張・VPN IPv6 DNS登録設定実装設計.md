# Network拡張・VPN / IPv6詳細属性 / DNS登録設定 実装設計

- 状態：詳細設計
- 対象ブランチ：`codex/Codex`
- 対象カテゴリ：`network`
- 前提：既存の `network_windows` Provider と共通メタデータを維持する
- 作成日：2026-12-25

## 1. 目的

既存Network実装を拡張し、SEの一次調査で必要となるVPN状態、IPv6アドレス属性、DNS登録設定を読み取り専用で取得できるようにする。

本設計はローカルPCの構成情報取得に限定する。VPNの接続・切断、プロファイル作成・変更、DNS設定変更、疎通確認、外部通信、パケットキャプチャは行わない。

## 2. 既存実装との境界

既存の以下の取得系統を再利用し、同じ意味の項目を重複実装しない。

- NIC基本情報：`Win32_NetworkAdapter`
- IP/DHCP/DNSサーバー/ゲートウェイ：`Win32_NetworkAdapterConfiguration`
- IPv4/IPv6ルート：`GetIpForwardTable2`
- インターフェース設定：`GetIpInterfaceTable`
- 通信統計：`GetIfTable2`
- Proxy設定状態：WinHTTP API

Windows API固有処理は `crates/winview-platform-windows` に閉じ込める。Collectorは要求項目の選別と共通Provider呼び出しだけを担当する。

## 3. 追加対象項目

項目IDは既存の `docs/data/全カテゴリ取得項目マスター.md` を正とする。新規IDを追加する場合は、先に項目マスター・型・Sensitivity・CollectionLevel・既定出力可否を更新する。

### 3.1 VPN

| 項目ID | 内容 | 取得方針 |
|---|---|---|
| `vpn_adapter_name` | VPNアダプター名 | NIC情報とRAS情報を突合 |
| `vpn_adapter_description` | VPNアダプター説明 | NIC情報から取得 |
| `vpn_adapter_status` | VPNアダプター状態 | NIC動作状態を使用 |
| `vpn_adapter_ip` | VPNアダプターIP | Sensitive。明示許可がある場合のみ |
| `vpn_adapter_gateway` | VPNアダプターゲートウェイ | Sensitive。明示許可がある場合のみ |
| `vpn_profile_name` | VPNプロファイル名 | RASの読み取り専用列挙 |
| `vpn_connection_state` | VPN接続状態 | RAS接続列挙。接続操作は禁止 |

VPNと断定できない仮想NICをVPNとして誤分類しない。RAS接続とNICの関連付けが確実でない場合は、プロファイル情報とNIC情報を別インスタンスで返すか、関連付け不能として明示する。名称の部分一致だけで接続中と判定しない。

### 3.2 IPv6詳細属性

| 項目ID | 内容 | 取得方針 |
|---|---|---|
| `ipv6_scope_id` | Scope ID | アドレスのスコープ情報を数値として保持 |
| `ipv6_address_type` | アドレス種別 | Windows APIのPrefix Origin / Suffix Origin等から分類 |
| `ipv6_temporary` | 一時アドレス判定 | APIが返すアドレス属性から判定 |
| `ipv6_dad_state` | DAD状態 | Duplicate Address Detection状態を列挙値から変換 |
| `ipv6_preferred_lifetime` | Preferred Lifetime | ミリ秒へ正規化。無期限を識別 |
| `ipv6_valid_lifetime` | Valid Lifetime | ミリ秒へ正規化。無期限を識別 |
| `dhcp_server_ipv6` | DHCPサーバーIPv6 | Sensitive。明示許可がある場合のみ |

候補APIは `GetAdaptersAddresses(AF_UNSPEC)` と関連するIP Helper構造体とする。構造体の可変長ポインターはAPIが有効とする範囲内だけを読み、返却バッファを確実に解放する。IPv4項目へIPv6値を混入させない。

### 3.3 DNS登録設定

| 項目ID | 内容 | 取得方針 |
|---|---|---|
| `dns_search_list` | DNS検索リスト | システム全体の設定として読み取り |
| `dns_suffix_devolution` | DNSサフィックスデボリューション | 設定値をBooleanへ変換 |
| `dns_registration_enabled` | DNS登録有効 | アダプター単位の設定として取得 |

DNSサーバーアドレスとDNS検索サフィックスは既存項目を再利用する。システム全体の検索リストとNIC単位のサフィックスを同一項目へまとめない。レジストリを参照する場合は読み取り専用とし、キーや値が存在しない場合とアクセス拒否を区別する。

## 4. プライバシー・同意制御

共通メタデータのSensitivityを必ず適用する。

- VPNプロファイル名・接続状態・アダプター名・説明・状態は既定取得可能なSystemInfoとして扱う。
- VPNアダプターIP・ゲートウェイ・DHCPサーバーIPv6はSensitiveとして既定除外する。
- IP値の明示許可は既存Networkの許可グループへ統合するか、項目マスターとUIの粒度に合わせて独立した許可グループを設計する。
- FullレベルであってもSensitive項目を自動取得しない。
- 取得時だけでなくCSV保存時にも許可状態を再検証する。
- 許可解除・Networkタブ離脱・調査中の許可取消で、該当結果をメモリから除去する。
- VPN資格情報、ユーザー名、パスワード、証明書秘密鍵、事前共有鍵、接続先の秘密情報は取得しない。

## 5. API・実装構成

### 5.1 VPN

RAS APIを読み取り専用で使用する。候補は接続列挙・エントリ列挙に限定し、接続開始・切断・ダイヤル・設定変更APIは呼び出さない。

実装候補モジュール：

- `network/vpn.rs`：RASの列挙と状態変換
- `network/adapter.rs`：既存NIC情報との突合補助（必要な場合）
- `network.rs`：要求されたVPN項目がある場合だけモジュールを呼び出す

RAS APIが取得できない環境では、仮想NIC名から接続状態を推測しない。未対応・取得失敗・接続なしを区別する。

### 5.2 IPv6

候補モジュール：

- `network/ipv6.rs`：アドレス属性・Lifetime・DAD状態の変換
- `network.rs`：要求されたIPv6詳細項目だけ取得

既存WMI配列の単純な文字列解析だけで取得できない属性は、IP Helper APIを使用する。アドレスと属性の対応付けはInterfaceIndex / LUIDとアドレス値を使用し、配列順だけに依存しない。

### 5.3 DNS登録設定

候補モジュール：

- `network/dns.rs`：DNS検索リスト・登録設定の読み取り
- `network.rs`：要求項目に応じた取得

レジストリ値の型と内容を検証する。REG_SZ / REG_MULTI_SZなどの型不一致を正常値として扱わない。環境変数展開や外部コマンド実行は行わない。

## 6. 共通結果・エラー

- 1つのAPIが失敗しても他の独立した取得系統を継続する。
- APIの列挙結果が空ならNotPresentとし、架空のインスタンスを生成しない。
- APIの呼び出し自体が失敗した場合はErrorまたはAccessDeniedを設定する。
- OSバージョンや機能差でAPIが使えない場合はUnsupportedとする。
- 一部アドレス・一部NICだけ取得できた場合は、取得できた値を保持し、対象項目の状態にPartialを反映する。
- 列挙値は既知値を安定した文字列へ変換し、未知値は `unknown (<数値>)` として元値を失わない。
- 無期限Lifetimeを通常の巨大な時間として表示せず、既存UIの「無期限」表現に対応する値を使用する。

## 7. InstanceId

- VPNプロファイル：RASが返す安定した識別子が利用可能ならその識別子を内部キーとし、表示値をInstanceIdに使用しない。秘密・個人情報に該当する識別子はハッシュ化または非表示化を検討する。
- VPN接続：接続列挙のセッション識別子を外部へ露出せず、調査内の連番と関連付ける。
- IPv6アドレス属性：`adapter_{index}_ipv6_{ordinal}`。同一調査内でアドレスと属性を一意に対応付ける。
- DNS設定：NIC単位は `adapter_{index}`、システム全体は `system` とする。

## 8. テスト計画

### 単体テスト

- RAS状態コードの既知値・未知値変換
- RAS列挙が空の場合
- VPNと仮想NICを名称だけで誤分類しないこと
- IPv6 Scope IDの保持
- DAD状態・アドレス種別の未知値処理
- Lifetimeの有限値・無期限値
- DNSレジストリ値の型不一致・欠落・アクセス拒否
- IP値の許可・解除とCSV保存時の再検証

### Windows実機テスト

- VPN未登録・登録済み・接続中・切断中
- Windows標準VPNとサードパーティVPN
- VPN仮想NICが存在しない／複数存在する場合
- IPv6有効・無効、複数IPv6アドレス、一時アドレス
- DHCPv6・SLAAC・固定IPv6
- DNS検索リスト複数値・未設定
- 一般ユーザー権限と管理者権限

## 9. 実装順序

1. 項目マスターと実装対象の差分を静的照合
2. DNS登録設定の読み取り実装と単体テスト
3. IPv6詳細属性のIP Helper実装と単体テスト
4. RAS読み取り専用Providerの実装と単体テスト
5. Collector・Tauri・UI・CSVの統合
6. 同意解除・CSV保存時の再検証
7. Windows 10 / 11 / Serverでの実機検証

## 10. 完了条件

- 項目マスター・Provider・Collector・UI・CSVのIDと型が一致する。
- 機微情報は既定で取得・出力されない。
- APIの戻り値・メモリ所有権・解放処理を確認できる。
- API失敗が他のNetwork取得を停止させない。
- 単体テストとWindows CIが成功する。
- Windows実機検証結果をOS別に記録する。
- READMEと開発進捗一覧の状態を同期する。

設計完了は実装完了や実機検証完了を意味しない。各段階を別々に記録する。
