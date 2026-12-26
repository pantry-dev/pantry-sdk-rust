//! HTTP plumbing: project-URL parsing and the
//! `{request_id,status,data|error}` envelope.

use crate::error::PantryError;
use reqwest::header::HeaderMap;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use std::sync::Arc;

/// Pluggable transport so tests can run against a mock server without
/// changing the client. Production uses reqwest.
pub trait Transport: Send + Sync {
    fn execute<'a>(
        &'a self,
        method: &'a str,
        url: &'a str,
        headers: HeaderMap,
        body: Option<Vec<u8>>,
    ) -> futures_util::future::BoxFuture<'a, Result<(u16, Vec<u8>), PantryError>>;
}

/// Default transport backed by reqwest.
#[derive(Clone)]
pub struct ReqwestTransport {
    client: reqwest::Client,
}

impl ReqwestTransport {
    pub fn new() -> Self {
        Self {
            client: reqwest::Client::new(),
        }
    }
}

impl Default for ReqwestTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl Transport for ReqwestTransport {
    fn execute<'a>(
        &'a self,
        method: &'a str,
        url: &'a str,
        headers: HeaderMap,
        body: Option<Vec<u8>>,
    ) -> futures_util::future::BoxFuture<'a, Result<(u16, Vec<u8>), PantryError>> {
        Box::pin(async move {
            let m = match method {
                "GET" => reqwest::Method::GET,
                "POST" => reqwest::Method::POST,
                "PATCH" => reqwest::Method::PATCH,
                "PUT" => reqwest::Method::PUT,
                "DELETE" => reqwest::Method::DELETE,
                other => {
                    return Err(PantryError::new(
                        format!("unsupported method {other}"),
                        0,
                    ))
                }
            };
            let mut req = self.client.request(m, url).headers(headers);
            if let Some(b) = body {
                req = req.body(b);
            }
            let resp = req
                .send()
                .await
                .map_err(|e| PantryError::new(e.to_string(), 0))?;
            let status = resp.status().as_u16();
            let bytes = resp
                .bytes()
                .await
                .map_err(|e| PantryError::new(e.to_string(), 0))?;
            Ok((status, bytes.to_vec()))
        })
    }
}

/// Token callback invoked after a successful sign-in/sign-up/refresh.
pub type OnToken = Arc<dyn Fn(Option<String>, Option<String>, Option<crate::types::PantryUser>) + Send + Sync>;

#[derive(Debug, Deserialize)]
struct Envelope<T> {
    request_id: Option<String>,
    status: Option<String>,
    data: Option<T>,
    error: Option<crate::error::ErrorBody>,
}

#[derive(Clone)]
pub struct HttpClient {
    pub base_url: String,
    pub project_path: String,
    api_key: Option<String>,
    access_token: Option<Arc<dyn Fn() -> Option<String> + Send + Sync>>,
    pub on_token: Option<OnToken>,
    service_key_flag: bool,
    transport: Arc<dyn Transport>,
}

