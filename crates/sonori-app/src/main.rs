//! Sonori Rust + GPUI binary entrypoint.
//! Wires `sonori-domain`, `sonori-ingest`, `sonori-audio`, `sonori-macos-sys`, and `sonori-ui`.

use sonori_app::{CliArgs, LifecycleManager};

fn main() {
    let args = match CliArgs::parse_from(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    if let Err(e) = LifecycleManager::run(&args) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
