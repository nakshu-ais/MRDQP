use anyhow::{anyhow, Result};
use serde_json::Map;
use std::io::Cursor;

use crate::models::feed_type_config::FeedTypeConfig;

pub struct ParsedFile {
    pub headers: Vec<String>,
    pub records: Vec<ParsedRow>,
}

pub struct ParsedRow {
    pub source_row_number: i64,
    pub payload: serde_json::Value,
}

pub fn parse(bytes: &[u8], cfg: &FeedTypeConfig) -> Result<ParsedFile> {
    if cfg.file_format != "CSV" && cfg.file_format != "TSV" && cfg.file_format != "PIPE" {
        return Err(anyhow!(
            "unsupported file_format {} (only CSV/TSV/PIPE in v1)",
            cfg.file_format
        ));
    }

    let delimiter = pick_delimiter(cfg);

    let reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .has_headers(true)
        .trim(csv::Trim::All)
        // Excel and many real-world CSV exporters pad rows with trailing empty
        // commas (a row with 11 real fields followed by `,,,,,,,,,`). Strict mode
        // would reject those files. Flexible mode: rows shorter than the header
        // pad with "" for missing columns; rows longer than the header quietly
        // drop the extras. Header column count remains authoritative.
        .flexible(true)
        .from_reader(Cursor::new(bytes));

    parse_reader(reader, cfg.header_row_number)
}

#[allow(clippy::explicit_counter_loop)] // row_no also feeds error messages, not just indexing
fn parse_reader<R: std::io::Read>(
    mut reader: csv::Reader<R>,
    header_row_number: i64,
) -> Result<ParsedFile> {
    if header_row_number != 1 {
        return Err(anyhow!(
            "header_row_number = {} not supported in v1 (only 1)",
            header_row_number
        ));
    }

    let headers: Vec<String> = reader
        .headers()?
        .iter()
        .map(|s| s.to_string())
        .collect();

    let mut records = Vec::new();
    let mut row_no: i64 = header_row_number;
    let header_count = headers.len();
    for result in reader.records() {
        row_no += 1;
        let record = result.map_err(|e| {
            anyhow!(
                "CSV parse error at row {row_no}: {e}. \
                Common causes: unquoted commas in text fields, mismatched quotes, \
                mixed line endings. First header row was {header_count} column(s)."
            )
        })?;
        let mut obj = Map::new();
        for (i, header) in headers.iter().enumerate() {
            let value = record.get(i).unwrap_or("").to_string();
            obj.insert(header.clone(), serde_json::Value::String(value));
        }
        records.push(ParsedRow {
            source_row_number: row_no,
            payload: serde_json::Value::Object(obj),
        });
    }

    Ok(ParsedFile { headers, records })
}

fn pick_delimiter(cfg: &FeedTypeConfig) -> u8 {
    if let Some(d) = cfg.delimiter.as_deref() {
        if let Some(byte) = d.as_bytes().first() {
            return *byte;
        }
    }
    match cfg.file_format.as_str() {
        "TSV" => b'\t',
        "PIPE" => b'|',
        _ => b',',
    }
}
