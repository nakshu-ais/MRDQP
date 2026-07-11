use anyhow::{anyhow, bail, Result};
use chrono::NaiveDate;
use serde_json::{json, Value};

/// Apply a transformation rule (declared in FIELD_MAPPING_CONFIG.transformation_rule)
/// to a raw source value, then coerce to the configured data_type.
///
/// `rule` is the raw JSON object from the config column. If `None`, only data-type
/// coercion is performed.
pub fn apply(
    raw: &str,
    rule: Option<&Value>,
    data_type: &str,
    default_value: Option<&str>,
) -> Result<Value> {
    let mut value = raw.to_string();

    if let Some(rule) = rule {
        if !rule.is_null() {
            value = run_rule(&value, rule)?;
        }
    }

    let is_empty = value.trim().is_empty();
    if is_empty {
        if let Some(d) = default_value {
            value = d.to_string();
        } else {
            return Ok(Value::Null);
        }
    }

    coerce(&value, data_type)
}

fn run_rule(value: &str, rule: &Value) -> Result<String> {
    let op = rule
        .get("op")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("transformation_rule.op required"))?;

    let out = match op {
        "NONE" => value.to_string(),
        "TRIM" => value.trim().to_string(),
        "UPPER" => value.to_uppercase(),
        "LOWER" => value.to_lowercase(),
        "DEFAULT" => {
            if value.trim().is_empty() {
                rule.get("value")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow!("DEFAULT.value required"))?
                    .to_string()
            } else {
                value.to_string()
            }
        }
        "DATE" => {
            let from = rule
                .get("from")
                .and_then(|v| v.as_str())
                .unwrap_or("%d-%b-%y");
            let to = rule.get("to").and_then(|v| v.as_str()).unwrap_or("%Y-%m-%d");
            let trimmed = value.trim();
            if trimmed.is_empty() {
                trimmed.to_string()
            } else if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(trimmed, from) {
                // `from` includes time specifiers (e.g. "%m/%d/%Y %I:%M:%S %p")
                dt.format(to).to_string()
            } else {
                let d = NaiveDate::parse_from_str(trimmed, from).map_err(|e| {
                    anyhow!(
                        "DATE parse {trimmed:?} with {from:?}: {e}. \
                        If the value carries a timestamp, include time specifiers in `from` \
                        (e.g. \"%m/%d/%Y %I:%M:%S %p\")."
                    )
                })?;
                d.format(to).to_string()
            }
        }
        "CONCAT" => {
            // {"op":"CONCAT","value":"prefix-${self}-suffix"}  — only ${self} substitution v1
            let template = rule
                .get("value")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("CONCAT.value template required"))?;
            template.replace("${self}", value)
        }
        "REPLACE" => {
            let from = rule
                .get("from")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("REPLACE.from required"))?;
            let to = rule.get("to").and_then(|v| v.as_str()).unwrap_or("");
            value.replace(from, to)
        }
        "CAST" => value.to_string(), // CAST is realized via the data_type coercion step
        "CUSTOM" => {
            let fname = rule
                .get("fn")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("CUSTOM.fn required"))?;
            custom_fn(fname, value, rule)?
        }
        other => bail!("unsupported transform op: {other}"),
    };

    Ok(out)
}

fn custom_fn(name: &str, value: &str, rule: &Value) -> Result<String> {
    match name {
        "drop_pct_suffix" => Ok(value.replace('%', "")),
        "blank_to_null" => Ok(if value.trim().is_empty() { String::new() } else { value.to_string() }),
        "strip_comma" => Ok(value.replace(',', "")),
        "strip_quotes" => Ok(value.replace(['"', '\''], "")),
        "isin_norm" => Ok(value.trim().to_uppercase()),
        other => Err(anyhow!(
            "custom transform {other:?} not registered (params: {rule})"
        )),
    }
}

/// Common "no value" placeholders used in exchange-published files (NSE, BSE).
/// A lone "-", "N/A", "NA", "--" or "NULL" in a numeric/date column means NULL,
/// not a parse error. Mandatory-flag checks still catch missing required values.
fn is_null_sentinel(s: &str) -> bool {
    matches!(s, "-" | "--" | "N/A" | "NA" | "n/a" | "NULL" | "null")
}

fn coerce(value: &str, data_type: &str) -> Result<Value> {
    // Normalize UI/legacy aliases to the canonical vocabulary so config rows
    // created with either spelling behave identically.
    let data_type = match data_type.to_ascii_uppercase().as_str() {
        "TEXT" | "VARCHAR" | "CHAR" => "STRING".to_string(),
        "NUMERIC" | "FLOAT" | "DOUBLE" | "REAL" => "DECIMAL".to_string(),
        "INT" | "BIGINT" => "INTEGER".to_string(),
        "BOOL" => "BOOLEAN".to_string(),
        "TIMESTAMP" => "DATETIME".to_string(),
        other => other.to_string(),
    };
    let data_type = data_type.as_str();
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(Value::Null);
    }
    if is_null_sentinel(trimmed) && data_type != "STRING" {
        return Ok(Value::Null);
    }
    match data_type {
        "STRING" => Ok(Value::String(trimmed.to_string())),
        "INTEGER" => {
            let n: i64 = trimmed
                .parse()
                .map_err(|e| anyhow!("INTEGER parse {trimmed:?}: {e}"))?;
            Ok(json!(n))
        }
        "DECIMAL" => {
            let n: f64 = trimmed
                .parse()
                .map_err(|e| anyhow!("DECIMAL parse {trimmed:?}: {e}"))?;
            Ok(json!(n))
        }
        "DATE" | "DATETIME" => Ok(Value::String(trimmed.to_string())),
        "BOOLEAN" => Ok(Value::Bool(parse_bool(trimmed)?)),
        other => Err(anyhow!("unknown data_type: {other}")),
    }
}

fn parse_bool(s: &str) -> Result<bool> {
    match s.to_ascii_lowercase().as_str() {
        "true" | "1" | "y" | "yes" => Ok(true),
        "false" | "0" | "n" | "no" => Ok(false),
        other => Err(anyhow!("BOOLEAN parse {other:?}")),
    }
}
