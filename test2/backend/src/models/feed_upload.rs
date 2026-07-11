use serde::{Deserialize, Serialize};
use sqlx::FromRow;

#[derive(Debug, Serialize, Deserialize, FromRow, Clone)]
pub struct FeedUpload {
    pub feed_id: String,
    pub parent_feed_id: Option<String>,
    pub source_system: String,
    pub feed_type: String,
    pub source_file_name: String,
    pub business_date: String,
    pub comments: Option<String>,
    pub upload_timestamp: String,
    pub uploaded_by: String,
    pub file_size_bytes: i64,
    pub checksum_sha256: String,
    pub file_version: i64,
    pub storage_path: String,
    pub file_storage_id: Option<i64>,
    pub status: String,
}
