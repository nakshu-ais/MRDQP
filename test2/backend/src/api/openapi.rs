//! Hand-authored OpenAPI 3.1 document for the MRDCP backend.
//!
//! Rather than retro-annotating 40+ handlers with `#[utoipa::path]`, the API
//! surface is described here in one place using utoipa's builder API and
//! served by `utoipa-swagger-ui` (assets embedded via the `vendored` feature —
//! no CDN / internet required):
//!
//!   * JSON spec:  `GET /api/openapi.json`
//!   * Swagger UI: `GET /api/swagger-ui/` (reachable through the nginx proxy)
//!
//! Shapes mirror the actual handler structs (see `api/*.rs`, `auth/handlers.rs`
//! and `services/*.rs`). When a handler changes, update the matching schema here.

use utoipa::openapi::path::{OperationBuilder, ParameterBuilder, ParameterIn, PathItemBuilder};
use utoipa::openapi::request_body::{RequestBody, RequestBodyBuilder};
use utoipa::openapi::schema::ArrayItems;
use utoipa::openapi::security::{ApiKey, ApiKeyValue, HttpAuthScheme, HttpBuilder, SecurityScheme};
use utoipa::openapi::{
    ArrayBuilder, ComponentsBuilder, Content, HttpMethod, InfoBuilder, KnownFormat, ObjectBuilder,
    OpenApi, OpenApiBuilder, PathsBuilder, Ref, RefOr, Required, Response, ResponseBuilder,
    Schema, SchemaFormat, SecurityRequirement, Type,
};

// ============================================================================
// Small builder helpers — keep the schema definitions readable.
// ============================================================================

fn s(desc: &str) -> ObjectBuilder {
    ObjectBuilder::new().schema_type(Type::String).description(Some(desc))
}

fn i(desc: &str) -> ObjectBuilder {
    ObjectBuilder::new().schema_type(Type::Integer).description(Some(desc))
}

fn b(desc: &str) -> ObjectBuilder {
    ObjectBuilder::new().schema_type(Type::Boolean).description(Some(desc))
}

fn obj(desc: &str) -> ObjectBuilder {
    ObjectBuilder::new().schema_type(Type::Object).description(Some(desc))
}

fn arr(items: impl Into<ArrayItems>) -> ArrayBuilder {
    ArrayBuilder::new().items(items)
}

fn sref(name: &str) -> Ref {
    Ref::from_schema_name(name)
}

fn json_body(schema: impl Into<RefOr<Schema>>, desc: &str) -> RequestBody {
    RequestBodyBuilder::new()
        .description(Some(desc))
        .required(Some(Required::True))
        .content("application/json", Content::new(Some(schema)))
        .build()
}

fn multipart_body(schema: impl Into<RefOr<Schema>>, desc: &str) -> RequestBody {
    RequestBodyBuilder::new()
        .description(Some(desc))
        .required(Some(Required::True))
        .content("multipart/form-data", Content::new(Some(schema)))
        .build()
}

fn json_ok(desc: &str, schema: impl Into<RefOr<Schema>>) -> Response {
    ResponseBuilder::new()
        .description(desc)
        .content("application/json", Content::new(Some(schema)))
        .build()
}

fn no_content(desc: &str) -> Response {
    ResponseBuilder::new().description(desc).build()
}

/// Error responses all share the `{ "error": { "code", "message" } }` envelope.
fn err(desc: &str) -> Response {
    ResponseBuilder::new()
        .description(desc)
        .content("application/json", Content::new(Some(sref("ErrorEnvelope"))))
        .build()
}

/// Base operation: tag + summary + the always-possible auth/error responses.
/// Authentication (bearer JWT or X-Api-Key) is required globally; the login
/// operation opts out with an empty `security` override.
fn op(tag: &str, summary: &str) -> OperationBuilder {
    OperationBuilder::new()
        .tag(tag)
        .summary(Some(summary))
        .response("401", err("Missing/invalid token or API key"))
        .response("500", err("Internal error"))
}

fn path_param(name: &str, desc: &str) -> utoipa::openapi::path::Parameter {
    ParameterBuilder::new()
        .name(name)
        .parameter_in(ParameterIn::Path)
        .required(Required::True)
        .description(Some(desc))
        .schema(Some(s("")))
        .build()
}

fn query_param(name: &str, desc: &str, schema: ObjectBuilder) -> utoipa::openapi::path::Parameter {
    ParameterBuilder::new()
        .name(name)
        .parameter_in(ParameterIn::Query)
        .required(Required::False)
        .description(Some(desc))
        .schema(Some(schema))
        .build()
}

fn get_item(operation: OperationBuilder) -> utoipa::openapi::PathItem {
    PathItemBuilder::new().operation(HttpMethod::Get, operation).build()
}

fn post_item(operation: OperationBuilder) -> utoipa::openapi::PathItem {
    PathItemBuilder::new().operation(HttpMethod::Post, operation).build()
}

// ============================================================================
// Component schemas — mirror the handler structs.
// ============================================================================

