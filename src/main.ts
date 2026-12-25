import "./style.css";
import { invoke } from "@tauri-apps/api/core";

type TypedValue = { type: string; value: unknown };
type CollectionError = { code: string; message_key: string; detail?: string | null };
type CollectedItem = {
  category_id: string;
  item_id: string;
  instance_id: string | null;
  value: TypedValue | null;
  status: string;
  source: string;
  collected_at: string;
  duration_ms: number | null;
  error: CollectionError | null;
};

const app = document.querySelector<HTMLDivElement>("#app");
if (!app) throw new Error("アプリケーションのルート要素が見つかりません。");

app.innerHTML = `
  <main class="shell">
    <header class="header">
      <div>
        <p class="eyebrow">WINDOWS SYSTEM INFORMATION & DIAGNOSTICS</p>
        <h1>WinView Tool</h1>
        <p class="subtitle">Windows総合調査ツール</p>
      </div>
      <span class="version">開発版 0.1.0</span>
    </header>

    <section class="toolbar" aria-label="調査カテゴリ">
      <div class="tabs" role="tablist" aria-label="調査カテゴリ">
        <button class="tab active" type="button" data-category="pc" role="tab" aria-selected="true">PC情報</button>
        <button class="tab" type="button" data-category="cpu" role="tab" aria-selected="false">CPU</button>
        <button class="tab" type="button" data-category="network" role="tab" aria-selected="false">Network</button>
      </div>
      <div class="toolbar-actions">
        <label for="collection-level">調査レベル</label>
        <select id="collection-level">
          <option value="basic">Basic</option>
          <option value="standard" selected>Standard</option>
          <option value="full">Full</option>
        </select>
        <button id="collect-button" class="primary-button" type="button">調査開始</button>
        <button id="export-button" class="secondary-button" type="button" disabled>CSV保存</button>
      </div>
    </section>

    <section id="network-sensitive-panel" class="network-sensitive-panel" hidden>
      <label><input id="include-sensitive-routes" type="checkbox"> ルート宛先・次ホップのIPアドレスも取得する</label>
      <label><input id="include-sensitive-addresses" type="checkbox"> IPv4・IPv6アドレス、DNSサーバー、ゲートウェイ、DHCPサーバーのIPアドレスも取得する</label>
      <p>IPアドレスは機微情報です。許可した種類だけ取得し、調査結果とCSVに含めます。チェック解除や別カテゴリへの切替時に該当情報を破棄します。保存済みCSVは変更しません。</p>
    </section>

    <section class="status-panel" aria-live="polite">
      <div>
        <h2 id="category-title">PC情報</h2>
        <p id="category-description">Windows、ハードウェア、メモリ、ストレージ、ディスプレイ、電源情報を調査します。</p>
      </div>
      <output id="runtime-status">Rustとの接続を確認中...</output>
    </section>

    <section class="results-panel">
      <div class="results-heading">
        <h2>調査結果</h2>
        <span id="result-count">未調査</span>
      </div>
      <div class="table-wrap">
        <table>
          <thead><tr><th>項目</th><th>インスタンス</th><th>値</th><th>状態</th><th>取得元</th></tr></thead>
          <tbody id="results-body">
            <tr><td class="empty" colspan="5">「調査開始」を押すと結果が表示されます。</td></tr>
          </tbody>
        </table>
      </div>
    </section>
    <footer>取得は読み取り専用です。設定変更や外部通信は行いません。</footer>
  </main>
`;

const status = document.querySelector<HTMLOutputElement>("#runtime-status");
const button = document.querySelector<HTMLButtonElement>("#collect-button");
const body = document.querySelector<HTMLTableSectionElement>("#results-body");
const count = document.querySelector<HTMLSpanElement>("#result-count");
const title = document.querySelector<HTMLHeadingElement>("#category-title");
const description = document.querySelector<HTMLParagraphElement>("#category-description");
const tabs = [...document.querySelectorAll<HTMLButtonElement>("[data-category]")];
const levelSelect = document.querySelector<HTMLSelectElement>("#collection-level");
const exportButton = document.querySelector<HTMLButtonElement>("#export-button");
const networkSensitivePanel = document.querySelector<HTMLElement>("#network-sensitive-panel");
const includeSensitiveRoutes = document.querySelector<HTMLInputElement>("#include-sensitive-routes");

