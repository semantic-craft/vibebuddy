//! Pure in-memory domain state machine for Sonori.
//!
//! Zero I/O, zero network, zero UI dependencies. All transitions are deterministic
//! pure functions over value types defined in `sonori-contract`.

pub mod bulletin;
pub mod reducer;
pub mod settings;
pub mod speaker;

#[cfg(test)]
mod tests_bulletin;
#[cfg(test)]
mod tests_delivery;
#[cfg(test)]
mod tests_state;

pub use bulletin::{project_title_for_speaker, BulletinBoard, BulletinPartition, BulletinSlip};
pub use reducer::{CoreState, EphemeralInbox};
pub use settings::{
    is_platform_enabled, is_platform_id_enabled, platform_awaits_opt_in, set_platform_enabled,
    DomainSettings, CURRENT_SCHEMA_VERSION,
};
pub use speaker::{dropped_report_ids, is_protected_speaker, ordered_reports, RetainedReport};
