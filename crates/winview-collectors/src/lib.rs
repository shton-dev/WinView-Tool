//! カテゴリ別Collector実装。
//! Collectorは取得対象の選定とProvider呼び出しを担当し、Windows APIの詳細を持たない。

pub mod pc;
pub mod cpu;

pub fn collectors_status() -> &'static str { "WinView Collectors ready" }
