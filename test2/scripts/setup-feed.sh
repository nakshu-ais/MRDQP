#!/usr/bin/env bash
# ============================================================================
# setup-feed.sh — Bootstrap a feed's full config (feed type + schemas + field
# mappings + keys + validation rules) from a YAML/JSON file, transactionally.
#
# Usage:
#   scripts/setup-feed.sh path/to/feed.yaml
#   scripts/setup-feed.sh --dry-run path/to/feed.yaml   # generate SQL, do not apply
#
# The generated SQL is wrapped in BEGIN ... COMMIT. If any INSERT fails, the
# whole thing rolls back — you never end up with a half-configured feed.
#
# Env vars (also read from repo .env if present):
#   POSTGRES_HOST=127.0.0.1
#   POSTGRES_PORT=5433
#   POSTGRES_USER=mrp
#   POSTGRES_PASSWORD=mrp
#   POSTGRES_DB=market_risk
# ============================================================================
set -euo pipefail

DRY_RUN=0
if [[ "${1:-}" == "--dry-run" ]]; then
  DRY_RUN=1
  shift
fi

CONFIG="${1:-}"
if [[ -z "$CONFIG" ]]; then
  echo "usage: $0 [--dry-run] path/to/feed.yaml" >&2
  exit 2
fi
if [[ ! -f "$CONFIG" ]]; then
  echo "not found: $CONFIG" >&2
  exit 2
fi

# Load .env if present (repo root)
REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
if [[ -f "$REPO_ROOT/.env" ]]; then
  set -o allexport
  # shellcheck disable=SC1091
  source "$REPO_ROOT/.env"
  set +o allexport
fi

: "${POSTGRES_HOST:=127.0.0.1}"
: "${POSTGRES_PORT:=5433}"
: "${POSTGRES_USER:=mrp}"
: "${POSTGRES_PASSWORD:=mrp}"
: "${POSTGRES_DB:=market_risk}"

# Convert YAML → JSON for reliable jq parsing. Requires `yq` (mikefarah's Go one).
JSON="$(mktemp)"
trap 'rm -f "$JSON"' EXIT
if [[ "$CONFIG" == *.json ]]; then
  cp "$CONFIG" "$JSON"
elif command -v yq >/dev/null 2>&1; then
  yq -o=json '.' "$CONFIG" > "$JSON"
else
  echo "error: yq not installed. Install from https://github.com/mikefarah/yq" >&2
  echo "or supply a .json file instead of .yaml" >&2
  exit 3
fi

# ---- Extract fields ----
SS=$(jq -r '.source_system // ""' "$JSON")
FT=$(jq -r '.feed_type // ""' "$JSON")
[[ -z "$SS" || -z "$FT" ]] && { echo "error: source_system and feed_type are required" >&2; exit 4; }

esc() { printf '%s' "$1" | sed "s/'/''/g"; }
esc_or_null() { local v="$1"; [[ -z "$v" || "$v" == "null" ]] && printf 'NULL' || printf "'%s'" "$(esc "$v")"; }

SQL=""
add() { SQL+="$1"$'\n'; }

add "BEGIN;"
add ""
add "-- ============================================================================"
add "-- Feed onboarding: $SS / $FT"
add "-- Generated: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
add "-- ============================================================================"
add ""

# 1) FEED_TYPE_CONFIG
FILE_FORMAT=$(jq -r '.file_format // "CSV"' "$JSON")
DELIM=$(jq -r '.delimiter // ""' "$JSON")
NAMING=$(jq -r '.naming_pattern // ""' "$JSON")
DUP_MODE=$(jq -r '.duplicate_load_mode // "STRICT"' "$JSON")
DROP_FOLDER=$(jq -r '.drop_folder_path // ""' "$JSON")
INGEST_MODE=$(jq -r '.auto_ingest_mode // "STAGE_ONLY"' "$JSON")
RETENTION=$(jq -r '.retention_days // 90' "$JSON")

