//! Standalone OTLP/HTTP listener with SQLite persistence (no Tauri window).
//!
//! ```bash
//! cargo run --example otlp_listen --manifest-path apps/desktop/src-tauri/Cargo.toml
//! ```
//!
//! DB file: `./debrix-otlp-listen.db` in the current working directory.

use debrix_lib::db::Db;
use debrix_lib::otlp::{serve, IngestState, DEFAULT_ADDR};
use std::net::SocketAddr;
use std::path::PathBuf;

#[tokio::main]
async fn main() {
    let addr: SocketAddr = DEFAULT_ADDR.parse().expect("valid DEFAULT_ADDR");
    let db_path = PathBuf::from("debrix-otlp-listen.db");
    let db = Db::open(&db_path).expect("open sqlite db");
    println!("[debrix/db] {}", db_path.display());
    let state = IngestState::new(db);
    if let Err(err) = serve(addr, state).await {
        eprintln!("otlp_listen error: {err}");
        std::process::exit(1);
    }
}
