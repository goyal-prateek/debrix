//! Domain use-cases shared by Tauri IPC and the IDE MCP server.
//!
//! Keep protocol adapters (`lib.rs` commands, `mcp/tools.rs`) thin — business
//! rules and orchestration live here. Persistence stays in `db.rs`.

pub mod audit;
pub mod branch_comparison;
pub mod branches;
pub mod failures;
pub mod memory;
pub mod mocks;
pub mod replay;
pub mod settings;
pub mod status;
pub mod traces;
pub mod verification;