add "-- 1. FEED_TYPE_CONFIG"
add "INSERT INTO FEED_TYPE_CONFIG"
add "    (source_system, feed_type, file_format, delimiter, naming_pattern,"
add "     duplicate_load_mode, drop_folder_path, auto_ingest_mode, retention_days, created_by)"
add "VALUES ('$(esc "$SS")', '$(esc "$FT")', '$(esc "$FILE_FORMAT")', $(esc_or_null "$DELIM"), $(esc_or_null "$NAMING"),"
add "        '$(esc "$DUP_MODE")', $(esc_or_null "$DROP_FOLDER"), '$(esc "$INGEST_MODE")', $RETENTION, 'setup-feed.sh');"
add ""

# 2) TARGET_SCHEMA_CONFIG rows (one per schema in .schemas[])
SCHEMA_COUNT=$(jq '.schemas | length' "$JSON")
add "-- 2. TARGET_SCHEMA_CONFIG ($SCHEMA_COUNT row(s))"
for i in $(seq 0 $((SCHEMA_COUNT - 1))); do
  TS=$(jq -r ".schemas[$i].target_schema" "$JSON")
  TT=$(jq -r ".schemas[$i].target_table" "$JSON")
  LS=$(jq -r ".schemas[$i].load_sequence // 1" "$JSON")
  ED=$(jq -r ".schemas[$i].effective_date // \"2026-01-01\"" "$JSON")
  IS_STAGING=$(jq -r ".schemas[$i].is_staging // false" "$JSON")
  IS_STAGING_N=0; [[ "$IS_STAGING" == "true" ]] && IS_STAGING_N=1
  add "INSERT INTO TARGET_SCHEMA_CONFIG"
  add "    (source_system, feed_type, target_schema, target_table, load_sequence,"
  add "     effective_date, is_staging, created_by)"
  add "VALUES ('$(esc "$SS")', '$(esc "$FT")', '$(esc "$TS")', '$(esc "$TT")', $LS,"
  add "        '$(esc "$ED")', $IS_STAGING_N, 'setup-feed.sh');"
done
add ""

# 3) Field mappings (per-schema)
add "-- 3. FIELD_MAPPING_CONFIG"
for i in $(seq 0 $((SCHEMA_COUNT - 1))); do
  TS=$(jq -r ".schemas[$i].target_schema" "$JSON")
  TT=$(jq -r ".schemas[$i].target_table" "$JSON")
  MCOUNT=$(jq ".schemas[$i].mappings | length" "$JSON")
  for j in $(seq 0 $((MCOUNT - 1))); do
    SRC=$(jq -r ".schemas[$i].mappings[$j].source_column" "$JSON")
    TGT=$(jq -r ".schemas[$i].mappings[$j].target_column" "$JSON")
    DT=$(jq -r ".schemas[$i].mappings[$j].data_type // \"STRING\"" "$JSON")
    MAND=$(jq -r ".schemas[$i].mappings[$j].mandatory // false" "$JSON")
    MAND_N=0; [[ "$MAND" == "true" ]] && MAND_N=1
    XFORM=$(jq -r ".schemas[$i].mappings[$j].transformation // \"\"" "$JSON")
    add "INSERT INTO FIELD_MAPPING_CONFIG"
    add "    (source_system, feed_type, schema_id, mapping_group, source_column, target_column,"
    add "     data_type, mandatory_flag, transformation_rule, effective_date, mapping_version, active_flag, created_by)"
    add "SELECT '$(esc "$SS")', '$(esc "$FT")', s.schema_id, 'default', '$(esc "$SRC")', '$(esc "$TGT")',"
    add "       '$(esc "$DT")', $MAND_N, $(esc_or_null "$XFORM"), '2026-01-01', 1, 1, 'setup-feed.sh'"
    add "FROM TARGET_SCHEMA_CONFIG s"
    add "WHERE s.source_system='$(esc "$SS")' AND s.feed_type='$(esc "$FT")'"
    add "  AND s.target_schema='$(esc "$TS")' AND s.target_table='$(esc "$TT")';"
  done
done
add ""