const includeSensitiveAddresses = document.querySelector<HTMLInputElement>("#include-sensitive-addresses");

let currentCategory = "pc";
let currentLevel = "standard";
let isCollecting = false;
let isExporting = false;
let routeConsentRevision = 0;
let addressConsentRevision = 0;
const sensitiveAddressIds = new Set(["ipv4_address", "ipv6_address", "ipv4_gateway", "ipv6_gateway", "dns_server_address", "gateway_address", "ipv4_dhcp_server", "dhcp_server_ipv4"]);
const resultsByCategory = new Map<string, CollectedItem[]>();

const categoryInfo: Record<string, { title: string; description: string }> = {
  pc: { title: "PC情報", description: "Windows、ハードウェア、メモリ、ストレージ、ディスプレイ、電源情報を調査します。" },
  cpu: { title: "CPU", description: "CPUパッケージ、メーカー、コア数、クロック、キャッシュ、仮想化支援情報を調査します。" },
  network: { title: "Network", description: "ネットワークアダプター、リンク状態、MTU、DHCPなどの基本構成を読み取り専用で調査します。" },
};

const labels: Record<string, string> = {
  os_name: "OS名称", os_edition: "OSエディション", os_version: "OSバージョン",
  os_build: "OSビルド", os_build_revision: "OSビルド改訂", os_install_date: "インストール日時",
  os_last_boot: "最終起動日時", os_architecture: "OSアーキテクチャ", computer_name: "コンピューター名",
  system_processor_count: "論理プロセッサ数", os_uptime: "稼働時間",
  manufacturer: "システム製造元", model: "システムモデル", system_type: "システム種別",
  bios_manufacturer: "BIOSメーカー", bios_version: "BIOSバージョン", bios_release_date: "BIOSリリース日時",
  memory_total: "物理メモリ合計", memory_available: "利用可能メモリ", memory_used: "使用中メモリ",
  memory_load: "メモリ使用率", drive_letter: "ドライブ", drive_label: "ボリュームラベル",
  drive_type: "ドライブ種別", drive_filesystem: "ファイルシステム", drive_total: "容量",
  drive_free: "空き容量", drive_used: "使用容量", drive_usage: "使用率", drive_ready: "利用可能",
  display_name: "モニター名", display_resolution: "解像度", display_refresh_rate: "リフレッシュレート",
  display_adapter: "ディスプレイアダプター", gpu_name: "GPU名", gpu_vendor: "GPUメーカー",
  gpu_driver_version: "GPUドライバー", power_source: "電源状態", battery_present: "バッテリー搭載",
  battery_status: "バッテリー状態", battery_percent: "バッテリー残量",
  battery_full_capacity: "満充電容量", battery_design_capacity: "設計容量",
  system_boot_mode: "起動方式", system_hypervisor: "ハイパーバイザー検出",
  network_adapter_name: "ネットワークアダプター名", network_adapter_description: "ネットワークアダプター説明",
  network_adapter_index: "インターフェースIndex", network_adapter_type: "アダプター種別",
  network_adapter_status: "接続状態", network_adapter_speed: "リンク速度", network_adapter_mtu: "MTU",
  network_adapter_admin_status: "管理状態", network_adapter_oper_status: "動作状態",
  network_adapter_virtual: "仮想アダプター", ipv4_prefix_length: "IPv4プレフィックス長",
  ipv4_subnet_mask: "IPv4サブネットマスク", ipv4_dhcp_enabled: "IPv4 DHCP有効",
  dhcp_enabled: "DHCP有効", dns_suffix: "DNSサフィックス",
  ipv4_address: "IPv4アドレス", ipv6_address: "IPv6アドレス", ipv4_gateway: "IPv4ゲートウェイ", ipv6_gateway: "IPv6ゲートウェイ", dns_server_address: "DNSサーバー", gateway_address: "ゲートウェイアドレス",
  interface_metric_ipv4: "IPv4インターフェースメトリック", interface_metric_ipv6: "IPv6インターフェースメトリック",
  ipv4_dhcp_lease_start: "IPv4 DHCPリース取得日時", ipv4_dhcp_lease_end: "IPv4 DHCPリース有効期限",
  dhcp_lease_obtained: "DHCPリース取得日時", dhcp_lease_expires: "DHCPリース有効期限",
  interface_forwarding: "IP転送有効", interface_weak_host_send: "Weak Host送信有効", interface_weak_host_receive: "Weak Host受信有効", interface_router_discovery: "ルーター探索設定",
  network_bytes_received: "受信バイト数", network_bytes_sent: "送信バイト数", network_unicast_received: "受信ユニキャスト数", network_unicast_sent: "送信ユニキャスト数", network_packets_received: "受信パケット数", network_packets_sent: "送信パケット数", network_in_errors: "受信エラー数", network_out_errors: "送信エラー数", network_in_discards: "受信破棄数", network_out_discards: "送信破棄数",
  ipv6_prefix_length: "IPv6プレフィックス長", ipv6_scope_id: "IPv6スコープID", ipv6_dad_state: "IPv6重複アドレス検出状態", ipv6_preferred_lifetime: "IPv6優先有効期間", ipv6_valid_lifetime: "IPv6有効期間", dns_search_list: "DNS検索サフィックス", dns_registration_enabled: "DNS動的登録有効", ipv4_dhcp_server: "IPv4 DHCPサーバー", dhcp_server_ipv4: "DHCPサーバー IPv4",
  proxy_winhttp_enabled: "WinHTTPプロキシ有効",
  proxy_user_enabled: "ユーザープロキシ有効", proxy_auto_detect: "プロキシ自動検出有効",
  route_family: "経路アドレスファミリー", route_destination: "経路宛先", route_prefix_length: "宛先プレフィックス長",
  route_next_hop: "次ホップ", route_interface_index: "経路インターフェースIndex", route_metric: "ルートメトリック",
  route_protocol: "ルートプロトコル", route_origin: "ルート由来", route_age: "経路経過時間",
  route_valid_lifetime: "有効Lifetime", route_preferred_lifetime: "優先Lifetime", route_is_default: "デフォルトルート",
  cpu_name: "CPU名称", cpu_vendor: "CPUベンダーID", cpu_vendor_name: "CPUメーカー",
  cpu_architecture: "CPUアーキテクチャ", cpu_socket: "CPUソケット", cpu_package_count: "CPUパッケージ数",
  cpu_physical_cores: "物理コア数", cpu_logical_processors: "論理プロセッサ数",
  cpu_max_clock: "最大クロック", cpu_current_clock: "現在クロック",
  cpu_l2_cache: "L2キャッシュ", cpu_l3_cache: "L3キャッシュ",
  cpu_virtualization_supported: "仮想化支援", cpu_virtualization_enabled: "Firmware仮想化設定",
};

