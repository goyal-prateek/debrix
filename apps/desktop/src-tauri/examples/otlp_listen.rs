//! Standalone OTLP/HTTP listener with SQLite persistence (no Tauri window).
//!
//! ```bash
//! cargo run --example otlp_listen --manifest-path apps/desktop/src-tauri/Cargo.toml
//! ```
//!
//! DB file: `./debrix-otlp-listen.db` in the current working directory.

use debrix_lib::db::Db;
use debrix_lib::health::Health;
use debrix_lib::otlp::{serve, IngestState};
use debrix_lib::payloads::{BlobStore, DEFAULT_MAX_PAYLOAD_BYTES};
use debrix_lib::ports::{default_otlp_port, socket_addr};
use std::path::PathBuf;

#[tokio::main]
async fn main() {
    let addr = socket_addr(default_otlp_port());
    let data_dir = PathBuf::from(".");
    let db_path = data_dir.join("debrix-otlp-listen.db");
    let db = Db::open(&db_path).expect("open sqlite db");
    println!("[debrix/db] {}", db_path.display());
    let blobs = BlobStore::open(data_dir.join("payloads"), DEFAULT_MAX_PAYLOAD_BYTES)
        .expect("open blob store");
    let state = IngestState::new(db, blobs, Health::new(), data_dir);
    if let Err(err) = serve(addr, state).await {
        eprintln!("otlp_listen error: {err}");
        std::process::exit(1);
    }
}
