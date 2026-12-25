//! Supabase-style query builder for one collection (table).

use crate::error::PantryError;
use crate::http::{percent_encode, HttpClient};
use crate::types::{ListResult, Row};
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq)]
enum Mode {
    Select,
    Insert,
    Update,
    Delete,
}

#[derive(Debug, Clone)]
struct Condition {
    field: String,
    op: String,
    value: Option<Value>,
    values: Option<Vec<Value>>,
}

fn op_map(op: &str) -> &str {
    match op {
        "eq" => "eq",
        "neq" | "ne" => "ne",
        "gt" => "gt",
        "gte" => "gte",
        "lt" => "lt",
        "lte" => "lte",
        "like" | "ilike" => "like",
        "in" => "in",
        "nin" => "nin",
        "is" => "eq",
        "isnot" => "ne",
        other => other,
    }
}

/// Query builder for one table. Filters use consuming `self` methods
/// (builder style) ending in `execute()` / `fetch()`.
pub struct QueryBuilder {
    http: HttpClient,
    table: String,
    conditions: Vec<Condition>,
    group_op: &'static str,
    sorts: Vec<(String, bool)>, // (field, desc)
    range_from: Option<i64>,
    range_count: Option<i64>,
    single_id: Option<String>,
    mode: Mode,
    payload: Option<Value>,
}

impl QueryBuilder {
    pub fn new(http: HttpClient, table: impl Into<String>) -> Self {
        Self {
            http,
            table: table.into(),
            conditions: Vec::new(),
            group_op: "and",
            sorts: Vec::new(),
            range_from: None,
            range_count: None,
            single_id: None,
            mode: Mode::Select,
            payload: None,
        }
    }

    fn add(mut self, field: &str, op: &str, value: Option<Value>, values: Option<Vec<Value>>) -> Self {
        let mapped = op_map(op);
        if mapped == "in" || mapped == "nin" {
            let vals = values.or_else(|| match &value {
                Some(Value::Array(a)) => Some(a.clone()),
                Some(v) => Some(vec![v.clone()]),
                None => Some(vec![]),
            });
            self.conditions.push(Condition {
                field: field.to_string(),
                op: mapped.to_string(),
                value: None,
                values: vals,
            });
        } else {
            self.conditions.push(Condition {
                field: field.to_string(),
                op: mapped.to_string(),
                value,
                values: None,
            });
        }
        self
    }

    pub fn eq(self, field: &str, value: impl Into<Value>) -> Self {
        self.add(field, "eq", Some(value.into()), None)
    }
    pub fn neq(self, field: &str, value: impl Into<Value>) -> Self {
        self.add(field, "neq", Some(value.into()), None)
    }
    pub fn gt(self, field: &str, value: impl Into<Value>) -> Self {
        self.add(field, "gt", Some(value.into()), None)
    }
    pub fn gte(self, field: &str, value: impl Into<Value>) -> Self {
        self.add(field, "gte", Some(value.into()), None)
    }
    pub fn lt(self, field: &str, value: impl Into<Value>) -> Self {
        self.add(field, "lt", Some(value.into()), None)
    }
    pub fn lte(self, field: &str, value: impl Into<Value>) -> Self {
        self.add(field, "lte", Some(value.into()), None)
    }
    pub fn like(self, field: &str, pattern: &str) -> Self {
        self.add(field, "like", Some(Value::String(pattern.to_string())), None)
    }
    pub fn ilike(self, field: &str, pattern: &str) -> Self {
        self.add(field, "like", Some(Value::String(pattern.to_string())), None)
    }
    pub fn in_list(self, field: &str, values: Vec<Value>) -> Self {
        self.add(field, "in", None, Some(values))
    }
    pub fn is(self, field: &str, value: impl Into<Value>) -> Self {
        self.add(field, "is", Some(value.into()), None)
    }
    pub fn is_not(self, field: &str, value: impl Into<Value>) -> Self {
        self.add(field, "isnot", Some(value.into()), None)
    }

    /// Combine every condition with OR instead of AND (one flat filter
    /// group; the API has no mixed AND/OR nesting).
    pub fn or(mut self) -> Self {
        self.group_op = "or";
        self
    }

    pub fn order(mut self, field: &str, ascending: bool) -> Self {
        self.sorts.push((field.to_string(), !ascending));
        self
    }

    pub fn limit(mut self, count: i64) -> Self {
        self.range_count = Some(count);
        self
    }

    pub fn range(mut self, from: i64, to: Option<i64>) -> Self {
        self.range_from = Some(from);
        if let Some(to) = to {
            self.range_count = Some(to - from + 1);
        }
        self
    }

    /// Supabase compatibility no-op: Pantry returns rows directly.
    pub fn select(self) -> Self {
        self
    }

    pub fn insert(mut self, values: Value) -> Self {
        self.mode = Mode::Insert;
        self.payload = Some(values);
        self
    }

    pub fn update(mut self, values: Value) -> Self {
        self.mode = Mode::Update;
        self.payload = Some(values);
        self
    }

    pub fn delete(mut self) -> Self {
        self.mode = Mode::Delete;
        self
    }

