# pantry-sdk (Rust)

Official Rust client for Pantry projects (database, auth, storage, realtime).

## Project URL

URL project berbentuk:

```text
https://pantry.example.com/v1/projects/<projectID>
```

Bisa juga origin telanjang dengan `PantryClient::with_options(url, Some(key), Some("prj_…"), ...)`.

## Dua jenis client

- `PantryClient::new(url, Some(anon_key))` untuk aplikasi publik. Anon key
  boleh terekspos; policy server tetap menentukan akses.
- `PantryClient::service(url, service_key)` hanya untuk server tepercaya.
  Service key melewati policy dan membuka `sql()`.
  Jangan pernah dikirim ke browser/mobile publik/repo.

Token end-user: kirim via `PantryClient::with_options(..., Some(access_token), ...)`
atau panggil `auth.refresh(&refresh_token)`. Callback `OnToken` dipanggil
setelah sign-in/sign-up/refresh dengan `(access_token, refresh_token, user)`.

## Install

```toml
[dependencies]
pantry-sdk = { path = "../pantry-rust" }   # atau crates.io setelah dipublikasikan
serde_json = "1"
tokio = { version = "1", features = ["full"] }
```

## Quickstart

```rust
use pantry_sdk::PantryClient;
use serde_json::json;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = PantryClient::new("https://pantry.example.com/v1/projects/prj_…", Some(ANON_KEY));

    // Database
    let rows = client.from("tasks")
        .eq("done", json!(false))
        .order("title", true)
        .limit(10)
        .execute()
        .await?;
    client.from("tasks").insert(json!({"title": "Ship SDK", "done": false})).execute().await?;
    client.from("tasks").update(json!({"done": true})).eq("title", json!("Ship SDK")).execute().await?;

    // Auth
    let payload = client.auth.sign_in("a@example.com", "password-123").await?;

    // Storage
    let obj = client.storage.from("assets")
        .upload("img/logo.png", bytes.to_vec(), Some("image/png")).await?;
    let data = client.storage.from("assets").download("img/logo.png").await?;

    // Service client + SQL
    let admin = PantryClient::service(PROJECT_URL, SERVICE_KEY);
    let res = admin.sql("SELECT _id, title FROM c_tasks LIMIT 10").await?;
    Ok(())
}
```

## Database

`client.from("tasks")` membuat query builder. Filter memakai builder style
yang mengonsumsi `self` dan diakhiri `.execute().await` / `.fetch().await`.

```rust
// Baca
client.from("tasks").eq("status", json!("active")).limit(25).execute().await?;
client.from("tasks").order("title", false).execute().await?;
// satu row berdasarkan id:
client.from("tasks").by_id("rec_…").fetch_one().await?;

// Tulis
client.from("tasks").insert(json!({"title": "Baru"})).execute().await?;
client.from("tasks").update(json!({"done": true})).eq("title", json!("Baru")).execute().await?;
client.from("tasks").delete().eq("done", json!(true)).execute().await?;
```

Filter: `eq`, `neq`, `gt`, `gte`, `lt`, `lte`, `like`, `ilike`, `in_list`,
`is`, `is_not`. Pengurutan: `order(field, ascending)`.

Batasan:

- Nama collection/field harus ada di schema Pantry; field tak dikenal → 422.
- `_id`, `_created_at`, `_updated_at` read-only.
- `update`/`delete` ber-filter mengambil row yang cocok lalu PATCH/DELETE satu
  per satu — API tidak punya bulk mutation.
- Rows adalah `pantry_sdk::Row` = `HashMap<String, serde_json::Value>`.
- `insert` dengan array membuat satu row per POST, berurutan; kegagalan di
  tengah mengembalikan error dan row sebelumnya tetap tersimpan.
- `count()` terminal mengembalikan total server (`total` envelope) untuk
  filter saat ini; `execute_list()` mengembalikan envelope penuh.
- Tidak ada `upsert`: API tidak menyediakan endpoint upsert.

Policy server tetap berlaku: tanpa grant tetap 401/403, row filter di server.

## Schema & permissions (service client)

Method bertipe untuk schema dan grant collection (server menolak anon key):

```rust
service.create_collection("notes", &[Field {
    name: "body".into(), r#type: "string".into(), required: true, ..Default::default()
}]).await?;
service.add_field("notes", &Field { name: "pinned".into(), r#type: "boolean".into(), ..Default::default() }).await?;
let collections = service.list_collections().await?;
service.set_permissions("notes", &PermissionInput {
    subject_type: "anon".into(), actions: vec!["read".into()], ..Default::default()
}).await?; // using/check opsional
service.delete_permissions("notes", "anon", "").await?; // subject_id tersimpan "*"
service.delete_collection("notes").await?;
```

