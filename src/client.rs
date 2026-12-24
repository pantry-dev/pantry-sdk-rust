//! Pantry client facade: `PantryClient::new` (anon) / `service` (server key).

use crate::auth::AuthClient;
use crate::error::PantryError;
use crate::http::{HttpClient, OnToken};
use crate::query::QueryBuilder;
use crate::realtime::RealtimeChannel;
use crate::storage::StorageClient;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SqlResult {
    #[serde(default)]
    pub columns: Vec<String>,
    #[serde(default)]
    pub rows: Vec<serde_json::Map<String, Value>>,
    #[serde(default)]
    pub total: i64,
}

/// Pantry project client.
#[derive(Clone)]
pub struct PantryClient {
    pub auth: AuthClient,
    pub storage: StorageClient,
    http: HttpClient,
}

impl PantryClient {
    pub fn new(url: &str, key: Option<&str>) -> Self {
        Self::with_options(url, key, None, None, None, None, false)
    }

    pub fn service(url: &str, service_key: &str) -> Self {
        Self::with_options(url, Some(service_key), None, None, None, None, true)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn with_options(
        url: &str,
        key: Option<&str>,
        project_id: Option<&str>,
        project_path: Option<&str>,
        access_token: Option<String>,
        on_token: Option<OnToken>,
        service_key: bool,
    ) -> Self {
        let http = HttpClient::new(url, key, project_id, project_path, access_token, on_token, service_key);
        Self {
            auth: AuthClient::new(http.clone()),
            storage: StorageClient::new(http.clone()),
            http,
        }
    }

    pub fn from(&self, table: &str) -> QueryBuilder {
        QueryBuilder::new(self.http.clone(), table)
    }

    /// Run one read-only SELECT inside this project's schema (service key
    /// only). The anon client refuses locally instead of a round trip.
    pub async fn sql(&self, query: &str) -> Result<SqlResult, PantryError> {
        if !self.http.is_service_key() {
            return Err(PantryError::new(
                "sql() requires a service (server) key: use PantryClient::service(...). Never embed it in a browser.",
                0,
            ));
        }
        let mut result: SqlResult = self
            .http
            .post_json(
                &self.http.project_url("database", "/sql/query"),
                &json!({"sql": query}),
            )
            .await?;
        if result.columns.is_empty() && result.rows.is_empty() {
            // server may omit both on empty results; keep defaults
        }
        Ok(std::mem::take(&mut result))
    }

    pub fn channel(&self, name: &str) -> RealtimeChannel {
        RealtimeChannel::new(self.http.clone(), name)
    }

    /// Raw escape hatch for service-side administration (collections, buckets).
    pub fn http_client(&self) -> &HttpClient {
        &self.http
    }
}