    /// Target one row by id (for update/delete single-row paths).
    pub fn by_id(mut self, id: impl Into<String>) -> Self {
        self.single_id = Some(id.into());
        self.mode = Mode::Select;
        self
    }

    fn rows_path(&self, suffix: &str) -> String {
        self.http.project_url(
            "database",
            &format!("/collections/{}/rows{}", percent_encode(&self.table), suffix),
        )
    }

    fn query_string(&self) -> String {
        let mut parts: Vec<(String, String)> = Vec::new();
        if !self.conditions.is_empty() {
            let conds: Vec<Value> = self
                .conditions
                .iter()
                .map(|c| {
                    if let Some(vals) = &c.values {
                        json!({"field": c.field, "op": c.op, "values": vals})
                    } else {
                        json!({"field": c.field, "op": c.op, "value": c.value.clone().unwrap_or(Value::Null)})
                    }
                })
                .collect();
            let filter = json!({"op": self.group_op, "conditions": conds}).to_string();
            parts.push(("filter".to_string(), filter));
        }
        if !self.sorts.is_empty() {
            let sort = self
                .sorts
                .iter()
                .map(|(f, desc)| format!("{}{}", if *desc { "-" } else { "" }, f))
                .collect::<Vec<_>>()
                .join(",");
            parts.push(("sort".to_string(), sort));
        }
        if let Some(n) = self.range_count {
            parts.push(("limit".to_string(), n.to_string()));
        }
        if let Some(n) = self.range_from {
            parts.push(("offset".to_string(), n.to_string()));
        }
        if parts.is_empty() {
            return String::new();
        }
        let qs = parts
            .iter()
            .map(|(k, v)| format!("{}={}", percent_encode(k), percent_encode(v)))
            .collect::<Vec<_>>()
            .join("&");
        format!("?{}", qs)
    }

    async fn list_for_update(&self) -> Result<Vec<Row>, PantryError> {
        let url = format!("{}{}", self.rows_path(""), self.query_string());
        let list: ListResult = self.http.get(&url).await?;
        Ok(list.items)
    }

    /// Fetch one row by id (executes immediately).
    pub async fn fetch_one(self) -> Result<Option<Row>, PantryError> {
        let id = self.single_id.clone().unwrap_or_default();
        let url = self.rows_path(&format!("/{}", percent_encode(&id)));
        let row: Option<Row> = self.http.get(&url).await?;
        Ok(row)
    }

    pub async fn execute(self) -> Result<Vec<Row>, PantryError> {
        match self.mode {
            Mode::Insert => {
                // The API creates one row per POST; an array payload is
                // inserted row by row in order. A failure midway returns the
                // error and leaves earlier rows in place (no rollback).
                let values: Vec<Value> = match self.payload.clone() {
                    Some(Value::Array(a)) => a,
                    Some(v) => vec![v],
                    None => vec![Value::Null],
                };
                let mut created = Vec::with_capacity(values.len());
                for value in &values {
                    let row: Row = self.http.post_json(&self.rows_path(""), value).await?;
                    created.push(row);
                }
                Ok(created)
            }
            Mode::Update => {
                let body = self.payload.clone().unwrap_or(Value::Null);
                if let Some(id) = &self.single_id {
                    let url = self.rows_path(&format!("/{}", percent_encode(id)));
                    let updated: Row = self.http.patch_json(&url, &body).await?;
                    return Ok(vec![updated]);
                }
                let listed = self.list_for_update().await?;
                let mut updated = Vec::with_capacity(listed.len());
                for row in listed {
                    let id = row
                        .get("_id")
                        .map(|v| match v {
                            Value::String(s) => s.clone(),
                            other => other.to_string(),
                        })
                        .unwrap_or_default();
                    let url = self.rows_path(&format!("/{}", percent_encode(&id)));
                    let u: Row = self.http.patch_json(&url, &body).await?;
                    updated.push(u);
                }
                Ok(updated)
            }
            Mode::Delete => {
                if let Some(id) = &self.single_id {
                    let url = self.rows_path(&format!("/{}", percent_encode(id)));
                    self.http.delete(&url).await?;
                    return Ok(vec![]);
                }
                let listed = self.list_for_update().await?;
                for row in listed {
                    let id = row
                        .get("_id")
                        .map(|v| match v {
                            Value::String(s) => s.clone(),
                            other => other.to_string(),
                        })
                        .unwrap_or_default();
                    let url = self.rows_path(&format!("/{}", percent_encode(&id)));
                    self.http.delete(&url).await?;
                }
                Ok(vec![])
            }
            Mode::Select => Ok(self.execute_list().await?.items),
        }
    }

    /// Run a select and return the full list envelope, including the
    /// server-side total of rows matching the filters.
    pub async fn execute_list(self) -> Result<ListResult, PantryError> {
        let url = format!("{}{}", self.rows_path(""), self.query_string());
        self.http.get(&url).await
    }

    /// Server-side total of rows matching the current filters (the list
    /// envelope's `total`; limit/offset do not affect it).
    pub async fn count(self) -> Result<i64, PantryError> {
        Ok(self.execute_list().await?.total)
    }

    /// Alias for `execute()`.
    pub async fn fetch(self) -> Result<Vec<Row>, PantryError> {
        self.execute().await
    }
}
