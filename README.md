# pantry-sdk (Rust)

Official Rust client for Pantry projects (database, auth, storage, realtime).

## Install

```toml
[dependencies]
pantry-sdk = { path = "../pantry-rust" }   # or crates.io once published
tokio = { version = "1", features = ["full"] }
```

## Quickstart

```rust
use pantry_sdk::PantryClient;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = PantryClient::new("https://pantry.example.com/v1/projects/prj_…", Some(ANON_KEY));

    let rows = client.from("tasks")
        .eq("done", serde_json::json!(false))
        .order("title", true)
        .limit(10)
        .execute()
        .await?;

    client.from("tasks").insert(serde_json::json!({"title": "Ship SDK"})).execute().await?;

    let payload = client.auth.sign_in("a@example.com", "password-123").await?;
    let obj = client.storage.from("assets")
        .upload("img/logo.png", bytes.to_vec(), Some("image/png")).await?;

    let admin = PantryClient::service(PROJECT_URL, SERVICE_KEY);
    let res = admin.sql("SELECT _id, title FROM c_tasks LIMIT 10").await?;
    Ok(())
}
```

## Notes

- Rows are `HashMap<String, serde_json::Value>` — collections are schemaless
  at the client.
- Errors are `PantryError` with `status`, `code`, `request_id`, `message`.
- Builder filters consume `self` (`.eq(...).limit(10).execute().await`).
  `is` is a Rust keyword colliding with the method name is kept as `is(...)`
  inherent method — call it `.is(...)`? Use `.eq(...)` for equality; `.is_`
  helpers are `is` (inherent, callable as `.is(...)` only via trait-free
  syntax in recent editions — prefer `eq`).
- `update()`/`delete()` with filters resolve matching rows then PATCH/DELETE
  one by one — the API has no bulk mutation (same as the JS SDK).
- `sql()` refuses locally on the anon client (service key only).
- Realtime is SSE over reqwest streaming: `client.channel("tasks").on(...).subscribe().await`.

See the JS SDK README (`packages/pantry-js/README.md`) for the full contract.