fn components() -> ComponentsBuilder {
    ComponentsBuilder::new()
        .security_scheme(
            "bearerAuth",
            SecurityScheme::Http(
                HttpBuilder::new()
                    .scheme(HttpAuthScheme::Bearer)
                    .bearer_format("JWT")
                    .build(),
            ),
        )
        .security_scheme(
            "apiKeyAuth",
            SecurityScheme::ApiKey(ApiKey::Header(ApiKeyValue::new("X-Api-Key"))),
        )
        // ---- error envelope -------------------------------------------------
        .schema(
            "ErrorEnvelope",
            obj("Uniform error envelope returned by every non-2xx response").property(
                "error",
                obj("")
                    .property("code", s("Machine-readable code, e.g. bad_request / not_found / conflict"))
                    .property("message", s("Human-readable message"))
                    .required("code")
                    .required("message"),
            )
            .required("error"),
        )
        // ---- auth ------------------------------------------------------------
        .schema(
            "LoginRequest",
            obj("")
                .property("username", s(""))
                .property("password", s(""))
                .required("username")
                .required("password"),
        )
        .schema(
            "User",
            obj("")
                .property("user_id", i(""))
                .property("username", s(""))
                .property("email", s(""))
                .property("display_name", s("Nullable"))
                .property("roles", arr(s("Role name")).description(Some("STANDARD_USER / OPERATIONS_USER / ADMINISTRATOR"))),
        )
        .schema(
            "LoginResponse",
            obj("")
                .property("token", s("JWT bearer token (HS256)"))
                .property("expires_at", s("RFC3339 expiry timestamp"))
                .property("user", sref("User"))
                .required("token")
                .required("user"),
        )
        // ---- uploads / feeds ---------------------------------------------------
        .schema(
            "FeedUpload",
            obj("One uploaded feed file and its lifecycle state")
                .property("feed_id", s(""))
                .property("parent_feed_id", s("Set on reloads — the reverted feed this one replaces (nullable)"))
                .property("source_system", s(""))
                .property("feed_type", s(""))
                .property("source_file_name", s(""))
                .property("business_date", s("YYYY-MM-DD"))
                .property("comments", s("Nullable"))
                .property("upload_timestamp", s("UTC ISO-8601"))
                .property("uploaded_by", s(""))
                .property("file_size_bytes", i(""))
                .property("checksum_sha256", s(""))
                .property("file_version", i(""))
                .property("storage_path", s(""))
                .property("file_storage_id", i("Nullable"))
                .property("status", s("UPLOADED / VALIDATING / VALIDATION_FAILED / VALIDATED / LOADING / LOAD_FAILED / LOADED / CERTIFIED / CONSUMED / REVERTING / REVERTED / RELOADING / RELOADED / ARCHIVED")),
        )
        .schema(
            "UploadResponse",
            obj("")
                .property("feed", sref("FeedUpload"))
                .property("parsed_record_count", i("Rows staged into STAGING_RECORD"))
                .property("headers", arr(s("Header column name"))),
        )
        .schema(
            "DeleteUploadResponse",
            obj("")
                .property("feed_id", s(""))
                .property("status_was", s("Status the feed was in before deletion"))
                .property("file_removed", b("Whether the stored file directory was removed")),
        )
        .schema(
            "StagingPage",
            obj("")
                .property("total", i("Total staged rows for the feed"))
                .property(
                    "records",
                    arr(obj("")
                        .property("source_row_number", i(""))
                        .property("payload", obj("Raw row as parsed from the file (header → value)"))),
                ),
        )
        .schema(
            "StatusHistoryEntry",
            obj("")
                .property("history_id", i(""))
                .property("feed_id", s(""))
                .property("from_status", s("Nullable — null for the initial UPLOADED entry"))
                .property("to_status", s(""))
                .property("changed_by", s(""))
                .property("changed_at", s(""))
                .property("notes", s("Nullable")),
        )
        // ---- validation / load / revert -----------------------------------------
        .schema(
            "ValidationFinding",
            obj("")
                .property("source_row_number", i("Nullable for feed-level findings"))
                .property("schema_id", i("Nullable"))
                .property("source_column", s("Nullable"))
                .property("target_column", s("Nullable"))
                .property("rule_id", i("Nullable"))
                .property("rule_name", s(""))
                .property("severity", s("ERROR / WARNING"))
                .property("message", s("")),
        )
        .schema(
            "ValidationResult",
            obj("")
                .property("run_id", i("Persisted VALIDATION_RUN id (nullable)"))
                .property("feed_id", s(""))
                .property("started_at", s(""))
                .property("completed_at", s(""))
                .property("duration_ms", i(""))
                .property("overall_status", s("PASSED / WARNING / FAILED"))
                .property(
                    "summary",
                    obj("")
                        .property("total_records", i(""))
                        .property("passed_records", i(""))
                        .property("failed_records", i(""))
                        .property("warning_records", i(""))
                        .property("error_count", i(""))
                        .property("warning_count", i("")),
                )
                .property("findings", arr(sref("ValidationFinding"))),
        )
        .schema(
            "LoadRequest",
            obj("Optional body — omit entirely for a plain load")
                .property(
                    "ignore_rule_ids",
                    arr(i("Validation rule id"))
                        .description(Some("Rule IDs whose ERROR findings are bypassed for THIS load only (force-load). Each bypass is written to FEED_AUDIT.")),
                ),
        )
        .schema(
            "LoadResult",
            obj("")
                .property("feed_id", s(""))
                .property("status", s("LOADED / RELOADED / LOAD_FAILED"))
                .property(
                    "schemas",
                    arr(obj("")
                        .property("schema_id", i(""))
                        .property("target_schema", s(""))
                        .property("target_table", s(""))
                        .property("view_name", s(""))
                        .property("rows_loaded", i(""))),
                )
                .property("total_rows", i(""))
                .property("duration_ms", i(""))
                .property("validation_run_id", i("Nullable")),
        )
        .schema(
            "RevertRequest",
            obj("").property("reason", s("Mandatory audit reason")).required("reason"),
        )
        .schema(
            "RevertResponse",
            obj("")
                .property("feed_id", s(""))
                .property("records_reverted", i("")),
        )
        // ---- ingestion / inspect ---------------------------------------------
        .schema(
            "ScanReport",
            obj("Result of scanning every configured drop folder")
                .property("scanned_at", s(""))
                .property("feeds_scanned", i("Feed-type configs with a drop_folder_path"))
                .property(
                    "new",
                    arr(obj("")
                        .property("source_system", s(""))
                        .property("feed_type", s(""))
                        .property("file_name", s(""))
                        .property("feed_id", s(""))
                        .property("business_date", s(""))
                        .property("staged_rows", i(""))),
                )
                .property(
                    "skipped_duplicate",
                    arr(obj("")
                        .property("source_system", s(""))
                        .property("feed_type", s(""))
                        .property("file_name", s(""))
                        .property("reason", s(""))),
                )
                .property(
                    "skipped_unmatched",
                    arr(obj("")
                        .property("source_system", s(""))
                        .property("feed_type", s(""))
                        .property("file_name", s(""))
                        .property("reason", s(""))),
                )
                .property(
                    "errors",
                    arr(obj("")
                        .property("source_system", s(""))
                        .property("feed_type", s(""))
                        .property("file_name", s(""))
                        .property("error", s(""))),
                ),
        )
        .schema(
            "InspectResponse",
            obj("Header/sample preview of an uploaded CSV — nothing is persisted")
                .property("file_name", s(""))
                .property("file_size_bytes", i(""))
                .property("detected_delimiter", s("COMMA / TAB / PIPE / SEMICOLON"))
                .property("headers", arr(s("")))
                .property("sample_rows", arr(arr(s("Cell value")).description(Some("Up to 5 rows"))))
                .property("total_data_rows", i("")),
        )
        // ---- query -------------------------------------------------------------
        .schema(
            "QueryRequest",
            obj("Generic JSON query spec — composed via sea-query against permission-checked views/system tables")
                .property("table", s("Target table (TARGET_SCHEMA_CONFIG view) or system table (FEED_UPLOAD, DATA_LINEAGE, VALIDATION_FINDING, VALIDATION_RUN, FEED_AUDIT, FEED_RECORD_AUDIT, FEED_STATUS_HISTORY)"))
                .property("target_schema", s("Optional — disambiguates same-named tables across schemas"))
                .property("columns", arr(s("Column name; qualify as Table.Column when joins are present")))
                .property("filters", obj("Map of column → literal value or {\"op\": \"=|!=|>|>=|<|<=|LIKE|IN|NOT IN|BETWEEN|IS NULL|IS NOT NULL\", \"value\": ...}"))
                .property(
                    "sort",
                    arr(obj("")
                        .property("column", s(""))
                        .property("desc", b("Default false"))
                        .required("column")),
                )
                .property("group_by", arr(s("Column name")))
                .property(
                    "aggregations",
                    arr(obj("")
                        .property("column", s(""))
                        .property("function", s("SUM / AVG / MIN / MAX / COUNT"))
                        .property("alias", s("Optional output name"))
                        .required("column")
                        .required("function")),
                )
                .property("having", obj("Post-aggregation filter — same syntax as filters, may reference aggregation aliases"))
                .property(
                    "joins",
                    arr(obj("")
                        .property("table", s(""))
                        .property("target_schema", s("Optional"))
                        .property("join_type", s("INNER / LEFT / RIGHT / FULL — default INNER"))
                        .property(
                            "on",
                            arr(obj("")
                                .property("left", s("Column on an already-introduced table (may be qualified T.col)"))
                                .property("right", s("Column on this join's table"))
                                .required("left")
                                .required("right")),
                        )
                        .property("alias", s("Optional alias — otherwise the uppercased table name"))
                        .required("table")
                        .required("on")),
                )
                .property(
                    "pivot",
                    obj("Client-side pivot over the long-form result")
                        .property("rows", arr(s("")))
                        .property("columns", arr(s("")))
                        .property(
                            "values",
                            arr(obj("")
                                .property("column", s(""))
                                .property("function", s(""))
                                .property("alias", s(""))),
                        ),
                )
                .property("limit", i("Default 100"))
                .property("offset", i("Default 0"))
                .property("include_total", b("When true, metadata.total_records is populated with the unpaged count"))
                .required("table"),
        )
        .schema(
            "QueryResponse",
            obj("")
                .property(
                    "metadata",
                    obj("")
                        .property("query_id", i("QUERY_AUDIT id"))
                        .property("execution_ms", i(""))
                        .property("total_records", i("Nullable — only when include_total=true"))
                        .property("returned_records", i(""))
                        .property("columns", arr(s("Output column names in SELECT order"))),
                )
                .property("data", arr(obj("Result row (column → value)"))),
        )
        // ---- permissions ---------------------------------------------------------
        .schema(
            "TablePermission",
            obj("")
                .property("permission_id", i(""))
                .property("role_id", i(""))
                .property("role_name", s(""))
                .property("target_schema", s(""))
                .property("target_table", s(""))
                .property("can_read", i("0 or 1"))
                .property("can_write", i("0 or 1"))
                .property("row_filter", s("Nullable — reserved row-level filter expression")),
        )
        .schema(
            "TablePermissionUpsert",
            obj("Upsert keyed on (role_id, target_schema, target_table)")
                .property("role_id", i(""))
                .property("target_schema", s(""))
                .property("target_table", s(""))
                .property("can_read", i("0 or 1 — default 1"))
                .property("can_write", i("0 or 1 — default 0"))
                .property("row_filter", s("Optional"))
                .required("role_id")
                .required("target_schema")
                .required("target_table"),
        )
        .schema(
            "Role",
            obj("")
                .property("role_id", i(""))
                .property("role_name", s(""))
                .property("description", s("Nullable")),
        )
        // ---- api keys ------------------------------------------------------------
        .schema(
            "ApiKeyInfo",
            obj("Key metadata — the raw key is never retrievable after generation")
                .property("key_id", i(""))
                .property("user_id", i(""))
                .property("username", s(""))
                .property("name", s(""))
                .property("key_prefix", s("First 12 chars, e.g. mrk_1a2b3c4d"))
                .property("created_at", s(""))
                .property("last_used_at", s("Nullable"))
                .property("revoked", i("0 or 1")),
        )
        .schema(
            "ApiKeyCreateRequest",
            obj("").property("name", s("Label for the key")).required("name"),
        )
        .schema(
            "GeneratedApiKey",
            obj("")
                .property("key_id", i(""))
                .property("name", s(""))
                .property("api_key", s("Full key — returned ONCE, store it now"))
                .property("key_prefix", s("")),
        )
        // ---- staging ---------------------------------------------------------------
        .schema(
            "PromoteResponse",
            obj("")
                .property("schema_id", i(""))
                .property("promoted", b(""))
                .property("rows_kept", i("Active target rows retained by the promotion")),
        )
        .schema(
            "DropStagingResponse",
            obj("")
                .property("schema_id", i(""))
                .property("target_rows_deleted", i(""))
                .property("lineage_rows_deleted", i(""))
                .property("view_dropped", s("Name of the dropped SQL view")),
        )
        // ---- dashboard ---------------------------------------------------------------
        .schema(
            "Dashboard",
            obj("")
                .property("files_uploaded_today", i(""))
                .property("successful_loads_today", i(""))
                .property("failed_loads_today", i(""))
                .property("reverted_feeds_today", i(""))
                .property("pending_validation", i(""))
                .property("records_loaded_today", i(""))
                .property("validation_errors_today", i(""))
                .property("validation_warnings_today", i(""))
                .property("active_feeds_total", i(""))
                .property("last_activity", s("Nullable — latest FEED_AUDIT timestamp")),
        )
        // ---- config CRUD record schemas (create/update accept the same fields;
        //      server-assigned ids/created_* are ignored on input) ----------------
        .schema(
            "FeedTypeConfig",
            obj("")
                .property("feed_config_id", i("Server-assigned"))
                .property("source_system", s(""))
                .property("feed_type", s(""))
                .property("file_format", s("CSV / TSV / PIPE / XLSX"))
                .property("delimiter", s("Nullable"))
                .property("header_row_number", i("Default 1"))
                .property("naming_pattern", s("Nullable — e.g. corpbondDDMMYYYY.csv"))
                .property("max_file_size_bytes", i("Nullable"))
                .property("max_record_count", i("Nullable"))
                .property("duplicate_load_mode", s("STRICT / FLEXIBLE"))
                .property("allow_reload", i("0 or 1"))
                .property("allow_feed_id_reuse", i("0 or 1"))
                .property("retention_days", i("Default 90"))
                .property("downstream_consumption", i("0 or 1"))
                .property("active_flag", i("0 or 1"))
                .property("drop_folder_path", s("Nullable — e.g. data/inbox/NSE/CORPBOND"))
                .property("auto_ingest_mode", s("STAGE_ONLY / AUTO_VALIDATE / AUTO_LOAD"))
                .required("source_system")
                .required("feed_type")
                .required("file_format"),
        )
        .schema(
            "TargetSchemaConfig",
            obj("")
                .property("schema_id", i("Server-assigned"))
                .property("source_system", s(""))
                .property("feed_type", s(""))
                .property("target_schema", s(""))
                .property("target_table", s(""))
                .property("load_sequence", i(""))
                .property("active_flag", i("0 or 1"))
                .property("effective_date", s(""))
                .property("expiry_date", s("Nullable"))
                .property("is_staging", i("0 or 1"))
                .required("source_system")
                .required("feed_type")
                .required("target_schema")
                .required("target_table")
                .required("effective_date"),
        )
        .schema(
            "FieldMappingConfig",
            obj("")
                .property("mapping_id", i("Server-assigned"))
                .property("source_system", s(""))
                .property("feed_type", s(""))
                .property("schema_id", i(""))
                .property("mapping_group", s(""))
                .property("source_column", s(""))
                .property("target_column", s(""))
                .property("data_type", s("STRING / INTEGER / DECIMAL / DATE / ..."))
                .property("mandatory_flag", i("0 or 1"))
                .property("default_value", s("Nullable"))
                .property("transformation_rule", s("Nullable — e.g. UPPER, TRIM, CUSTOM:my_fn"))
                .property("effective_date", s(""))
                .property("expiry_date", s("Nullable"))
                .property("mapping_version", i(""))
                .property("active_flag", i("0 or 1"))
                .required("source_system")
                .required("feed_type")
                .required("schema_id")
                .required("source_column")
                .required("target_column")
                .required("data_type"),
        )
        .schema(
            "KeyMappingConfig",
            obj("")
                .property("key_mapping_id", i("Server-assigned"))
                .property("schema_id", i(""))
                .property("key_type", s("PRIMARY / CANDIDATE"))
                .property("key_name", s(""))
                .property("column_name", s(""))
                .property("key_sequence", i(""))
                .property("active_flag", i("0 or 1"))
                .property("effective_date", s(""))
                .property("expiry_date", s("Nullable"))
                .required("schema_id")
                .required("key_type")
                .required("key_name")
                .required("column_name"),
        )
        .schema(
            "ValidationRuleConfig",
            obj("")
                .property("rule_id", i("Server-assigned"))
                .property("source_system", s(""))
                .property("feed_type", s(""))
                .property("rule_name", s(""))
                .property("scope", s("FIELD / RECORD / FEED"))
                .property("rule_type", s("NOT_NULL / RANGE_CHECK / REGEX / DUPLICATE_CHECK / REFERENCE_LOOKUP / ..."))
                .property("parameters", obj("Rule-type-specific JSON parameters (nullable)"))
                .property("severity", s("ERROR / WARNING"))
                .property("schema_id", i("Nullable — restricts the rule to one target schema"))
                .property("version", i(""))
                .property("active_flag", i("0 or 1"))
                .required("source_system")
                .required("feed_type")
                .required("rule_name")
                .required("scope")
                .required("rule_type")
                .required("severity"),
        )
}

