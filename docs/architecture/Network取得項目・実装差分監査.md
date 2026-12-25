# Network取得項目・実装差分監査

- 最終更新日：2026-12-25
- 対象ブランチ：`codex/Codex`
- 対象：`docs/data/全カテゴリ取得項目マスター.md`、Network Collector、Windows Network Provider
- 目的：設計上のNetwork項目と実際にCollectorから要求・Providerで取得できる項目の差を明確にする。

## 1. 集計結果

| 区分 | 件数 |
|---|---:|
| 項目マスターのNetwork項目 | 92 |
| Network Provider / Collectorの登録項目 | 56 |
| 未対応項目 | 36 |

この集計は項目IDの静的照合であり、実機で値が取得できる割合やテスト成功率ではない。登録済み56項目も、Windows実機での取得成功を保証しない。

## 2. 実装済みとして登録されている項目（56）

- NIC：`network_adapter_name`、`network_adapter_description`、`network_adapter_index`、`network_adapter_type`、`network_adapter_status`、`network_adapter_speed`、`network_adapter_mtu`、`network_adapter_admin_status`、`network_adapter_oper_status`、`network_adapter_virtual`
- IPv4 / IPv6：`ipv4_address`、`ipv4_prefix_length`、`ipv4_subnet_mask`、`ipv4_dhcp_enabled`、`ipv4_gateway`、`ipv6_address`、`ipv6_prefix_length`、`ipv6_gateway`
- DHCP / DNS：`dhcp_enabled`、`dhcp_server_ipv4`、`dhcp_lease_obtained`、`dhcp_lease_expires`、`dns_server_address`、`dns_suffix`、`dns_registration_enabled`
- Interface：`interface_metric_ipv4`、`interface_metric_ipv6`、`interface_forwarding`、`interface_weak_host_send`、`interface_weak_host_receive`、`interface_router_discovery`
- Proxy：`proxy_winhttp_enabled`、`proxy_user_enabled`、`proxy_auto_detect`
- Route：`route_family`、`route_destination`、`route_prefix_length`、`route_next_hop`、`route_interface_index`、`route_metric`、`route_protocol`、`route_origin`、`route_age`、`route_valid_lifetime`、`route_preferred_lifetime`、`route_is_default`
- 統計：`network_bytes_received`、`network_bytes_sent`、`network_unicast_received`、`network_unicast_sent`、`network_packets_received`、`network_packets_sent`、`network_in_errors`、`network_out_errors`、`network_in_discards`、`network_out_discards`

## 3. 未対応項目（36）

### NIC・IPv4 / IPv6

- `network_adapter_guid`
- `network_adapter_luid`
- `network_adapter_mac`
- `ipv4_apipa`
- `ipv6_scope_id`
- `ipv6_address_type`
- `ipv6_temporary`
- `ipv6_dad_state`
- `ipv6_preferred_lifetime`
- `ipv6_valid_lifetime`

### DHCP・DNS

- `dhcp_server_ipv6`
- `dhcp_domain`
- `dns_search_list`
- `dns_suffix_devolution`
- `dns_domain`

### Gateway・Route・Interface

- `gateway_address`
- `gateway_family`
- `gateway_interface_index`
- `gateway_interface_name`
- `gateway_metric`
- `gateway_is_default`
- `route_interface_luid`
- `interface_ipv6_enabled`

### Proxy・VPN・仮想アダプター

- `proxy_winhttp_server`
- `proxy_winhttp_bypass`
- `proxy_user_server`
- `proxy_user_bypass`
- `proxy_pac_url`
- `vpn_adapter_name`
- `vpn_adapter_description`
- `vpn_adapter_status`
- `vpn_adapter_ip`
- `vpn_adapter_gateway`
- `vpn_profile_name`
- `vpn_connection_state`
- `virtual_adapter_type`

## 4. DHCP項目IDの統合

項目マスターの重複3項目を廃止し、既存ID `dhcp_server_ipv4`、`dhcp_lease_obtained`、`dhcp_lease_expires` を正式IDとして維持した。Sensitive分類・同意要件・既存CSV IDは変更しない。リース日時の実機検証は未実施。

## 5. 実装上の注意

- `NetworkCollector::with_requested_items` は要求項目とProvider実装済み項目の積集合を作る。したがって、マスターに存在していてもCollectorに登録されていない項目は取得要求から除外される。
- Providerの`ITEMS`、Collectorの項目配列、メタデータ、TauriのSensitive許可判定、CSV出力許可、UIの同意制御を一貫して更新する。
- 複数値は同じNIC・アドレスの関連性を保つInstance IDを使用する。
- Sensitive項目はBasic / Standard / Fullの調査レベルだけで許可しない。個別同意と保存時の再検証を必須とする。
- VPNはプロファイルと状態の読み取りに限定し、接続・切断・設定変更を行わない。
- APIの所有メモリは対応する解放APIで解放し、失敗時にも他のNetwork取得を継続する。

## 6. 推奨実装順序

1. DHCP重複3組の項目マスター統合（完了）。
2. IPv6詳細属性をIP Helperで実装する（Scope ID、DAD状態、アドレス種別、一時アドレス、Preferred / Valid Lifetime）。
3. DNS検索リスト・サフィックスデボリューションを読み取り専用で実装する（DNS登録状態は実装済み、CI #84成功）。
4. VPNプロファイル・接続状態・アダプター情報を読み取り専用で実装する。
5. Gateway / LUID / IPv6有効状態を実装する。
6. Proxyサーバー・除外リスト・PAC URLをSensitiveとして実装し、同意制御を統合する。
7. NIC GUID / LUID / MAC、DHCPv6等を項目定義に従って追加する。
8. Provider・Collector・Tauri・UI・CSVの項目ID整合性テストを追加する。
9. Windows CIとWindows 10 / 11 / Serverの実機検証を行う。

## 7. 完了条件

- マスターの92項目すべてについて、実装・非対応・廃止のいずれかが明示されている。
- 実装済み項目はProvider / Collector / metadata / UI / CSVのID・型・Sensitivityが一致する。
- 未実装項目を実装済みと表示しない。
- Sensitive項目は取得時とCSV保存時に同意を再検証する。
- 単体テスト・Windows CI・実機検証の結果を別々に記録する。

**監査結論：現時点ではNetworkは56 / 92項目がCollector・Providerに登録済み。残り36項目は未対応であり、登録済み56項目についてもWindows実機検証は別途必要。**
