use serde::{Deserialize, Serialize};
use sqlx::FromRow;

#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct ValidationRuleConfig {
    pub rule_id: i64,
    pub source_system: String,
    pub feed_type: String,
    pub rule_name: String,
    pub scope: String,
    pub rule_type: String,
    pub parameters: Option<String>,
    pub severity: String,
    pub schema_id: Option<i64>,
    pub version: i64,
    pub active_flag: i64,
    pub created_at: String,
    pub created_by: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ValidationRuleConfigUpsert {
    pub source_system: String,
    pub feed_type: String,
    pub rule_name: String,
    pub scope: String,
    pub rule_type: String,
    pub parameters: Option<serde_json::Value>,
    pub severity: String,
    pub schema_id: Option<i64>,
    pub version: Option<i64>,
    #[serde(default, deserialize_with = "crate::models::serde_flex::flex_bool_opt")]
    pub active_flag: Option<bool>,
}
