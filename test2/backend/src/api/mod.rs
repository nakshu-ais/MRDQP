pub mod admin;
pub mod apikeys;
pub mod audit;
pub mod dashboard;
pub mod db_overview;
pub mod docs;
pub mod feed_type_config;
pub mod feeds;
pub mod field_mapping_config;
pub mod ingestion;
pub mod inspect;
pub mod key_mapping_config;
pub mod openapi;
pub mod permissions;
pub mod query;
pub mod staging;
pub mod target_schema_config;
pub mod uploads;
pub mod users;
pub mod validation_rule_config;
pub mod validations;

use axum::Router;

use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .nest("/configs/feed-types", feed_type_config::routes())
        .nest("/configs/target-schemas", target_schema_config::routes())
        .nest("/configs/field-mappings", field_mapping_config::routes())
        .nest("/configs/key-mappings", key_mapping_config::routes())
        .nest("/configs/validation-rules", validation_rule_config::routes())
        .nest("/uploads", uploads::routes())
        .nest("/feeds", feeds::routes())
        .nest("/users", users::routes())
        .merge(validations::routes())
        .merge(audit::routes())
        .merge(query::routes())
        .merge(dashboard::routes())
        .merge(admin::routes())
        .merge(ingestion::routes())
        .merge(db_overview::routes())
        .merge(docs::routes())
        .merge(inspect::routes())
        .merge(staging::routes())
        .merge(permissions::routes())
        .merge(apikeys::routes())
}
