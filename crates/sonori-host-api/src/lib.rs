pub mod projection;
pub mod snapshot;
pub mod snapshot_lineup;
pub mod snapshot_settings;
pub mod state;

pub use projection::{project_workbench, DEFAULT_SYSTEM_VOICE};
pub use snapshot::*;
pub use snapshot_lineup::*;
pub use snapshot_settings::*;
pub use state::*;

pub const SONORI_HOST_API_VERSION: u32 = 1;
pub const SONORI_STATUS_OK: i32 = 0;
pub const SONORI_STATUS_ERR_NULL_PTR: i32 = -1;
pub const SONORI_STATUS_ERR_UTF8: i32 = -2;
pub const SONORI_STATUS_ERR_JSON: i32 = -3;
pub const SONORI_STATUS_ERR_PANIC: i32 = -4;
