use serde::{Deserialize, Serialize};
use sqlx::FromRow;

#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct TargetSchemaConfig {
    pub schema_id: i64,
    pub source_system: String,
    pub feed_type: String,
    pub target_schema: String,
    pub target_table: String,
    pub load_sequence: i64,
    pub active_flag: i64,
    pub effective_date: String,
    pub expiry_date: Option<String>,
    pub created_at: String,
    pub created_by: Option<String>,
    pub is_staging: i64,
}

#[derive(Debug, Deserialize)]
pub struct TargetSchemaConfigUpsert {
    pub source_system: String,
    pub feed_type: String,
    pub target_schema: String,
    pub target_table: String,
    pub load_sequence: Option<i64>,
    #[serde(default, deserialize_with = "crate::models::serde_flex::flex_bool_opt")]
    pub active_flag: Option<bool>,
    pub effective_date: String,
    pub expiry_date: Option<String>,
    #[serde(default, deserialize_with = "crate::models::serde_flex::flex_bool_opt")]
    pub is_staging: Option<bool>,
}
