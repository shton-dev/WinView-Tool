//! WinView ToolのWindows非依存コア。
//! OS固有処理・Tauri・CSVライブラリへの依存を持たない。

pub mod collection;
pub mod error;
pub mod ids;
pub mod metadata;
pub mod models;
pub mod provider;

pub use collection::{CollectionSession, SessionError};
pub use error::{CollectionErrorInfo, ErrorDomain, ModelError};
pub use ids::{CategoryId, CollectorId, InstanceId, ItemId, ProviderId};
pub use metadata::{Cardinality, DataType, ItemDefinition, TypedValue, VersionValue};
pub use models::{CollectedItem, CollectionStatus};
pub use provider::{
    Provider, ProviderCapabilities, ProviderContext, ProviderError, ProviderRegistry,
    ProviderRequest, ProviderResponse,
};

/// コア層の初期化確認用。
pub fn core_status() -> &'static str {
    "WinView Core ready"
}
