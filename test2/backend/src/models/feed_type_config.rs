use serde::{Deserialize, Serialize};
use sqlx::FromRow;

#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct FeedTypeConfig {
    pub feed_config_id: i64,
    pub source_system: String,
    pub feed_type: String,
    pub file_format: String,
    pub delimiter: Option<String>,
    pub header_row_number: i64,
    pub naming_pattern: Option<String>,
    pub max_file_size_bytes: Option<i64>,
    pub max_record_count: Option<i64>,
    pub duplicate_load_mode: String,
    pub allow_reload: i64,
    pub allow_feed_id_reuse: i64,
    pub retention_days: i64,
    pub downstream_consumption: i64,
    pub active_flag: i64,
    pub created_at: String,
    pub created_by: Option<String>,
    pub updated_at: Option<String>,
    pub updated_by: Option<String>,
    pub drop_folder_path: Option<String>,
    pub auto_ingest_mode: String,
}

#[derive(Debug, Deserialize)]
pub struct FeedTypeConfigUpsert {
    pub source_system: String,
    pub feed_type: String,
    pub file_format: String,
    pub delimiter: Option<String>,
    pub header_row_number: Option<i64>,
    pub naming_pattern: Option<String>,
    pub max_file_size_bytes: Option<i64>,
    pub max_record_count: Option<i64>,
    pub duplicate_load_mode: Option<String>,
    #[serde(default, deserialize_with = "crate::models::serde_flex::flex_bool_opt")]
    pub allow_reload: Option<bool>,
    #[serde(default, deserialize_with = "crate::models::serde_flex::flex_bool_opt")]
    pub allow_feed_id_reuse: Option<bool>,
    pub retention_days: Option<i64>,
    #[serde(default, deserialize_with = "crate::models::serde_flex::flex_bool_opt")]
    pub downstream_consumption: Option<bool>,
    #[serde(default, deserialize_with = "crate::models::serde_flex::flex_bool_opt")]
    pub active_flag: Option<bool>,
    pub drop_folder_path: Option<String>,
    pub auto_ingest_mode: Option<String>,
}