// ============================================================================
// Paths
// ============================================================================

/// Generic list/create/get/update/delete path pair for one config resource.
fn config_paths(paths: PathsBuilder, resource: &str, label: &str, schema: &str) -> PathsBuilder {
    let base = format!("/api/configs/{resource}");
    let item = format!("/api/configs/{resource}/{{id}}");
    paths
        .path(
            &base,
            PathItemBuilder::new()
                .operation(
                    HttpMethod::Get,
                    op("configs", &format!("List {label} entries")).response("200", json_ok("OK", arr(sref(schema)))),
                )
                .operation(
                    HttpMethod::Post,
                    op("configs", &format!("Create a {label} entry (ADMINISTRATOR)"))
                        .request_body(Some(json_body(sref(schema), "Server-assigned fields (ids, created_*) are ignored on input")))
                        .response("200", json_ok("Created", sref(schema)))
                        .response("400", err("Validation failed"))
                        .response("403", err("ADMINISTRATOR role required"))
                        .response("409", err("Duplicate")),
                )
                .build(),
        )
        .path(
            &item,
            PathItemBuilder::new()
                .operation(
                    HttpMethod::Get,
                    op("configs", &format!("Get one {label} entry"))
                        .parameter(path_param("id", ""))
                        .response("200", json_ok("OK", sref(schema)))
                        .response("404", err("Not found")),
                )
                .operation(
                    HttpMethod::Put,
                    op("configs", &format!("Update a {label} entry (ADMINISTRATOR)"))
                        .parameter(path_param("id", ""))
                        .request_body(Some(json_body(sref(schema), "Full replacement of the editable fields")))
                        .response("200", json_ok("Updated", sref(schema)))
                        .response("400", err("Validation failed"))
                        .response("403", err("ADMINISTRATOR role required"))
                        .response("404", err("Not found")),
                )
                .operation(
                    HttpMethod::Delete,
                    op("configs", &format!("Deactivate a {label} entry (ADMINISTRATOR)"))
                        .parameter(path_param("id", ""))
                        .response("204", no_content("Deactivated (soft delete — active_flag=0)"))
                        .response("403", err("ADMINISTRATOR role required"))
                        .response("404", err("Not found")),
                )
                .build(),
        )
}

