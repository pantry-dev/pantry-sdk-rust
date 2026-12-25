use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

/// One collection record. Pantry collections are schemaless at the client.
pub type Row = HashMap<String, Value>;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PantryUser {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub email_verified: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Value>,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PantrySession {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub user_id: String,
    #[serde(default)]
    pub expires_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TokenPayload {
    #[serde(default)]
    pub user: Option<PantryUser>,
    #[serde(default)]
    pub session: Option<PantrySession>,
    #[serde(default)]
    pub access_token: Option<String>,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub token_type: Option<String>,
    #[serde(default)]
    pub expires_at: Option<String>,
    #[serde(default)]
    pub refresh_expires_at: Option<String>,
    #[serde(default)]
    pub verification_required: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ListResult {
    #[serde(default)]
    pub items: Vec<Row>,
    #[serde(default)]
    pub total: i64,
    #[serde(default)]
    pub limit: i64,
    #[serde(default)]
    pub offset: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Bucket {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub max_file_mb: Option<i64>,
    #[serde(default)]
    pub public: bool,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StorageObject {
    #[serde(default)]
    pub bucket: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub size_bytes: i64,
    #[serde(default)]
    pub content_type: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BucketView {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub max_file_mb: Option<i64>,
    #[serde(default)]
    pub public: bool,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub objects: Vec<StorageObject>,
    #[serde(default)]
    pub total: i64,
    #[serde(default)]
    pub limit: i64,
    #[serde(default)]
    pub offset: i64,
}

/// One collection field, as returned by the API and as accepted by
/// `create_collection` / `add_field`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Field {
    #[serde(default)]
    pub name: String,
    /// string|text|integer|float|boolean|datetime|json
    #[serde(default)]
    pub r#type: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub required: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub unique: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub position: i64,
}

fn is_zero(n: &i64) -> bool {
    *n == 0
}

fn is_false(v: &bool) -> bool {
    !*v
}

/// A collection definition with its fields.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Collection {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub fields: Vec<Field>,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

/// One subject grant on a collection.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Permission {
    #[serde(default)]
    pub collection: String,
    /// user|team|any|anon|authenticated
    #[serde(default)]
    pub subject_type: String,
    #[serde(default)]
    pub subject_id: String,
    /// create|read|update|delete
    #[serde(default)]
    pub actions: Vec<String>,
    #[serde(default)]
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub using: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<Value>,
}

/// Body of `set_permissions`. `using`/`check` are row-filter groups;
/// `None` means unrestricted.
#[derive(Debug, Clone, Serialize, Default)]
pub struct PermissionInput {
    pub subject_type: String,
    pub subject_id: String,
    pub actions: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub using: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SignedUrlResult {
    pub signed_url: String,
    pub path: String,
    pub expires_at: i64,
}
