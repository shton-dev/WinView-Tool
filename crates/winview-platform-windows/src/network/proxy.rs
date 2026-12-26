//! プロキシ設定を読み取り専用で取得し、詳細文字列は要求時のみ変換する。
use super::NetworkWmiProvider;
use windows::{
    Win32::{
        Foundation::{GlobalFree, HGLOBAL},
        Networking::WinHttp::{
            WINHTTP_ACCESS_TYPE_NAMED_PROXY, WINHTTP_ACCESS_TYPE_NO_PROXY,
            WINHTTP_CURRENT_USER_IE_PROXY_CONFIG, WINHTTP_PROXY_INFO,
            WinHttpGetDefaultProxyConfiguration, WinHttpGetIEProxyConfigForCurrentUser,
        },
    },
    core::PWSTR,
};
use winview_core::{CollectedItem, ErrorDomain, ProviderId, ProviderRequest, TypedValue};

struct ProxyStrings<const N: usize>([PWSTR; N]);

impl<const N: usize> Drop for ProxyStrings<N> {
    fn drop(&mut self) {
        for string in &self.0 {
            if !string.is_null() {
                unsafe {
                    let _ = GlobalFree(Some(HGLOBAL(string.0.cast())));
                }
            }
        }
    }
}

fn text(pointer: PWSTR) -> Result<Option<TypedValue>, String> {
    if pointer.is_null() {
        return Ok(None);
    }
    let value = unsafe { pointer.to_string() }
        .map_err(|_| "プロキシ設定の文字列形式が不正です".to_string())?;
    Ok((!value.is_empty()).then_some(TypedValue::String(value)))
}

fn system_proxy(ids: &[&str]) -> Result<Vec<Result<Option<TypedValue>, String>>, String> {
    let mut config = WINHTTP_PROXY_INFO::default();
    let status = unsafe { WinHttpGetDefaultProxyConfiguration(&mut config) };
    let _strings = ProxyStrings([config.lpszProxy, config.lpszProxyBypass]);
    status.map_err(|e| format!("WinHttpGetDefaultProxyConfiguration: {}", e.code()))?;
    Ok(ids
        .iter()
        .map(|id| match *id {
            "proxy_winhttp_enabled" => match config.dwAccessType {
                WINHTTP_ACCESS_TYPE_NO_PROXY => Ok(Some(TypedValue::Boolean(false))),
                WINHTTP_ACCESS_TYPE_NAMED_PROXY => Ok(Some(TypedValue::Boolean(true))),
                other => Err(format!("未対応のWinHTTPアクセス種別: {}", other.0)),
            },
            "proxy_winhttp_server" => text(config.lpszProxy),
            "proxy_winhttp_bypass" => text(config.lpszProxyBypass),
            _ => unreachable!("system proxy item"),
        })
        .collect())
}

fn user_proxy(ids: &[&str]) -> Result<Vec<Result<Option<TypedValue>, String>>, String> {
    let mut config = WINHTTP_CURRENT_USER_IE_PROXY_CONFIG::default();
    let status = unsafe { WinHttpGetIEProxyConfigForCurrentUser(&mut config) };
    let _strings = ProxyStrings([
        config.lpszProxy,
        config.lpszProxyBypass,
        config.lpszAutoConfigUrl,
    ]);
    status.map_err(|e| format!("WinHttpGetIEProxyConfigForCurrentUser: {}", e.code()))?;
    Ok(ids
        .iter()
        .map(|id| match *id {
            "proxy_user_enabled" => Ok(Some(TypedValue::Boolean(
                !config.lpszProxy.is_null() && unsafe { *config.lpszProxy.0 != 0 },
            ))),
            "proxy_auto_detect" => Ok(Some(TypedValue::Boolean(config.fAutoDetect.as_bool()))),
            "proxy_user_server" => text(config.lpszProxy),
            "proxy_user_bypass" => text(config.lpszProxyBypass),
            "proxy_pac_url" => text(config.lpszAutoConfigUrl),
            _ => unreachable!("user proxy item"),
        })
        .collect())
}

pub(super) fn collect(
    items: &mut Vec<CollectedItem>,
    request: &ProviderRequest,
    provider: &ProviderId,
    at: &str,
) {
    type ProxyResults = Vec<Result<Option<TypedValue>, String>>;
    type ProxyQuery = fn(&[&str]) -> Result<ProxyResults, String>;
    let groups: [(&[&str], ProxyQuery); 2] = [
        (
            &[
                "proxy_winhttp_enabled",
                "proxy_winhttp_server",
                "proxy_winhttp_bypass",
            ],
            system_proxy,
        ),
        (
            &[
                "proxy_user_enabled",
                "proxy_auto_detect",
                "proxy_user_server",
                "proxy_user_bypass",
                "proxy_pac_url",
            ],
            user_proxy,
        ),
    ];
    for (supported, query) in groups {
        let ids: Vec<_> = request
            .item_ids
            .iter()
            .map(|item| item.as_str())
            .filter(|id| supported.contains(id))
            .collect();
        if ids.is_empty() {
            continue;
        }
        let results = query(&ids).unwrap_or_else(|error| vec![Err(error); ids.len()]);
        for (id, result) in ids.into_iter().zip(results) {
            let (value, error) = match result {
                Ok(value) => (value, None),
                Err(error) => (None, Some(error)),
            };
            let mut item =
                NetworkWmiProvider::make_item(id, None, value, error.as_deref(), provider, at);
            if let Some(error) = item.error.as_mut() {
                error.code = "NETWORK_PROXY_QUERY_FAILED".into();
                error.domain = ErrorDomain::Win32;
                error.message_key = "collection.proxy_query_failed".into();
            }
            items.push(item);
        }
    }
}
