//! Sonori Rust + GPUI binary entrypoint.
//! Wires `sonori-domain`, `sonori-ingest`, `sonori-audio`, `sonori-macos-sys`, and `sonori-ui`.

use sonori_contract::CoreReducer;
use sonori_domain::CoreState;

fn main() {
    let state = CoreState::default();
    let snap = state.snapshot();
    if std::env::args().any(|a| a == "--version-json") {
        println!(
            "{}",
            serde_json::to_string(&snap).expect("serialize snapshot")
        );
    }
}
