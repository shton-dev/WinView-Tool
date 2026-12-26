//! Windows標準RASのプロファイル名と接続状態のみを読み取る。
use super::NetworkWmiProvider;
use windows::{
    Win32::NetworkManagement::Rras::{
        RASCONNSTATUSW, RASCONNW, RASCS_Connected, RASCS_Disconnected, RASENTRYNAMEW, RASENTRYW,
        RASET_Vpn, RasEnumConnectionsW, RasEnumEntriesW, RasGetConnectStatusW,
        RasGetEntryPropertiesW,
    },
    core::PCWSTR,
};
use winview_core::{
    CollectedItem, ErrorDomain, InstanceId, ProviderId, ProviderRequest, TypedValue,
};

const BUFFER_TOO_SMALL: u32 = 603;
const MAX_BUFFER_BYTES: usize = 16 * 1024 * 1024;

fn wide_string(value: &[u16]) -> Option<String> {
    let end = value.iter().position(|&unit| unit == 0)?;
    String::from_utf16(&value[..end]).ok()
}

fn enumerate<T: Default + Clone>(
    mut query: impl FnMut(*mut T, &mut u32, &mut u32) -> u32,
    initialize: impl Fn(&mut T, u32),
) -> Result<Vec<T>, String> {
    let size = std::mem::size_of::<T>();
    let mut bytes = size as u32;
    for _ in 0..4 {
        if bytes as usize > MAX_BUFFER_BYTES {
            return Err("RAS enumeration buffer too large".into());
        }
        let mut rows = vec![T::default(); (bytes as usize).div_ceil(size).max(1)];
        bytes = (rows.len() * size) as u32;
        initialize(&mut rows[0], size as u32);
        let mut count = 0;
        let status = query(rows.as_mut_ptr(), &mut bytes, &mut count);
        if status == BUFFER_TOO_SMALL {
            continue;
        }
        if status != 0 {
            return Err(format!("RAS enumeration failed: {status}"));
        }
        if count as usize > rows.len() {
            return Err("Invalid RAS enumeration count".into());
        }
        rows.truncate(count as usize);
        return Ok(rows);
    }
    Err("RAS enumeration size changed repeatedly".into())
}

fn profiles() -> Result<Vec<Result<String, String>>, String> {
    let entries = enumerate::<RASENTRYNAMEW>(
        |rows, bytes, count| unsafe {
            RasEnumEntriesW(PCWSTR::null(), PCWSTR::null(), Some(rows), bytes, count)
        },
        |row, size| row.dwSize = size,
    )?;
    let mut result = Vec::new();
    for entry in entries {
        let name = entry.szEntryName;
        let phonebook = entry.szPhonebookPath;
        let mut info = RASENTRYW {
            dwSize: std::mem::size_of::<RASENTRYW>() as u32,
            ..Default::default()
        };
        let mut bytes = info.dwSize;
        // 接続情報はOSバッファに返るが、VPN種別以外は解析・保存しない。
        let status = unsafe {
            RasGetEntryPropertiesW(
                PCWSTR(phonebook.as_ptr()),
                PCWSTR(name.as_ptr()),
                Some(&mut info),
                &mut bytes,
                None,
                None,
            )
        };
        if status != 0 {
            result.push(Err(format!("RasGetEntryPropertiesW failed: {status}")));
            continue;
        }
        if info.dwType == RASET_Vpn {
            result.push(wide_string(&name).ok_or_else(|| "Invalid VPN profile name".into()));
        }
    }
    Ok(result)
}

fn connections() -> Result<Vec<Result<String, String>>, String> {
    let connections = enumerate::<RASCONNW>(
        |rows, bytes, count| unsafe { RasEnumConnectionsW(Some(rows), bytes, count) },
        |row, size| row.dwSize = size,
    )?;
    let mut result = Vec::new();
    for connection in connections {
        let device_type = connection.szDeviceType;
        if !wide_string(&device_type).is_some_and(|kind| kind.eq_ignore_ascii_case("vpn")) {
            continue;
        }
        let mut status = RASCONNSTATUSW {
            dwSize: std::mem::size_of::<RASCONNSTATUSW>() as u32,
            ..Default::default()
        };
        let handle = connection.hrasconn;
        let code = unsafe { RasGetConnectStatusW(handle, &mut status) };
        if code != 0 {
            result.push(Err(format!("RasGetConnectStatusW failed: {code}")));
            continue;
        }
        if status.dwError != 0 {
            let error = status.dwError;
            result.push(Err(format!("RAS connection error: {error}")));
            continue;
        }
        let state = status.rasconnstate;
        let text = if state == RASCS_Connected {
            "connected".into()
        } else if state == RASCS_Disconnected {
            "disconnected".into()
        } else {
            format!("state_{}", state.0)
        };
        result.push(Ok(text));
    }
    Ok(result)
}

pub(super) fn collect(
    items: &mut Vec<CollectedItem>,
    request: &ProviderRequest,
    provider: &ProviderId,
    at: &str,
) {
    for id in request.item_ids.iter().map(|id| id.as_str()) {
        let (result, prefix) = match id {
            "vpn_profile_name" => (profiles(), "vpn_profile"),
            "vpn_connection_state" => (connections(), "vpn_connection"),
            _ => continue,
        };
        let rows = match result {
            Ok(rows) if !rows.is_empty() => rows,
            Ok(_) => {
                items.push(NetworkWmiProvider::make_item(
                    id, None, None, None, provider, at,
                ));
                continue;
            }
            Err(error) => {
                let mut item =
                    NetworkWmiProvider::make_item(id, None, None, Some(&error), provider, at);
                if let Some(error) = item.error.as_mut() {
                    error.domain = ErrorDomain::Win32;
                    error.code = "NETWORK_RAS_QUERY_FAILED".into();
                }
                items.push(item);
                continue;
            }
        };
        for (index, row) in rows.into_iter().enumerate() {
            let (value, error) = match row {
                Ok(text) => (Some(TypedValue::String(text)), None),
                Err(error) => (None, Some(error)),
            };
            let mut item = NetworkWmiProvider::make_item(
                id,
                Some(InstanceId::new(format!("{prefix}_{}", index + 1)).unwrap()),
                value,
                error.as_deref(),
                provider,
                at,
            );
            if let Some(error) = item.error.as_mut() {
                error.domain = ErrorDomain::Win32;
                error.code = "NETWORK_RAS_QUERY_FAILED".into();
            }
            items.push(item);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_string_requires_termination_and_valid_utf16() {
        assert_eq!(wide_string(&[65, 0, 66]).as_deref(), Some("A"));
        assert_eq!(wide_string(&[65]), None);
        assert_eq!(wide_string(&[0xd800, 0]), None);
    }

    #[test]
    fn enumeration_retries_when_buffer_grows() {
        let mut calls = 0;
        let rows = enumerate::<u32>(
            |_, bytes, count| {
                calls += 1;
                if calls == 1 {
                    *bytes = 8;
                    BUFFER_TOO_SMALL
                } else {
                    *count = 2;
                    0
                }
            },
            |_, _| {},
        )
        .unwrap();
        assert_eq!(calls, 2);
        assert_eq!(rows.len(), 2);
    }
}
