//! Storage client (mirrors the JS StorageClient / BucketClient).

use crate::error::PantryError;
use crate::http::{percent_encode, storage_path, HttpClient};
use crate::types::{Bucket, BucketView, SignedUrlResult, StorageObject};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Clone)]
pub struct StorageClient {
    http: HttpClient,
}

#[derive(Debug, Clone, Default)]
pub struct CreateBucketOpts {
    pub max_file_mb: Option<i64>,
    pub public: Option<bool>,
    pub allowed_mimes: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default)]
pub struct UpdateBucketOpts {
    pub name: Option<String>,
    pub max_file_mb: Option<i64>,
    pub public: Option<bool>,
    pub allowed_mimes: Option<Vec<String>>,
}

impl StorageClient {
    pub fn new(http: HttpClient) -> Self {
        Self { http }
    }

    pub fn from(&self, bucket: &str) -> BucketClient {
        BucketClient {
            http: self.http.clone(),
            bucket: bucket.to_string(),
        }
    }

    pub async fn list_buckets(&self) -> Result<Vec<Bucket>, PantryError> {
        #[derive(Deserialize)]
        struct Resp {
            #[serde(default)]
            items: Option<Vec<Bucket>>,
        }
        let resp: Resp = self.http.get(&self.http.project_url("storage", "/buckets")).await?;
        Ok(resp.items.unwrap_or_default())
    }

    pub async fn create_bucket(
        &self,
        name: &str,
        opts: CreateBucketOpts,
    ) -> Result<Bucket, PantryError> {
        let mut body = json!({"name": name});
        if let Some(v) = opts.max_file_mb {
            body["max_file_mb"] = json!(v);
        }
        if let Some(v) = opts.public {
            body["public"] = json!(v);
        }
        if let Some(v) = opts.allowed_mimes {
            body["allowed_mimes"] = json!(v);
        }
        self.http
            .post_json(&self.http.project_url("storage", "/buckets"), &body)
            .await
    }

    pub async fn update_bucket(
        &self,
        name: &str,
        patch: UpdateBucketOpts,
    ) -> Result<Bucket, PantryError> {
        let mut body = json!({});
        if let Some(v) = patch.name {
            body["name"] = json!(v);
        }
        if let Some(v) = patch.max_file_mb {
            body["max_file_mb"] = json!(v);
        }
        if let Some(v) = patch.public {
            body["public"] = json!(v);
        }
        if let Some(v) = patch.allowed_mimes {
            body["allowed_mimes"] = json!(v);
        }
        self.http
            .patch_json(
                &self.http
                    .project_url("storage", &format!("/buckets/{}", percent_encode(name))),
                &body,
            )
            .await
    }
}

#[derive(Clone)]
pub struct BucketClient {
    http: HttpClient,
    pub bucket: String,
}

impl BucketClient {
    fn url(&self, path: &str) -> String {
        self.http.project_url("storage", path)
    }

    fn object_url(&self, path: &str) -> String {
        self.url(&storage_path(&self.bucket, Some(path)))
    }

    pub async fn list(
        &self,
        prefix: &str,
        limit: Option<i64>,
        offset: Option<i64>,
    ) -> Result<BucketView, PantryError> {
        let mut qs: Vec<(String, String)> = Vec::new();
        if !prefix.is_empty() {
            qs.push(("prefix".to_string(), prefix.to_string()));
        }
        if let Some(v) = limit {
            qs.push(("limit".to_string(), v.to_string()));
        }
        if let Some(v) = offset {
            qs.push(("offset".to_string(), v.to_string()));
        }
        let suffix = if qs.is_empty() {
            String::new()
        } else {
            format!(
                "?{}",
                qs.iter()
                    .map(|(k, v)| format!("{}={}", percent_encode(k), percent_encode(v)))
                    .collect::<Vec<_>>()
                    .join("&")
            )
        };
        let url = format!("{}{}", self.url(&storage_path(&self.bucket, None)), suffix);
        self.http.get(&url).await
    }

    pub async fn upload(
        &self,
        path: &str,
        data: Vec<u8>,
        content_type: Option<&str>,
    ) -> Result<StorageObject, PantryError> {
        self.http
            .put_bytes(&self.object_url(path), data, content_type)
            .await
    }

    pub async fn download(&self, path: &str) -> Result<Vec<u8>, PantryError> {
        self.http.blob("GET", &self.object_url(path)).await
    }

    pub async fn remove(&self, path: &str) -> Result<(), PantryError> {
        self.http.delete(&self.object_url(path)).await
    }

    pub async fn move_object(
        &self,
        from: &str,
        to: &str,
    ) -> Result<StorageObject, PantryError> {
        self.http
            .patch_json(&self.object_url(from), &json!({"path": to}))
            .await
    }

    /// Mint a signed URL. The object path travels in the body because the
    /// object route is a catch-all (`*key`) and Gin forbids a suffix after it.
    pub async fn signed_url(
        &self,
        path: &str,
        expires_in: i64,
    ) -> Result<SignedUrlResult, PantryError> {
        #[derive(Deserialize)]
        struct Resp {
            #[serde(default)]
            signed_url: Option<String>,
            #[serde(default)]
            url: Option<String>,
            #[serde(default)]
            path: Option<String>,
            #[serde(default)]
            expires_at: Option<Value>,
        }
        let resp: Resp = self
            .http
            .post_json(
                &self.url(&format!(
                    "/buckets/{}/signed-url",
                    percent_encode(&self.bucket)
                )),
                &json!({"path": path, "expires_in": if expires_in == 0 { 3600 } else { expires_in }}),
            )
            .await?;
        let signed = resp.signed_url.or(resp.url).unwrap_or_default();
        let signed = if !signed.is_empty() && !signed.starts_with("http") {
            format!("{}{}", self.http.base_url, signed)
        } else {
            signed
        };
        let exp = match resp.expires_at {
            Some(Value::Number(n)) => n.as_i64().unwrap_or(0),
            Some(Value::String(s)) => s.parse().unwrap_or(0),
            _ => 0,
        };
        Ok(SignedUrlResult {
            signed_url: signed,
            path: resp.path.unwrap_or_else(|| path.to_string()),
            expires_at: exp,
        })
    }
}
