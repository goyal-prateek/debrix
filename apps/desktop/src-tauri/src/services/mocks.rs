//! Tool Mocker use-cases.

use std::path::Path;

use crate::db::{Db, DiscoveredTool, MockRule, MockRuleUpsert};
use crate::settings::AppSettings;

use super::settings as settings_svc;

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MockListResult {
    pub mocks_enabled: bool,
    pub rules: Vec<MockRule>,
}

pub fn list(db: &Db, data_dir: &Path) -> Result<MockListResult, String> {
    let settings = settings_svc::get(data_dir);
    let rules = db.list_mock_rules().map_err(|e| e.to_string())?;
    Ok(MockListResult {
        mocks_enabled: settings.mocks_enabled,
        rules,
    })
}

pub fn upsert(db: &Db, input: MockRuleUpsert) -> Result<MockRule, String> {
    db.upsert_mock_rule(input)
}

pub fn delete(db: &Db, id: &str) -> Result<bool, String> {
    db.delete_mock_rule(id).map_err(|e| e.to_string())
}

pub fn set_enabled(db: &Db, id: &str, enabled: bool) -> Result<bool, String> {
    db.set_mock_rule_enabled(id, enabled)
        .map_err(|e| e.to_string())
}

pub fn set_master_enabled(data_dir: &Path, enabled: bool) -> Result<AppSettings, String> {
    settings_svc::set_mocks_enabled(data_dir, enabled)
}

pub fn discover(db: &Db, limit: i64) -> Result<Vec<DiscoveredTool>, String> {
    db.discover_tools_from_spans(limit)
        .map_err(|e| e.to_string())
}
