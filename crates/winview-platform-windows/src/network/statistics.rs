//! IP Helperが返すインターフェース単位の累積カウンター。
use super::NetworkWmiProvider;
use std::ptr;
use windows::Win32::{
    Foundation::{ERROR_NOT_FOUND, ERROR_SUCCESS},
    NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_ROW2, MIB_IF_TABLE2},
};
use winview_core::{
    CollectedItem, ErrorDomain, InstanceId, ProviderId, ProviderRequest, TypedValue,
};

struct Table(*mut MIB_IF_TABLE2);
impl Drop for Table {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { FreeMibTable(self.0.cast()) };
        }
    }
}

fn counter(id: &str, row: &MIB_IF_ROW2) -> Option<u64> {
    match id {
        "network_bytes_received" => Some(row.InOctets),
        "network_bytes_sent" => Some(row.OutOctets),
        "network_unicast_received" => Some(row.InUcastPkts),
        "network_unicast_sent" => Some(row.OutUcastPkts),
        "network_packets_received" => row.InUcastPkts.checked_add(row.InNUcastPkts),
        "network_packets_sent" => row.OutUcastPkts.checked_add(row.OutNUcastPkts),
        "network_in_errors" => Some(row.InErrors),
        "network_out_errors" => Some(row.OutErrors),
        "network_in_discards" => Some(row.InDiscards),
        "network_out_discards" => Some(row.OutDiscards),
        _ => None,
    }
}

pub(super) fn collect(
    items: &mut Vec<CollectedItem>,
    request: &ProviderRequest,
    provider: &ProviderId,
    at: &str,
) {
    let ids: Vec<_> = request
        .item_ids
        .iter()
        .map(|id| id.as_str())
        .filter(|id| id.starts_with("network_") && !id.starts_with("network_adapter_"))
        .collect();
    if ids.is_empty() {
        return;
    }
    let mut raw = ptr::null_mut();
    let status = unsafe { GetIfTable2(&mut raw) };
    let table = Table(raw);
    let rows = if status == ERROR_SUCCESS && !raw.is_null() {
        // Tableの可変長部分はFreeMibTableまで有効。構造体のパディングを含む先頭位置を使う。
        unsafe {
            let first = ptr::addr_of!((*table.0).Table).cast::<MIB_IF_ROW2>();
            std::slice::from_raw_parts(first, (*table.0).NumEntries as usize)
        }
    } else {
        &[]
    };
    for id in ids {
        if rows.is_empty() {
            let detail = (status != ERROR_SUCCESS && status != ERROR_NOT_FOUND)
                .then(|| format!("GetIfTable2 failed: {status:?}"));
            let mut item =
                NetworkWmiProvider::make_item(id, None, None, detail.as_deref(), provider, at);
            if let Some(error) = item.error.as_mut() {
                error.code = "NETWORK_STATISTICS_QUERY_FAILED".into();
                error.domain = ErrorDomain::Win32;
                error.message_key = "collection.statistics_query_failed".into();
            }
            items.push(item);
        }
        for row in rows {
            let instance = InstanceId::new(format!("interface_{}", row.InterfaceIndex)).unwrap();
            let value = counter(id, row).map(TypedValue::UInt64);
            items.push(NetworkWmiProvider::make_item(
                id,
                Some(instance),
                value,
                None,
                provider,
                at,
            ));
        }
    }
}
