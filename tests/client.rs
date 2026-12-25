use pantry_sdk::{PantryClient, PantryError};
use serde_json::json;
use std::sync::{Arc, Mutex};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn envelope(data: serde_json::Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({
        "request_id": "r1",
        "status": "success",
        "data": data,
    }))
}

#[tokio::test]
async fn select_sends_key_and_filters() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/projects/prj_1/database/collections/tasks/rows"))
        .respond_with(envelope(json!({
            "items": [{"_id": "rec_1", "title": "hi"}],
            "total": 1, "limit": 5, "offset": 0
        })))
        .expect(1)
        .mount(&server)
        .await;

    let url = format!("{}/v1/projects/prj_1", server.uri());
    let client = PantryClient::new(&url, Some("key_anon"));
    let rows = client
        .from("tasks")
        .eq("done", json!(false))
        .gte("priority", json!(1))
        .order("title", false)
        .limit(5)
        .execute()
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].get("_id"), Some(&json!("rec_1")));
}

#[tokio::test]
async fn insert_uses_post_with_service_key() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/projects/prj_1/database/collections/tasks/rows"))
        .respond_with(
            ResponseTemplate::new(201).set_body_json(json!({
                "request_id": "r4",
                "status": "success",
                "data": {"_id": "rec_9", "title": "x"}
            })),
        )
        .expect(1)
        .mount(&server)
        .await;

    let url = format!("{}/v1/projects/prj_1", server.uri());
    let client = PantryClient::service(&url, "key_service");
    let rows = client
        .from("tasks")
        .insert(json!({"title": "x"}))
        .execute()
        .await
        .unwrap();
    assert_eq!(rows[0].get("_id"), Some(&json!("rec_9")));
}

#[tokio::test]
async fn insert_array_posts_each_row() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/projects/prj_1/database/collections/tasks/rows"))
        .respond_with(
            ResponseTemplate::new(201).set_body_json(json!({
                "request_id": "r4",
                "status": "success",
                "data": {"_id": "rec_new", "title": "x"}
            })),
        )
        .expect(2)
        .mount(&server)
        .await;

    let url = format!("{}/v1/projects/prj_1", server.uri());
    let client = PantryClient::service(&url, "key_service");
    let rows = client
        .from("tasks")
        .insert(json!([{"title": "a"}, {"title": "b"}]))
        .execute()
        .await
        .unwrap();
    assert_eq!(rows.len(), 2);
}

#[tokio::test]
async fn count_returns_envelope_total() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/projects/prj_1/database/collections/tasks/rows"))
        .respond_with(envelope(json!({
            "items": [{"_id": "rec_1"}, {"_id": "rec_2"}],
            "total": 42, "limit": 2, "offset": 0
        })))
        .mount(&server)
        .await;

    let url = format!("{}/v1/projects/prj_1", server.uri());
    let client = PantryClient::new(&url, Some("key_anon"));
    let n = client.from("tasks").limit(2).count().await.unwrap();
    assert_eq!(n, 42);
    let list = client.from("tasks").limit(2).execute_list().await.unwrap();
    assert_eq!(list.total, 42);
    assert_eq!(list.items.len(), 2);
}

#[tokio::test]
async fn or_flips_filter_group() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/projects/prj_1/database/collections/tasks/rows"))
        .respond_with(envelope(json!({
            "items": [], "total": 0, "limit": 25, "offset": 0
        })))
        .mount(&server)
        .await;

    let url = format!("{}/v1/projects/prj_1", server.uri());
    let client = PantryClient::new(&url, Some("key_anon"));
    client
        .from("tasks")
        .eq("done", json!(false))
        .eq("title", json!("x"))
        .or()
        .execute()
        .await
        .unwrap();

    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    let query = requests[0].url.query().unwrap_or_default();
    let decoded = urlencoding_decode(query);
    assert!(decoded.contains("\"op\":\"or\""), "filter was: {decoded}");
}

fn urlencoding_decode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v as char);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