const statusLabels: Record<string, string> = {
  success: "成功", partial: "一部取得", unavailable: "利用不可", access_denied: "アクセス拒否",
  unsupported: "非対応", not_present: "対象なし", not_applicable: "該当なし",
  timed_out: "タイムアウト", cancelled: "キャンセル", error: "エラー",
};

function valueText(item: CollectedItem): string {
  if (!item.value) return "—";
  const value = item.value.value;
  if (item.value.type === "version" && typeof value === "object" && value !== null && "display" in value) {
    return typeof value.display === "string" ? value.display : "—";
  }
  if (item.value.type === "boolean") return value === true ? "はい" : value === false ? "いいえ" : "—";
  if (item.value.type === "bytes" && typeof value === "number") return `${new Intl.NumberFormat("ja-JP").format(value)} byte`;
  if (item.value.type === "duration_ms" && typeof value === "number") {
    if ((item.item_id === "route_valid_lifetime" || item.item_id === "route_preferred_lifetime" || item.item_id === "ipv6_valid_lifetime" || item.item_id === "ipv6_preferred_lifetime") && value === 4_294_967_295_000) return "無期限";
    return `${new Intl.NumberFormat("ja-JP").format(value)} ms`;
  }
  if (typeof value === "number") return new Intl.NumberFormat("ja-JP", { maximumFractionDigits: 2 }).format(value);
  return String(value);
}

