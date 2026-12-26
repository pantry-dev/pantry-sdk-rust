//! Realtime channel over SSE (mirrors the JS RealtimeChannel).

use crate::error::PantryError;
use crate::http::{percent_encode, HttpClient};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub type PostgresChangeEvent = String;

#[derive(Debug, Clone, Deserialize, Default)]
pub struct PostgresChange {
    #[serde(rename = "type", default)]
    pub event_type: String,
    #[serde(default)]
    pub module: Option<String>,
    #[serde(default)]
    pub table: String,
    #[serde(default)]
    pub record: Option<Value>,
    #[serde(default)]
    pub old_record: Option<Value>,
    #[serde(default)]
    pub path: Option<String>,
}

type Handler = Arc<dyn Fn(&PostgresChange) + Send + Sync>;

/// A realtime channel (Supabase-shaped), backed by SSE.
pub struct RealtimeChannel {
    http: HttpClient,
    name: String,
    pub client_id: Option<String>,
    handlers: Arc<Mutex<HashMap<String, Vec<Handler>>>>,
}

impl RealtimeChannel {
    pub fn new(http: HttpClient, name: impl Into<String>) -> Self {
        Self {
            http,
            name: name.into(),
            client_id: None,
            handlers: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn on<F>(self, _event_type: &str, table: Option<&str>, event: Option<&str>, cb: F) -> Self
    where
        F: Fn(&PostgresChange) + Send + Sync + 'static,
    {
        let key = format!(
            "{}|{}",
            table.unwrap_or(&self.name),
            event.unwrap_or("*")
        );
        {
            let mut map = self.handlers.lock().unwrap();
            map.entry(key).or_default().push(Arc::new(cb));
        }
        self
    }

    fn dispatch(&self, payload: &PostgresChange) {
        let map = self.handlers.lock().unwrap();
        for (key, cbs) in map.iter() {
            let mut parts = key.splitn(2, '|');
            let table = parts.next().unwrap_or("");
            let event = parts.next().unwrap_or("*");
            if !table.is_empty() && table != "*" && table != payload.table {
                continue;
            }
            if !event.is_empty() && event != "*" && event != payload.event_type {
                continue;
            }
            for cb in cbs {
                cb(payload);
            }
        }
    }

    /// Open the SSE stream and dispatch events until it closes.
    /// Blocks the current task; cancel by dropping the future.
    pub async fn subscribe(&self) -> Result<(), PantryError> {
        let first = self
            .handlers
            .lock()
            .unwrap()
            .keys()
            .next()
            .cloned()
            .unwrap_or_else(|| "*|*".to_string());
        let mut parts = first.splitn(2, '|');
        let table = parts.next().unwrap_or("");
        let event = parts.next().unwrap_or("*");
        let table = if table.is_empty() || table == "*" {
            self.name.as_str()
        } else {
            table
        };
        let mut params = vec![format!("table={}", percent_encode(table))];
        if !event.is_empty() && event != "*" {
            params.push(format!("event={}", percent_encode(event)));
        }
        if let Some(c) = &self.client_id {
            params.push(format!("client={}", percent_encode(c)));
        }
        // Headers (base_headers below) are the primary credential transport;
        // the query fallback keeps behaviour identical to the JS SDK. The
        // server only honours a client key from the query string.
        if let Some(k) = self.http.api_key_value() {
            params.push(format!("key={}", percent_encode(&k)));
        }
        if let Some(t) = self.http.access_token_value() {
            params.push(format!("access_token={}", percent_encode(&t)));
        }
        let url = format!(
            "{}?{}",
            self.http.project_url("realtime", "/subscribe"),
            params.join("&")
        );

        let client = reqwest::Client::new();
        let mut headers = self.http.base_headers();
        headers.insert(
            reqwest::header::ACCEPT,
            reqwest::header::HeaderValue::from_static("text/event-stream"),
        );
        let resp = client
            .get(&url)
            .headers(headers)
            .send()
            .await
            .map_err(|e| PantryError::new(e.to_string(), 0))?;
        if !resp.status().is_success() {
            return Err(PantryError::new(
                format!("request failed ({})", resp.status().as_u16()),
                resp.status().as_u16(),
            ));
        }
        let mut stream = resp.bytes_stream();
        let mut buffer = String::new();
        while let Some(item) = futures_util::StreamExt::next(&mut stream).await {
            let chunk = item.map_err(|e| PantryError::new(e.to_string(), 0))?;
            buffer.push_str(&String::from_utf8_lossy(&chunk));
            while let Some(idx) = buffer.find("\n\n") {
                let block = buffer[..idx].to_string();
                buffer = buffer[idx + 2..].to_string();
                for line in block.lines() {
                    if let Some(data) = line.strip_prefix("data:") {
                        let data = data.trim();
                        if let Ok(payload) = serde_json::from_str::<PostgresChange>(data) {
                            self.dispatch(&payload);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    pub async fn send(&self, event: &str, payload: &Value) -> Result<(), PantryError> {
        let _: Value = self
            .http
            .post_json(
                &self.http.project_url("realtime", "/broadcast"),
                &json!({"channel": self.name, "event": event, "payload": payload}),
            )
            .await?;
        Ok(())
    }

    pub async fn presence(&self) -> Result<Value, PantryError> {
        #[derive(Deserialize)]
        struct Resp {
            #[serde(default)]
            presence: Option<Value>,
        }
        let resp: Resp = self
            .http
            .get(&self.http.project_url(
                "realtime",
                &format!("/presence?channel={}", percent_encode(&self.name)),
            ))
            .await?;
        Ok(resp.presence.unwrap_or(Value::Object(Default::default())))
    }

    pub fn unsubscribe(&self) {
        self.handlers.lock().unwrap().clear();
    }
}
