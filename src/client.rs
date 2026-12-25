//! Pantry client facade: `PantryClient::new` (anon) / `service` (server key).

use crate::auth::AuthClient;
use crate::error::PantryError;
use crate::http::{percent_encode, HttpClient, OnToken};
use crate::query::QueryBuilder;
use crate::realtime::RealtimeChannel;
use crate::storage::StorageClient;
use crate::types::{Collection, Field, Permission, PermissionInput};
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
        let result: SqlResult = self
            .http
            .post_json(
                &self.http.project_url("database", "/sql/query"),
                &json!({"sql": query}),
            )
            .await?;
        Ok(result)
    }

    pub fn channel(&self, name: &str) -> RealtimeChannel {
        RealtimeChannel::new(self.http.clone(), name)
    }

    // -- Schema (collections & fields; service key required by the API) ----

    fn collections_url(&self, suffix: &str) -> String {
        self.http.project_url("database", &format!("/collections{suffix}"))
    }

    /// List the project's collections with their fields.
    pub async fn list_collections(&self) -> Result<Vec<Collection>, PantryError> {
        #[derive(Deserialize)]
        struct Page {
            #[serde(default)]
            items: Vec<Collection>,
        }
        let page: Page = self.http.get(&self.collections_url("")).await?;
        Ok(page.items)
    }

    /// Fetch one collection (with fields) by name.
    pub async fn get_collection(&self, name: &str) -> Result<Collection, PantryError> {
        self.http
            .get(&self.collections_url(&format!("/{}", percent_encode(name))))
            .await
    }

    /// Create a collection with the given fields.
    pub async fn create_collection(
        &self,
        name: &str,
        fields: &[Field],
    ) -> Result<Collection, PantryError> {
        let body = json!({
            "name": name,
            "fields": serde_json::to_value(fields).map_err(|e| PantryError::new(e.to_string(), 0))?,
        });
        self.http.post_json(&self.collections_url(""), &body).await
    }

    /// Delete a collection and all of its rows.
    pub async fn delete_collection(&self, name: &str) -> Result<(), PantryError> {
        self.http
            .delete(&self.collections_url(&format!("/{}", percent_encode(name))))
            .await
    }

    /// Add one field to a collection; returns the updated collection.
    pub async fn add_field(
        &self,
        collection: &str,
        field: &Field,
    ) -> Result<Collection, PantryError> {
        let body = serde_json::to_value(field).map_err(|e| PantryError::new(e.to_string(), 0))?;
        self.http
            .post_json(
                &self.collections_url(&format!("/{}/fields", percent_encode(collection))),
                &body,
            )
            .await
    }

    // -- Row permissions (service key required by the API) -----------------

    fn permissions_url(&self, collection: &str) -> String {
        self.collections_url(&format!("/{}/permissions", percent_encode(collection)))
    }

    /// List the grants (permissions) of one collection.
    pub async fn list_permissions(&self, collection: &str) -> Result<Vec<Permission>, PantryError> {
        #[derive(Deserialize)]
        struct Page {
            #[serde(default)]
            items: Vec<Permission>,
        }
        let page: Page = self.http.get(&self.permissions_url(collection)).await?;
        Ok(page.items)
    }

    /// Create or replace one subject's grant on a collection. An empty
    /// `subject_id` is sent as `"*"` (the stored wildcard id).
    pub async fn set_permissions(
        &self,
        collection: &str,
        permission: &PermissionInput,
    ) -> Result<Permission, PantryError> {
        let mut permission = permission.clone();
        if permission.subject_id.is_empty() {
            permission.subject_id = "*".to_string();
        }
        let body = serde_json::to_value(&permission).map_err(|e| PantryError::new(e.to_string(), 0))?;
        self.http.put_json(&self.permissions_url(collection), &body).await
    }

    /// Remove every grant of one subject on a collection. For any/anon/
    /// authenticated role subjects pass `""` (stored as `"*"`).
    pub async fn delete_permissions(
        &self,
        collection: &str,
        subject_type: &str,
        subject_id: &str,
    ) -> Result<(), PantryError> {
        let subject_id = if subject_id.is_empty() { "*" } else { subject_id };
        let body = json!({"subject_type": subject_type, "subject_id": subject_id});
        self.http.delete_json(&self.permissions_url(collection), &body).await
    }

    /// Raw escape hatch for service-side administration (collections, buckets).
    pub fn http_client(&self) -> &HttpClient {
        &self.http
    }
}