function renderResults(items: CollectedItem[]): void {
  if (!body || !count) return;
  body.replaceChildren();
  const ok = items.filter(item => item.status === "success").length;
  const partial = items.filter(item => item.status === "partial").length;
  count.textContent = `${items.length} 項目 / 成功 ${ok} / 一部取得 ${partial}`;
  if (items.length === 0) {
    const row = body.insertRow();
    const cell = row.insertCell();
    cell.colSpan = 5;
    cell.className = "empty";
    cell.textContent = "取得結果がありません。";
    return;
  }

  for (const item of items) {
    const row = body.insertRow();
    const cells = Array.from({ length: 5 }, () => row.insertCell());
    cells[0].textContent = labels[item.item_id] ?? item.item_id;
    cells[1].textContent = item.instance_id ?? "—";
    cells[2].textContent = valueText(item);
    cells[3].textContent = statusLabels[item.status] ?? item.status;
    cells[3].className = `status status-${item.status}`;
    cells[4].textContent = item.source;
    if (item.error?.detail) cells[3].title = item.error.detail;
  }
}

function withoutSensitiveRoutes(items: CollectedItem[]): CollectedItem[] {
  return items.filter(item => item.item_id !== "route_destination" && item.item_id !== "route_next_hop");
}

function revokeRouteConsent(): void {
  routeConsentRevision += 1;
  if (includeSensitiveRoutes) includeSensitiveRoutes.checked = false;
  const stored = resultsByCategory.get("network");
  if (stored) resultsByCategory.set("network", withoutSensitiveRoutes(stored));
  if (currentCategory === "network") renderResults(resultsByCategory.get("network") ?? []);
  updateExportButton();
}

function withoutSensitiveAddresses(items: CollectedItem[]): CollectedItem[] {
  return items.filter(item => !sensitiveAddressIds.has(item.item_id));
}

function revokeAddressConsent(): void {
  addressConsentRevision += 1;
  if (includeSensitiveAddresses) includeSensitiveAddresses.checked = false;
  const stored = resultsByCategory.get("network");
  if (stored) resultsByCategory.set("network", withoutSensitiveAddresses(stored));
  if (currentCategory === "network") renderResults(resultsByCategory.get("network") ?? []);
  updateExportButton();
}

function setCategory(category: string): void {
  if (isExporting || !Object.hasOwn(categoryInfo, category)) return;
  if (category !== "network" && currentCategory === "network") {
    revokeRouteConsent();
    revokeAddressConsent();
  }
  currentCategory = category;
  const info = categoryInfo[category];
  if (title) title.textContent = info.title;
  if (description) description.textContent = info.description;
  for (const tab of tabs) {
    const selected = tab.dataset.category === category;
    tab.classList.toggle("active", selected);
    tab.setAttribute("aria-selected", String(selected));
  }
  if (networkSensitivePanel) networkSensitivePanel.hidden = category !== "network";
  renderResults(resultsByCategory.get(category) ?? []);
  updateExportButton();
}