fn paths() -> PathsBuilder {
    let mut paths = PathsBuilder::new()
        // ---- auth --------------------------------------------------------------
        .path(
            "/api/auth/login",
            post_item(
                OperationBuilder::new()
                    .tag("auth")
                    .summary(Some("Authenticate and obtain a JWT"))
                    .securities(Some(Vec::<SecurityRequirement>::new())) // public endpoint
                    .request_body(Some(json_body(sref("LoginRequest"), "")))
                    .response("200", json_ok("Authenticated", sref("LoginResponse")))
                    .response("400", err("Missing username/password"))
                    .response("401", err("Invalid credentials / inactive / locked account"))
                    .response("500", err("Internal error")),
            ),
        )
        // ---- uploads -----------------------------------------------------------
        .path(
            "/api/uploads",
            PathItemBuilder::new()
                .operation(
                    HttpMethod::Get,
                    op("uploads", "List feed uploads (newest first)")
                        .parameter(query_param("source_system", "", s("")))
                        .parameter(query_param("feed_type", "", s("")))
                        .parameter(query_param("status", "Lifecycle status filter", s("")))
                        .parameter(query_param("business_date", "YYYY-MM-DD", s("")))
                        .parameter(query_param("limit", "1..=1000, default 100", i("")))
                        .parameter(query_param("offset", "default 0", i("")))
                        .response("200", json_ok("OK", arr(sref("FeedUpload")))),
                )
                .operation(
                    HttpMethod::Post,
                    op("uploads", "Upload a feed file (multipart) — stages rows into STAGING_RECORD")
                        .request_body(Some(multipart_body(
                            ObjectBuilder::new()
                                .property(
                                    "file",
                                    ObjectBuilder::new()
                                        .schema_type(Type::String)
                                        .format(Some(SchemaFormat::KnownFormat(KnownFormat::Binary)))
                                        .description(Some("The CSV/TSV/PIPE file")),
                                )
                                .property("source_system", s(""))
                                .property("feed_type", s(""))
                                .property("business_date", s("YYYY-MM-DD"))
                                .property("source_file_name", s("Optional — defaults to the uploaded file name"))
                                .property("comments", s("Optional"))
                                .property("feed_id", s("Optional explicit feed id"))
                                .property("parent_feed_id", s("Optional — set when re-uploading a reverted feed (reload)"))
                                .required("file")
                                .required("source_system")
                                .required("feed_type")
                                .required("business_date"),
                            "",
                        )))
                        .response("200", json_ok("Staged", sref("UploadResponse")))
                        .response("400", err("Bad multipart / config missing / size or count limits exceeded"))
                        .response("409", err("Duplicate file (checksum) or feed id conflict")),
                )
                .build(),
        )
        .path(
            "/api/uploads/{feed_id}",
            PathItemBuilder::new()
                .operation(
                    HttpMethod::Get,
                    op("uploads", "Get one feed upload")
                        .parameter(path_param("feed_id", ""))
                        .response("200", json_ok("OK", sref("FeedUpload")))
                        .response("404", err("Not found")),
                )
                .operation(
                    HttpMethod::Delete,
                    op("uploads", "Delete a feed that never reached (or no longer lives in) target tables (OPERATIONS_USER/ADMINISTRATOR)")
                        .parameter(path_param("feed_id", ""))
                        .response("200", json_ok("Deleted", sref("DeleteUploadResponse")))
                        .response("403", err("Role check failed"))
                        .response("404", err("Not found"))
                        .response("409", err("Feed is LOADED/CERTIFIED/CONSUMED/RELOADED (revert first) or is referenced by a reload")),
                )
                .build(),
        )
        .path(
            "/api/uploads/{feed_id}/staging",
            get_item(
                op("uploads", "Page through the staged (raw) rows of a feed")
                    .parameter(path_param("feed_id", ""))
                    .parameter(query_param("limit", "1..=5000, default 100", i("")))
                    .parameter(query_param("offset", "default 0", i("")))
                    .response("200", json_ok("OK", sref("StagingPage"))),
            ),
        )
        // ---- feed lifecycle -------------------------------------------------------
        .path(
            "/api/feeds/{feed_id}/validate",
            post_item(
                op("feeds", "Run all configured validation rules and persist a VALIDATION_RUN")
                    .parameter(path_param("feed_id", ""))
                    .response("200", json_ok("Validation completed (check overall_status)", sref("ValidationResult")))
                    .response("404", err("Not found"))
                    .response("409", err("Feed not in UPLOADED / VALIDATED / VALIDATION_FAILED")),
            ),
        )
        .path(
            "/api/feeds/{feed_id}/load",
            post_item(
                op("feeds", "Load the feed into every configured target schema — all-or-nothing (OPERATIONS_USER/ADMINISTRATOR)")
                    .parameter(path_param("feed_id", ""))
                    .request_body(Some(RequestBodyBuilder::new()
                        .description(Some("Optional — pass ignore_rule_ids to force-load past ERROR findings"))
                        .required(Some(Required::False))
                        .content("application/json", Content::new(Some(sref("LoadRequest"))))
                        .build()))
                    .response("200", json_ok("Loaded", sref("LoadResult")))
                    .response("403", err("Role check failed"))
                    .response("404", err("Not found"))
                    .response("409", err("Feed not loadable in its current status")),
            ),
        )
        .path(
            "/api/feeds/{feed_id}/revert",
            post_item(
                op("feeds", "Revert a loaded feed — deactivates target rows, writes REVERT_HISTORY (ADMINISTRATOR)")
                    .parameter(path_param("feed_id", ""))
                    .request_body(Some(json_body(sref("RevertRequest"), "")))
                    .response("200", json_ok("Reverted", sref("RevertResponse")))
                    .response("403", err("ADMINISTRATOR role required"))
                    .response("404", err("Not found")),
            ),
        )
        .path(
            "/api/feeds/{feed_id}/certify",
            post_item(
                op("feeds", "Mark a LOADED feed as CERTIFIED (OPERATIONS_USER/ADMINISTRATOR)")
                    .parameter(path_param("feed_id", ""))
                    .response("204", no_content("Certified"))
                    .response("403", err("Role check failed"))
                    .response("404", err("Not found"))
                    .response("409", err("Illegal state transition")),
            ),
        )
        .path(
            "/api/feeds/{feed_id}/consume",
            post_item(
                op("feeds", "Mark a CERTIFIED feed as CONSUMED (OPERATIONS_USER/ADMINISTRATOR)")
                    .parameter(path_param("feed_id", ""))
                    .response("204", no_content("Consumed"))
                    .response("403", err("Role check failed"))
                    .response("404", err("Not found"))
                    .response("409", err("Illegal state transition")),
            ),
        )
        .path(
            "/api/feeds/{feed_id}/status-history",
            get_item(
                op("feeds", "Full lifecycle history of a feed (oldest first)")
                    .parameter(path_param("feed_id", ""))
                    .response("200", json_ok("OK", arr(sref("StatusHistoryEntry")))),
            ),
        )
        // ---- ingestion / inspect ----------------------------------------------------
        .path(
            "/api/ingestion/scan",
            post_item(
                op("ingestion", "Scan every configured drop folder and stage any new files (OPERATIONS_USER/ADMINISTRATOR)")
                    .response("200", json_ok("Scan report", sref("ScanReport")))
                    .response("403", err("Role check failed")),
            ),
        )
        .path(
            "/api/inspect/csv",
            post_item(
                op("ingestion", "Inspect a CSV without saving — headers, delimiter, 5 sample rows")
                    .request_body(Some(multipart_body(
                        ObjectBuilder::new()
                            .property(
                                "file",
                                ObjectBuilder::new()
                                    .schema_type(Type::String)
                                    .format(Some(SchemaFormat::KnownFormat(KnownFormat::Binary))),
                            )
                            .required("file"),
                        "",
                    )))
                    .response("200", json_ok("OK", sref("InspectResponse")))
                    .response("400", err("Missing/empty file or unparseable CSV")),
            ),
        )
        // ---- query -------------------------------------------------------------------
        .path(
            "/api/data/query",
            post_item(
                op("query", "Run a generic JSON query against permission-checked target views / system tables")
                    .request_body(Some(json_body(sref("QueryRequest"), "")))
                    .response("200", json_ok("Result set", sref("QueryResponse")))
                    .response("400", err("Table/column not in allow-list or malformed spec"))
                    .response("403", err("No read permission on a referenced table")),
            ),
        )
        // ---- permissions ----------------------------------------------------------------
        .path(
            "/api/permissions/tables",
            PathItemBuilder::new()
                .operation(
                    HttpMethod::Get,
                    op("permissions", "List table permissions (role × table grants)")
                        .response("200", json_ok("OK", arr(sref("TablePermission")))),
                )
                .operation(
                    HttpMethod::Post,
                    op("permissions", "Create or update a table permission (ADMINISTRATOR)")
                        .request_body(Some(json_body(sref("TablePermissionUpsert"), "")))
                        .response("200", json_ok("Upserted", sref("TablePermission")))
                        .response("403", err("ADMINISTRATOR role required")),
                )
                .build(),
        )
        .path(
            "/api/permissions/tables/{id}",
            PathItemBuilder::new()
                .operation(
                    HttpMethod::Delete,
                    op("permissions", "Delete a table permission (ADMINISTRATOR)")
                        .parameter(path_param("id", "permission_id"))
                        .response("204", no_content("Deleted"))
                        .response("403", err("ADMINISTRATOR role required"))
                        .response("404", err("Not found")),
                )
                .build(),
        )
        .path(
            "/api/permissions/roles",
            get_item(
                op("permissions", "List the three seeded roles")
                    .response("200", json_ok("OK", arr(sref("Role")))),
            ),
        )
        // ---- api keys ----------------------------------------------------------------------
        .path(
            "/api/apikeys",
            PathItemBuilder::new()
                .operation(
                    HttpMethod::Get,
                    op("apikeys", "List API keys — own keys; ADMINISTRATOR sees all")
                        .response("200", json_ok("OK", arr(sref("ApiKeyInfo")))),
                )
                .operation(
                    HttpMethod::Post,
                    op("apikeys", "Generate a new API key (full key returned once)")
                        .request_body(Some(json_body(sref("ApiKeyCreateRequest"), "")))
                        .response("200", json_ok("Generated", sref("GeneratedApiKey")))
                        .response("400", err("Key name required")),
                )
                .build(),
        )
        .path(
            "/api/apikeys/{key_id}",
            PathItemBuilder::new()
                .operation(
                    HttpMethod::Delete,
                    op("apikeys", "Revoke an API key — owner or ADMINISTRATOR")
                        .parameter(path_param("key_id", ""))
                        .response("204", no_content("Revoked"))
                        .response("404", err("Not found / not yours")),
                )
                .build(),
        )
        // ---- staging schemas -----------------------------------------------------------------
        .path(
            "/api/staging/{schema_id}/promote",
            post_item(
                op("staging", "Promote a staging schema to production — metadata flip, data stays (ADMINISTRATOR)")
                    .parameter(path_param("schema_id", ""))
                    .response("200", json_ok("Promoted", sref("PromoteResponse")))
                    .response("400", err("Schema is not marked as staging"))
                    .response("403", err("ADMINISTRATOR role required"))
                    .response("404", err("Not found")),
            ),
        )
        .path(
            "/api/staging/{schema_id}/drop",
            post_item(
                op("staging", "Drop a staging schema — hard-deletes its target/lineage rows, drops the view (ADMINISTRATOR)")
                    .parameter(path_param("schema_id", ""))
                    .response("200", json_ok("Dropped", sref("DropStagingResponse")))
                    .response("400", err("Refusing to drop a non-staging schema"))
                    .response("403", err("ADMINISTRATOR role required"))
                    .response("404", err("Not found")),
            ),
        )
        // ---- platform ---------------------------------------------------------------------------
        .path(
            "/api/db/overview",
            get_item(
                op("platform", "Live database overview — every target schema/table with columns, keys and row counts")
                    .response("200", json_ok("OK", obj("{ schemas: [{target_schema, tables: [{schema_id, source_system, feed_type, target_table, view_name, active_flag, is_staging, columns[], primary_key[], candidate_keys[], active_rows, reverted_rows, total_rows}]}], totals: {schema_count, table_count, active_target_rows, reverted_target_rows, lineage_rows, staging_rows} }"))),
            ),
        )
        .path(
            "/api/docs/manual",
            get_item(
                op("platform", "User manual JSON assembled from live config (roles, feed types, schemas) + static reference")
                    .response("200", json_ok("OK", obj("{ app_name, generated_at, sections: [{title, content_md, items?}] }"))),
            ),
        )
        .path(
            "/api/docs/query",
            get_item(
                op("platform", "Query-design reference — system-table allow-lists, target views, example query bodies")
                    .response("200", json_ok("OK", obj("{ system_tables[], target_views[], request_schema }"))),
            ),
        )
        .path(
            "/api/dashboard",
            get_item(
                op("platform", "Operational dashboard counters (today + totals)")
                    .response("200", json_ok("OK", sref("Dashboard"))),
            ),
        );

    // ---- config CRUD (five resources, same list/create/get/update/delete shape) ----
    paths = config_paths(paths, "feed-types", "feed type config", "FeedTypeConfig");
    paths = config_paths(paths, "target-schemas", "target schema config", "TargetSchemaConfig");
    paths = config_paths(paths, "field-mappings", "field mapping config", "FieldMappingConfig");
    paths = config_paths(paths, "key-mappings", "key mapping config", "KeyMappingConfig");
    paths = config_paths(paths, "validation-rules", "validation rule config", "ValidationRuleConfig");

    paths
}

