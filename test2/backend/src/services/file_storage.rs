use anyhow::{Context, Result};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use tokio::fs;
use tokio::io::AsyncWriteExt;

pub struct StoredFile {
    pub storage_path: PathBuf,
    pub size_bytes: i64,
    pub checksum_sha256: String,
}

pub async fn store_upload(
    root: &Path,
    feed_id: &str,
    filename: &str,
    bytes: &[u8],
) -> Result<StoredFile> {
    let dir = root.join(feed_id);
    fs::create_dir_all(&dir)
        .await
        .with_context(|| format!("creating dir {}", dir.display()))?;

    let dest = dir.join(sanitize_filename(filename));
    let mut f = fs::File::create(&dest)
        .await
        .with_context(|| format!("creating file {}", dest.display()))?;
    f.write_all(bytes).await?;
    f.flush().await?;

    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let checksum = hex::encode(hasher.finalize());

    Ok(StoredFile {
        storage_path: dest,
        size_bytes: bytes.len() as i64,
        checksum_sha256: checksum,
    })
}

pub fn checksum_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}


fn sanitize_filename(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
        .collect()
}