async function collect(): Promise<void> {
  if (!button || !status || isCollecting || isExporting) return;
  isCollecting = true;
  updateExportButton();
  button.textContent = "調査中...";
  status.textContent = "情報を取得しています...";
  status.dataset.state = "working";
  const requestedCategory = currentCategory;
  currentLevel = levelSelect?.value ?? "standard";
  const requestedLevel = currentLevel;
  const consentRevision = routeConsentRevision;
  const addressRevision = addressConsentRevision;
  const addressConsent = requestedCategory === "network" && includeSensitiveAddresses?.checked === true;
  const routeConsent = requestedCategory === "network" && includeSensitiveRoutes?.checked === true;
  try {
    const items = await invoke<CollectedItem[]>("collect_category", {
      categoryId: requestedCategory,
      collectionLevel: requestedLevel,
      includeSensitiveRoutes: routeConsent,
      includeSensitiveAddresses: addressConsent,
    });
    let retained = requestedCategory === "network" && (!routeConsent || consentRevision !== routeConsentRevision)
      ? withoutSensitiveRoutes(items) : items;
    if (requestedCategory === "network" && (!addressConsent || addressRevision !== addressConsentRevision)) {
      retained = withoutSensitiveAddresses(retained);
    }
    resultsByCategory.set(requestedCategory, retained);
    if (currentCategory === requestedCategory) renderResults(retained);
    updateExportButton();
    const failed = retained.filter(item => item.status !== "success").length;
    status.textContent = `${categoryInfo[requestedCategory].title} 調査完了: ${retained.length} 件（未取得・一部取得 ${failed} 件）`;
    status.dataset.state = failed === 0 && retained.length > 0 ? "success" : "working";
  } catch (error) {
    status.textContent = `調査に失敗しました: ${String(error)}`;
    status.dataset.state = "error";
  } finally {
    isCollecting = false;
    button.disabled = false;
    button.textContent = "調査開始";
    updateExportButton();
  }
}


function updateExportButton(): void {
  if (button) button.disabled = isCollecting || isExporting;
  if (includeSensitiveRoutes) includeSensitiveRoutes.disabled = isExporting;
  if (includeSensitiveAddresses) includeSensitiveAddresses.disabled = isExporting;
  for (const tab of tabs) tab.disabled = isExporting;
  if (exportButton) {
    const hasItems = [...resultsByCategory.values()].some(items => items.length > 0);
    exportButton.disabled = !hasItems || isExporting || isCollecting;
  }
}

async function exportResults(): Promise<void> {
  if (!exportButton || isExporting || isCollecting) return;
  const allItems = [...resultsByCategory.values()].flat();
  if (allItems.length === 0) return;

  isExporting = true;
  updateExportButton();
  exportButton.textContent = "保存中...";
  if (status) {
    status.textContent = "CSVを準備しています...";
    status.dataset.state = "working";
  }
  try {
    const savedPath = await invoke<string | null>("export_csv", { items: allItems });
    if (status) {
      status.textContent = savedPath ? `CSVを保存しました: ${savedPath}` : "CSV保存をキャンセルしました。";
      status.dataset.state = savedPath ? "success" : "working";
    }
  } catch (error) {
    if (status) {
      status.textContent = `CSV保存に失敗しました: ${String(error)}`;
      status.dataset.state = "error";
    }
  } finally {
    isExporting = false;
    exportButton.textContent = "CSV保存";
    updateExportButton();
  }
}

for (const tab of tabs) {
  tab.addEventListener("click", () => setCategory(tab.dataset.category ?? "pc"));
}
includeSensitiveRoutes?.addEventListener("change", () => {
  if (!includeSensitiveRoutes.checked) revokeRouteConsent();
});
includeSensitiveAddresses?.addEventListener("change", () => {
  if (!includeSensitiveAddresses.checked) revokeAddressConsent();
});
button?.addEventListener("click", () => void collect());
exportButton?.addEventListener("click", () => void exportResults());

if (status) {
  void invoke<string>("app_status")
    .then(message => {
      status.textContent = message;
      status.dataset.state = "success";
    })
    .catch(() => {
      status.textContent = "Rustとの接続を確認できませんでした。Tauriアプリとして起動してください。";
      status.dataset.state = "error";
    });
}