# 4) Keys (per-schema)
add "-- 4. KEY_MAPPING_CONFIG"
for i in $(seq 0 $((SCHEMA_COUNT - 1))); do
  TS=$(jq -r ".schemas[$i].target_schema" "$JSON")
  TT=$(jq -r ".schemas[$i].target_table" "$JSON")
  KCOUNT=$(jq ".schemas[$i].keys | length // 0" "$JSON")
  for j in $(seq 0 $((KCOUNT - 1))); do
    KT=$(jq -r ".schemas[$i].keys[$j].type // \"PRIMARY\"" "$JSON")
    KN=$(jq -r ".schemas[$i].keys[$j].name" "$JSON")
    CCOUNT=$(jq ".schemas[$i].keys[$j].columns | length" "$JSON")
    for k in $(seq 0 $((CCOUNT - 1))); do
      COL=$(jq -r ".schemas[$i].keys[$j].columns[$k]" "$JSON")
      SEQ=$((k + 1))
      add "INSERT INTO KEY_MAPPING_CONFIG (schema_id, key_type, key_name, column_name, key_sequence, effective_date)"
      add "SELECT s.schema_id, '$(esc "$KT")', '$(esc "$KN")', '$(esc "$COL")', $SEQ, '2026-01-01'"
      add "FROM TARGET_SCHEMA_CONFIG s"
      add "WHERE s.source_system='$(esc "$SS")' AND s.feed_type='$(esc "$FT")'"
      add "  AND s.target_schema='$(esc "$TS")' AND s.target_table='$(esc "$TT")';"
    done
  done
done
add ""

# 5) Validation rules (feed-level or per-schema)
add "-- 5. VALIDATION_RULE_CONFIG"
RCOUNT=$(jq '.validation_rules | length // 0' "$JSON")
for j in $(seq 0 $((RCOUNT - 1))); do
  RN=$(jq -r ".validation_rules[$j].name" "$JSON")
  SCP=$(jq -r ".validation_rules[$j].scope // \"DATA_QUALITY\"" "$JSON")
  RT=$(jq -r ".validation_rules[$j].type" "$JSON")
  PAR=$(jq -c ".validation_rules[$j].parameters // {}" "$JSON")
  SEV=$(jq -r ".validation_rules[$j].severity // \"ERROR\"" "$JSON")
  SCHEMA_FILTER=$(jq -r ".validation_rules[$j].schema // \"\"" "$JSON")
  if [[ -z "$SCHEMA_FILTER" || "$SCHEMA_FILTER" == "null" ]]; then
    add "INSERT INTO VALIDATION_RULE_CONFIG (source_system, feed_type, rule_name, scope, rule_type, parameters, severity, schema_id, created_by)"
    add "VALUES ('$(esc "$SS")', '$(esc "$FT")', '$(esc "$RN")', '$(esc "$SCP")', '$(esc "$RT")', '$(esc "$PAR")', '$(esc "$SEV")', NULL, 'setup-feed.sh');"
  else
    add "INSERT INTO VALIDATION_RULE_CONFIG (source_system, feed_type, rule_name, scope, rule_type, parameters, severity, schema_id, created_by)"
    add "SELECT '$(esc "$SS")', '$(esc "$FT")', '$(esc "$RN")', '$(esc "$SCP")', '$(esc "$RT")', '$(esc "$PAR")', '$(esc "$SEV")', s.schema_id, 'setup-feed.sh'"
    add "FROM TARGET_SCHEMA_CONFIG s"
    add "WHERE s.source_system='$(esc "$SS")' AND s.feed_type='$(esc "$FT")'"
    add "  AND s.target_schema='$(esc "$(echo "$SCHEMA_FILTER" | cut -d. -f1)")' AND s.target_table='$(esc "$(echo "$SCHEMA_FILTER" | cut -d. -f2)")';"
  fi
done
add ""

add "COMMIT;"
add ""
add "-- On error the whole transaction rolls back automatically."

if [[ "$DRY_RUN" == 1 ]]; then
  printf '%s' "$SQL"
  echo "-- (dry run — SQL above was NOT applied)" >&2
  exit 0
fi

echo "Applying to $POSTGRES_HOST:$POSTGRES_PORT/$POSTGRES_DB as $POSTGRES_USER..." >&2
echo "$SQL" | PGPASSWORD="$POSTGRES_PASSWORD" psql \
  -v ON_ERROR_STOP=1 \
  -h "$POSTGRES_HOST" -p "$POSTGRES_PORT" -U "$POSTGRES_USER" -d "$POSTGRES_DB"

echo "✓ Feed $SS/$FT bootstrapped." >&2