// ============================================================================
// Document assembly
// ============================================================================

/// Build the full OpenAPI document served at `/api/openapi.json`.
pub fn spec() -> OpenApi {
    OpenApiBuilder::new()
        .info(
            InfoBuilder::new()
                .title("MRDCP — Market Risk Data Congestion Portal API")
                .version(env!("CARGO_PKG_VERSION"))
                .description(Some(
                    "Data-quality / lineage / query platform. CSV feeds are staged, validated, \
                     loaded into target tables (full audit + revert), and queried via one generic \
                     JSON query endpoint.\n\n\
                     **Authentication:** every endpoint except `POST /api/auth/login` requires \
                     either a `Authorization: Bearer <JWT>` header (obtain via login) or an \
                     `X-Api-Key: mrk_...` header (manage under API Keys).\n\n\
                     **Errors:** every non-2xx response uses the envelope \
                     `{ \"error\": { \"code\", \"message\" } }`.",
                ))
                .build(),
        )
        .tags(Some([
            tag("auth", "Login / session"),
            tag("uploads", "Feed file upload, listing and staged-row access"),
            tag("feeds", "Feed lifecycle: validate → load → certify → consume, revert, history"),
            tag("ingestion", "Drop-folder scanning and ad-hoc CSV inspection"),
            tag("query", "Generic JSON query API over permission-checked tables"),
            tag("configs", "Config-over-code CRUD: feed types, target schemas, field/key mappings, validation rules"),
            tag("permissions", "Role-based table permissions"),
            tag("apikeys", "API key management (X-Api-Key auth)"),
            tag("staging", "Staging-schema promote / drop"),
            tag("platform", "Dashboard, DB overview and generated documentation"),
        ]))
        // Global requirement: bearer JWT OR API key (login overrides with security: []).
        .security(Some([
            SecurityRequirement::new("bearerAuth", Vec::<String>::new()),
            SecurityRequirement::new("apiKeyAuth", Vec::<String>::new()),
        ]))
        .components(Some(components().build()))
        .paths(paths().build())
        .build()
}

