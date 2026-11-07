//! GPUI + gpui-component presentation layer (`LineupWall`, `LineupVoiceDrawer`, `Settings`, `Capsule`).
//! Strictly consumes `sonori_contract::ViewModelSnapshot` and emits `sonori_contract::UserIntent`.
//! Never imports `sonori-ingest` or network clients directly.

use sonori_contract::{UserIntent, ViewModelSnapshot};

pub trait ViewProjection {
    fn render_snapshot(&mut self, snapshot: &ViewModelSnapshot) -> Vec<UserIntent>;
}
