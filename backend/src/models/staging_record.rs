use serde::{Deserialize, Serialize};
use sqlx::FromRow;

#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct StagingRecord {
    pub staging_id: i64,
    pub feed_id: String,
    pub source_system: String,
    pub feed_type: String,
    pub business_date: String,
    pub source_file_name: String,
    pub source_row_number: i64,
    pub raw_payload: String,
    pub upload_timestamp: String,
}
