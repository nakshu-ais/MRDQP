use axum::extract::Multipart;
use axum::routing::post;
use axum::{Json, Router};
use serde::Serialize;

use crate::auth::middleware::AuthenticatedUser;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new().route("/inspect/csv", post(inspect_csv))
}

#[derive(Debug, Serialize)]
pub struct InspectResponse {
    pub file_name: String,
    pub file_size_bytes: usize,
    pub detected_delimiter: String,
    pub headers: Vec<String>,
    pub sample_rows: Vec<Vec<String>>,
    pub total_data_rows: usize,
}

/// Multipart accepting a single "file" field. Returns the CSV headers plus up
/// to 5 sample rows so the UI can pre-fill a mapping form without saving anything.
/// Also detects the delimiter heuristically from the header line.
async fn inspect_csv(
    _user: AuthenticatedUser,
    mut multipart: Multipart,
) -> AppResult<Json<InspectResponse>> {
    let mut file_bytes: Option<Vec<u8>> = None;
    let mut file_name = "uploaded.csv".to_string();

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("multipart parse error: {e}")))?
    {
        if field.name() == Some("file") {
            if let Some(fname) = field.file_name() {
                file_name = fname.to_string();
            }
            let bytes = field
                .bytes()
                .await
                .map_err(|e| AppError::BadRequest(format!("reading file: {e}")))?;
            file_bytes = Some(bytes.to_vec());
        }
    }

    let bytes = file_bytes.ok_or_else(|| AppError::BadRequest("file field required".into()))?;
    if bytes.is_empty() {
        return Err(AppError::BadRequest("file is empty".into()));
    }

    // Detect delimiter by scanning the first line
    let first_line: &str = bytes
        .split(|&b| b == b'\n' || b == b'\r')
        .next()
        .map(|s| std::str::from_utf8(s).unwrap_or(""))
        .unwrap_or("");
    let (delimiter, delimiter_name) = detect_delimiter(first_line);

    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .has_headers(true)
        .trim(csv::Trim::All)
        .flexible(true)
        .from_reader(std::io::Cursor::new(&bytes));

    let headers: Vec<String> = reader
        .headers()
        .map_err(|e| AppError::BadRequest(format!("reading headers: {e}")))?
        .iter()
        .map(|s| s.to_string())
        .collect();

    if headers.is_empty() {
        return Err(AppError::BadRequest(
            "no headers found — file may not be a CSV".into(),
        ));
    }

    let mut sample_rows: Vec<Vec<String>> = Vec::new();
    let mut total: usize = 0;
    for r in reader.records() {
        let rec = r.map_err(|e| AppError::BadRequest(format!("reading row: {e}")))?;
        total += 1;
        if sample_rows.len() < 5 {
            sample_rows.push(rec.iter().map(|s| s.to_string()).collect());
        }
    }

    Ok(Json(InspectResponse {
        file_name,
        file_size_bytes: bytes.len(),
        detected_delimiter: delimiter_name,
        headers,
        sample_rows,
        total_data_rows: total,
    }))
}

fn detect_delimiter(first_line: &str) -> (u8, String) {
    let comma = first_line.matches(',').count();
    let tab = first_line.matches('\t').count();
    let pipe = first_line.matches('|').count();
    let semi = first_line.matches(';').count();

    let max = [(comma, ',', "COMMA"), (tab, '\t', "TAB"), (pipe, '|', "PIPE"), (semi, ';', "SEMICOLON")]
        .into_iter()
        .max_by_key(|x| x.0)
        .unwrap_or((0, ',', "COMMA"));
    (max.1 as u8, max.2.to_string())
}