fn tag(name: &str, description: &str) -> utoipa::openapi::Tag {
    utoipa::openapi::tag::TagBuilder::new()
        .name(name)
        .description(Some(description))
        .build()
}

#[cfg(test)]
mod tests {
    use super::spec;

    #[test]
    fn spec_serializes_with_expected_paths_and_security() {
        let json = serde_json::to_value(spec()).expect("spec must serialize");

        // Representative paths from every group.
        let paths = json["paths"].as_object().expect("paths object");
        for p in [
            "/api/auth/login",
            "/api/uploads",
            "/api/uploads/{feed_id}",
            "/api/uploads/{feed_id}/staging",
            "/api/feeds/{feed_id}/validate",
            "/api/feeds/{feed_id}/load",
            "/api/feeds/{feed_id}/revert",
            "/api/feeds/{feed_id}/certify",
            "/api/feeds/{feed_id}/consume",
            "/api/feeds/{feed_id}/status-history",
            "/api/ingestion/scan",
            "/api/inspect/csv",
            "/api/data/query",
            "/api/permissions/tables",
            "/api/permissions/tables/{id}",
            "/api/permissions/roles",
            "/api/apikeys",
            "/api/apikeys/{key_id}",
            "/api/staging/{schema_id}/promote",
            "/api/staging/{schema_id}/drop",
            "/api/db/overview",
            "/api/docs/manual",
            "/api/docs/query",
            "/api/dashboard",
            "/api/configs/feed-types",
            "/api/configs/feed-types/{id}",
            "/api/configs/target-schemas",
            "/api/configs/field-mappings",
            "/api/configs/key-mappings",
            "/api/configs/validation-rules",
        ] {
            assert!(paths.contains_key(p), "missing path {p}");
        }

        // Global security = bearer OR api key; login opts out with security: [].
        let global = json["security"].as_array().expect("global security");
        assert_eq!(global.len(), 2);
        let login_sec = &json["paths"]["/api/auth/login"]["post"]["security"];
        assert_eq!(login_sec.as_array().map(Vec::len), Some(0), "login must be public");

        // Both schemes registered.
        let schemes = json["components"]["securitySchemes"].as_object().unwrap();
        assert!(schemes.contains_key("bearerAuth"));
        assert!(schemes.contains_key("apiKeyAuth"));

        // Error envelope + a few load-bearing schemas exist.
        let schemas = json["components"]["schemas"].as_object().unwrap();
        for s in ["ErrorEnvelope", "FeedUpload", "QueryRequest", "QueryResponse", "ValidationResult", "LoadResult"] {
            assert!(schemas.contains_key(s), "missing schema {s}");
        }
    }
}