Filter builder menggabungkan semua kondisi dengan AND, atau OR setelah
`.or()`. API hanya punya satu grup datar (tanpa AND/OR campuran).

## SQL read-only untuk service client

```rust
let admin = PantryClient::service(PROJECT_URL, SERVICE_KEY);
let res = admin.sql("SELECT _id, title FROM c_tasks LIMIT 10").await?;
// res.columns, res.rows, res.total
```

- Hanya satu `SELECT` / `WITH ... SELECT`, read-only.
- Client anon menolak `sql()` secara lokal (tanpa round trip).

## Auth

```rust
use pantry_sdk::SignUpInput;

let payload = client.auth.sign_up(SignUpInput {
    email: "a@example.com".into(),
    password: "password-123".into(),
    name: Some("A".into()),
    metadata: Some(json!({"plan": "free"})),
}).await?;
let payload = client.auth.sign_in("a@example.com", "password-123").await?;
let user = client.auth.get_user().await?;
client.auth.sign_out().await?;
let payload = client.auth.refresh(&refresh_token).await?;
client.auth.request_password_reset("a@example.com").await?;
client.auth.reset_password(&token, "new-password").await?;
client.auth.change_password("old-password", "new-password").await?;
let user = client.auth.verify_email(&token).await?;
client.auth.resend_verification("a@example.com").await?;
client.auth.request_magic_link("a@example.com").await?;
let payload = client.auth.magic_link(&token).await?;
let providers = client.auth.providers().await?;
let start_url = client.auth.oauth_start_url("github"); // redirect browser ke sini
```

## Storage

```rust
let bucket = client.storage.from("assets");
let view = bucket.list("images/", Some(50), Some(0)).await?;
let obj = bucket.upload("images/2026/logo.png", bytes.to_vec(), Some("image/png")).await?;
let bytes = bucket.download("images/2026/logo.png").await?;
bucket.remove("images/2026/logo.png").await?;
let obj = bucket.move_object("images/a.png", "images/b.png").await?;
let signed = bucket.signed_url("images/2026/logo.png", 3600).await?;

let buckets = client.storage.list_buckets().await?;
let created = client.storage.create_bucket("assets", pantry_sdk::CreateBucketOpts {
    max_file_mb: Some(10), public: Some(false), allowed_mimes: None,
}).await?;
```

- Upload adalah file mentah ke path object, bukan JSON.
- Bucket `public` mengizinkan read publik; write/delete tetap butuh grant.
- `signed_url` mengembalikan `SignedUrlResult { signed_url, path, expires_at }`.
- `move` dipanggil `move_object` karena `move` adalah keyword Rust.

## Realtime

```rust
let ch = client.channel("tasks-live");
ch.on("postgres_changes", Some("tasks"), Some("INSERT"), |payload| {
    println!("{:?}", payload.record);
});
ch.subscribe().await?; // blocking; batalkan dengan drop/cancel future

ch.send("ping", &json!({"ok": true})).await?;
let presence = ch.presence().await?;
```

Realtime berbasis SSE (feature `stream` reqwest), process-local, tanpa replay
setelah reconnect. Ambil ulang data via query bila koneksi putus.

## Errors

Semua kegagalan mengembalikan `Result<_, PantryError>` dengan field `status`,
`code`, `request_id`, `message`:

- `401` credential kurang; `403` policy/IP/scope menolak;
- `404` tidak ditemukan/sengaja disembunyikan; `409` konflik unik/nama;
- `422` body/query tidak valid; `429` rate limit.

## API notes

- `HttpClient` menerima `Transport` plugin (`http::Transport`) untuk test/mock
  tanpa network; default-nya `ReqwestTransport`.
- `sql()` hanya ada untuk service client.
- Jangan pakai service client di kode yang dikirim ke pengguna.

## Troubleshooting singkat

- **`sql() requires a service (server) key`** — Anda memakai anon client;
  gunakan `PantryClient::service` di server.
- **401 setelah login di tempat lain** — token tidak diteruskan/kedaluwarsa;
  kirim `access_token` atau `refresh_token` yang masih valid.
- **403 pada collection yang terlihat di dashboard** — dashboard memakai sesi
  owner via console bridge; aplikasi memakai anon/user credential dan policy.
  Atur grant untuk subjek yang benar.
- **Signed URL langsung 404/403** — buat URL baru, cek path dan expiry.

Kontrak perilaku lengkap ada di `packages/pantry-js/README.md`.
