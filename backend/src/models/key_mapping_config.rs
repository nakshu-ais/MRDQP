use serde::{Deserialize, Serialize};
use sqlx::FromRow;

#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct KeyMappingConfig {
    pub key_mapping_id: i64,
    pub schema_id: i64,
    pub key_type: String,
    pub key_name: String,
    pub column_name: String,
    pub key_sequence: i64,
    pub active_flag: i64,
    pub effective_date: String,
    pub expiry_date: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
pub struct KeyMappingConfigUpsert {
    pub schema_id: i64,
    pub key_type: String,
    pub key_name: String,
    pub column_name: String,
    pub key_sequence: Option<i64>,
    #[serde(default, deserialize_with = "crate::models::serde_flex::flex_bool_opt")]
    pub active_flag: Option<bool>,
    pub effective_date: String,
    pub expiry_date: Option<String>,
}