impl HttpClient {
    pub fn new(
        url: &str,
        key: Option<&str>,
        project_id: Option<&str>,
        project_path: Option<&str>,
        access_token: Option<String>,
        on_token: Option<OnToken>,
        service_key: bool,
    ) -> Self {
        Self::with_transport(
            url,
            key,
            project_id,
            project_path,
            access_token,
            on_token,
            service_key,
            Arc::new(ReqwestTransport::new()),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn with_transport(
        url: &str,
        key: Option<&str>,
        project_id: Option<&str>,
        project_path: Option<&str>,
        access_token: Option<String>,
        on_token: Option<OnToken>,
        service_key: bool,
        transport: Arc<dyn Transport>,
    ) -> Self {
        let trimmed = url.trim_end_matches('/');
        let (base_url, mut parsed_project_path) = match split_project_url(trimmed) {
            Some((base, path)) => (base.to_string(), Some(path.to_string())),
            None => (trimmed.to_string(), None),
        };
        if parsed_project_path.is_none() {
            let pid = project_id
                .map(|s| s.to_string())
                .or_else(|| extract_project_id(trimmed));
            match pid {
                Some(id) => parsed_project_path = Some(format!("/v1/projects/{id}")),
                None => panic!(
                    "PantryClient: pass a project URL like `https://host/v1/projects/<projectID>` or set project_id"
                ),
            }
        }
        let final_path = project_path
            .map(|p| p.trim_end_matches('/').to_string())
            .or(parsed_project_path)
            .unwrap_or_default();
        let at = access_token.map(|t| Arc::new(move || Some(t.clone())) as Arc<dyn Fn() -> Option<String> + Send + Sync>);
        Self {
            base_url,
            project_path: final_path,
            api_key: key.map(|s| s.to_string()),
            access_token: at,
            on_token,
            service_key_flag: service_key,
            transport,
        }
    }

    pub fn is_service_key(&self) -> bool {
        self.service_key_flag
    }

    pub fn url_for(&self, path: &str) -> String {
        if path.starts_with('/') {
            format!("{}{}", self.base_url, path)
        } else {
            format!("{}/{}", self.base_url, path)
        }
    }

    pub fn project_url(&self, module: &str, suffix: &str) -> String {
        self.url_for(&format!("{}/{}{}", self.project_path, module, suffix))
    }

    fn token(&self) -> Option<String> {
        self.access_token.as_ref().and_then(|f| f())
    }

    /// The configured API key, for transports such as SSE query fallback.
    pub(crate) fn api_key_value(&self) -> Option<String> {
        self.api_key.clone()
    }

    /// The current access token, for transports such as SSE query fallback.
    pub(crate) fn access_token_value(&self) -> Option<String> {
        self.token()
    }

    pub(crate) fn emit(&self, payload: &crate::types::TokenPayload) {
        if let Some(cb) = &self.on_token {
            cb(
                payload.access_token.clone(),
                payload.refresh_token.clone(),
                payload.user.clone(),
            );
        }
    }

    pub(crate) fn base_headers(&self) -> HeaderMap {
        let mut headers = HeaderMap::new();
        if let Some(k) = &self.api_key {
            if let Ok(v) = reqwest::header::HeaderValue::from_str(k) {
                headers.insert("X-Pantry-Key", v);
            }
        }
        if let Some(tok) = self.token() {
            if let Ok(v) = reqwest::header::HeaderValue::from_str(&format!("Bearer {tok}")) {
                headers.insert(reqwest::header::AUTHORIZATION, v);
            }
        }
        headers
    }

    pub async fn request<T: DeserializeOwned>(
        &self,
        method: &str,
        url: &str,
        body: Option<Vec<u8>>,
        content_type: Option<&str>,
    ) -> Result<T, PantryError> {
        let mut headers = self.base_headers();
        if let Some(ct) = content_type {
            if let Ok(v) = reqwest::header::HeaderValue::from_str(ct) {
                headers.insert(reqwest::header::CONTENT_TYPE, v);
            }
        }
        let (status, payload) = self.transport.execute(method, url, headers, body).await?;
        decode_envelope(status, &payload)
    }

    pub async fn blob(&self, method: &str, url: &str) -> Result<Vec<u8>, PantryError> {
        let headers = self.base_headers();
        let (status, payload) = self.transport.execute(method, url, headers, None).await?;
        if !(200..300).contains(&status) {
            return Err(PantryError::new(format!("request failed ({status})"), status));
        }
        Ok(payload)
    }

    pub async fn get<T: DeserializeOwned>(&self, url: &str) -> Result<T, PantryError> {
        self.request("GET", url, None, None).await
    }

    pub async fn post_json<T: DeserializeOwned>(
        &self,
        url: &str,
        body: &serde_json::Value,
    ) -> Result<T, PantryError> {
        let bytes = serde_json::to_vec(body).map_err(|e| PantryError::new(e.to_string(), 0))?;
        self.request("POST", url, Some(bytes), Some("application/json")).await
    }

    pub async fn patch_json<T: DeserializeOwned>(
        &self,
        url: &str,
        body: &serde_json::Value,
    ) -> Result<T, PantryError> {
        let bytes = serde_json::to_vec(body).map_err(|e| PantryError::new(e.to_string(), 0))?;
        self.request("PATCH", url, Some(bytes), Some("application/json")).await
    }

    pub async fn put_bytes<T: DeserializeOwned>(
        &self,
        url: &str,
        body: Vec<u8>,
        content_type: Option<&str>,
    ) -> Result<T, PantryError> {
        self.request("PUT", url, Some(body), content_type).await
    }

    pub async fn delete(&self, url: &str) -> Result<(), PantryError> {
        let _: serde_json::Value = self.request("DELETE", url, None, None).await?;
        Ok(())
    }

    pub async fn put_json<T: DeserializeOwned>(
        &self,
        url: &str,
        body: &serde_json::Value,
    ) -> Result<T, PantryError> {
        let bytes = serde_json::to_vec(body).map_err(|e| PantryError::new(e.to_string(), 0))?;
        self.request("PUT", url, Some(bytes), Some("application/json")).await
    }

    /// DELETE with a JSON body (e.g. permission removal carries the subject).
    pub async fn delete_json(&self, url: &str, body: &serde_json::Value) -> Result<(), PantryError> {
        let bytes = serde_json::to_vec(body).map_err(|e| PantryError::new(e.to_string(), 0))?;
        let _: serde_json::Value = self
            .request("DELETE", url, Some(bytes), Some("application/json"))
            .await?;
        Ok(())
    }
}

fn decode_envelope<T: DeserializeOwned>(status: u16, payload: &[u8]) -> Result<T, PantryError> {
    let text = String::from_utf8_lossy(payload);
    if text.trim().is_empty() {
        if !(200..300).contains(&status) {
            return Err(PantryError::new(format!("request failed ({status})"), status));
        }
        // Empty success body (e.g. DELETE 204): unit-ish payload.
        return serde_json::from_value::<T>(serde_json::Value::Null)
            .map_err(|e| PantryError::new(e.to_string(), status));
    }
    let env: Envelope<T> = match serde_json::from_slice(payload) {
        Ok(e) => e,
        Err(_) => {
            if !(200..300).contains(&status) {
                return Err(PantryError::new(format!("request failed ({status})"), status));
            }
            return serde_json::from_slice::<T>(payload)
                .map_err(|e| PantryError::new(e.to_string(), status));
        }
    };
    let failed = !(200..300).contains(&status) || env.status.as_deref() == Some("error");
    if failed {
        let msg = env
            .error
            .as_ref()
            .and_then(|e| e.message.clone())
            .unwrap_or_else(|| format!("request failed ({status})"));
        return Err(PantryError {
            message: msg,
            status,
            code: env.error.and_then(|e| e.code),
            request_id: env.request_id,
        });
    }
    match env.data {
        Some(d) => Ok(d),
        None => serde_json::from_value::<T>(serde_json::Value::Null)
            .map_err(|e| PantryError::new(e.to_string(), status)),
    }
}

fn split_project_url(url: &str) -> Option<(&str, &str)> {
    // Mirrors the JS regex ^(.*?)(\/v1\/projects\/[^/]+)\/?$
    let marker = "/v1/projects/";
    let idx = url.find(marker)?;
    let rest = &url[idx + marker.len()..];
    let id_len = rest.find('/').unwrap_or(rest.len());
    if id_len == 0 {
        return None;
    }
    let path_end = idx + marker.len() + id_len;
    // must be end of string (optional trailing slash already trimmed)
    if path_end != url.len() {
        return None;
    }
    Some((&url[..idx], &url[idx..path_end]))
}

fn extract_project_id(url: &str) -> Option<String> {
    let marker = "/projects/";
    let idx = url.find(marker)?;
    let rest = &url[idx + marker.len()..];
    let end = rest.find('/').unwrap_or(rest.len());
    if end == 0 {
        None
    } else {
        Some(rest[..end].to_string())
    }
}

pub fn storage_path(bucket: &str, object_path: Option<&str>) -> String {
    let mut out = format!("/buckets/{}", percent_encode(bucket));
    if let Some(p) = object_path {
        if !p.is_empty() {
            let segs: Vec<String> = p.split('/').map(percent_encode).collect();
            out.push_str("/objects/");
            out.push_str(&segs.join("/"));
        }
    }
    out
}

pub fn percent_encode(s: &str) -> String {
    // Path segment encoding: encode everything except unreserved + sub-delims
    // that are safe in a segment. Mirrors encodeURIComponent closely enough
    // for bucket/object names used by the other SDKs.
    let mut out = String::with_capacity(s.len());
    for &b in s.as_bytes() {
        let c = b as char;
        let safe = c.is_ascii_alphanumeric()
            || matches!(c, '-' | '.' | '_' | '~' | '!' | '$' | '&' | '\'' | '(' | ')' | '*' | '+' | ',' | ';' | '=' | ':' | '@');
        if safe {
            out.push(c);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}