#[tokio::test]
async fn collection_and_permission_methods() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/projects/prj_1/database/collections"))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({
            "request_id": "r1", "status": "success",
            "data": {"id": "col_1", "name": "tasks", "fields": [{"name": "title", "type": "string", "required": true}]}
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("PUT"))
        .and(path("/v1/projects/prj_1/database/collections/tasks/permissions"))
        .respond_with(envelope(json!({
            "collection": "tasks", "subject_type": "anon", "subject_id": "*", "actions": ["read"]
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/v1/projects/prj_1/database/collections/tasks/permissions"))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;

    let url = format!("{}/v1/projects/prj_1", server.uri());
    let client = PantryClient::service(&url, "key_service");

    let created = client
        .create_collection(
            "tasks",
            &[pantry_sdk::Field {
                name: "title".to_string(),
                r#type: "string".to_string(),
                required: true,
                ..Default::default()
            }],
        )
        .await
        .unwrap();
    assert_eq!(created.name, "tasks");
    assert_eq!(created.fields.len(), 1);

    let perm = client
        .set_permissions(
            "tasks",
            &pantry_sdk::PermissionInput {
                subject_type: "anon".to_string(),
                subject_id: String::new(),
                actions: vec!["read".to_string()],
                using: None,
                check: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(perm.subject_id, "*");

    client.delete_permissions("tasks", "anon", "").await.unwrap();
}

#[tokio::test]
async fn error_envelope_maps_to_pantry_error() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(
            ResponseTemplate::new(403).set_body_json(json!({
                "request_id": "r5",
                "status": "error",
                "error": {"code": "forbidden", "message": "no permission"}
            })),
        )
        .mount(&server)
        .await;

    let url = format!("{}/v1/projects/prj_1", server.uri());
    let client = PantryClient::new(&url, Some("key_anon"));
    let err = client.from("tasks").select().execute().await.unwrap_err();
    assert_eq!(err.status, 403);
    assert_eq!(err.code.as_deref(), Some("forbidden"));
}

#[tokio::test]
async fn sign_in_emits_on_token() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/projects/prj_1/auth/login"))
        .respond_with(envelope(json!({
            "user": {"id": "eu_1"},
            "access_token": "tok",
            "refresh_token": "ref"
        })))
        .mount(&server)
        .await;

    let captured: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let cap = captured.clone();
    let on_token: pantry_sdk::http::OnToken = Arc::new(move |access, _refresh, _user| {
        *cap.lock().unwrap() = access;
    });

    let url = format!("{}/v1/projects/prj_1", server.uri());
    let client = PantryClient::with_options(
        &url,
        Some("key_anon"),
        None,
        None,
        None,
        Some(on_token),
        false,
    );
    let payload = client
        .auth
        .sign_in("a@example.com", "password-123")
        .await
        .unwrap();
    assert_eq!(payload.access_token.as_deref(), Some("tok"));
    assert_eq!(captured.lock().unwrap().as_deref(), Some("tok"));
}

#[tokio::test]
async fn sql_service_only() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/projects/prj_1/database/sql/query"))
        .respond_with(envelope(json!({
            "columns": ["_id", "title"],
            "rows": [{"_id": "rec_1", "title": "hi"}],
            "total": 1
        })))
        .mount(&server)
        .await;

    let url = format!("{}/v1/projects/prj_1", server.uri());
    let svc = PantryClient::service(&url, "key_service");
    let res = svc.sql("SELECT _id, title FROM c_tasks LIMIT 10").await.unwrap();
    assert_eq!(res.columns, vec!["title", "_id"].into_iter().rev().collect::<Vec<_>>());
    assert_eq!(res.rows.len(), 1);

    let anon = PantryClient::new(&url, Some("key_anon"));
    let err: PantryError = anon.sql("SELECT 1 AS ok").await.unwrap_err();
    assert!(err.message.contains("service (server) key"));
}

#[tokio::test]
async fn storage_upload_hits_object_path() {
    let server = MockServer::start().await;
    Mock::given(method("PUT"))
        .and(path("/v1/projects/prj_1/storage/buckets/assets/objects/img/logo.png"))
        .respond_with(
            ResponseTemplate::new(201).set_body_json(json!({
                "request_id": "r6",
                "status": "success",
                "data": {"bucket": "assets", "path": "img/logo.png"}
            })),
        )
        .expect(1)
        .mount(&server)
        .await;

    let url = format!("{}/v1/projects/prj_1", server.uri());
    let client = PantryClient::new(&url, Some("key_anon"));
    let obj = client
        .storage
        .from("assets")
        .upload("img/logo.png", b"bytes".to_vec(), Some("image/png"))
        .await
        .unwrap();
    assert_eq!(obj.path, "img/logo.png");
}
