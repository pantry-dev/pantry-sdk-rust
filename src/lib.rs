//! Pantry Rust SDK — database, auth, storage, realtime.
//!
//! ```no_run
//! use pantry_sdk::PantryClient;
//!
//! #[tokio::main]
//! async fn main() -> Result<(), Box<dyn std::error::Error>> {
//!     let client = PantryClient::new("https://host/v1/projects/prj_1", Some("key_anon"));
//!     let rows = client.from("tasks").eq("done", serde_json::json!(false)).limit(10).execute().await?;
//!     println!("{:?}", rows);
//!     Ok(())
//! }
//! ```

pub mod auth;
pub mod client;
pub mod error;
pub mod http;
pub mod query;
pub mod realtime;
pub mod storage;
pub mod types;

pub use auth::{AuthClient, SignUpInput};
pub use client::{PantryClient, SqlResult};
pub use error::PantryError;
pub use http::HttpClient;
pub use query::QueryBuilder;
pub use realtime::{PostgresChange, RealtimeChannel};
pub use storage::{BucketClient, CreateBucketOpts, StorageClient, UpdateBucketOpts};
pub use types::{
    Bucket, BucketView, Collection, Field, ListResult, PantrySession, PantryUser, Permission,
    PermissionInput, Row, SignedUrlResult, StorageObject, TokenPayload,
};
