# Changelog

All notable changes to the Pantry Rust SDK (`pantry-sdk`) are documented
here. Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and the project aims to follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Fixed

- `insert` with a JSON array now POSTs every element in order. Previously
  only the first element was sent and the rest were silently dropped. A
  failure midway returns the error and leaves earlier rows in place (the
  API has no transaction); an empty array sends no request.

### Added

- `count()` is now a terminal async call returning the server-side
  filtered total (the list envelope's `total`), and `execute_list()`
  returns the full `ListResult` envelope.
- Typed database schema & permissions on the client: `list_collections`,
  `get_collection`, `create_collection`, `delete_collection`, `add_field`,
  `list_permissions`, `set_permissions`, `delete_permissions` (service
  key required by the API), plus `put_json`/`delete_json` HTTP helpers.
- Query builder `or()`: combines the flat filter group with OR instead
  of AND.

### Removed

- `upsert()` — the API has no upsert endpoint; it previously aliased
  `insert()`.
- `count()` as a chainable no-op builder step (replaced by the terminal
  `count()` above).

## [0.1.1] - 2026-12-25

### Added

- `PantryClient::new` / `PantryClient::service`: project URL parsing (full
  project URL or bare origin + project id), automatic `X-Pantry-Key`
  header, end-user bearer token plumbing (`access_token` / `on_token`),
  and `{request_id,status,data|error}` envelope unwrapping into
  `PantryError` with `status`, `code`, and `request_id`.
- Database query builder (`client.from(table)`): `select`, filters
  (`eq`, `neq`, `gt`, `gte`, `lt`, `lte`, `like`, `ilike`, `in_list`,
  `is`, `is_not`), `order`, `limit`, `range`, `by_id`, `insert`,
  `update`, `delete`. Filtered update/delete resolve matching rows and
  PATCH/DELETE per row (the API has no bulk mutation).
- Read-only `sql()` on the service client (refused locally on anon clients).
- Auth end-user client: `sign_up`, `sign_in`, `sign_out`, `get_user`,
  `refresh`, password reset request/reset, change password, email
  verification request/resend, magic link request/consume, OAuth
  providers list and start URL.
- Storage client: bucket list/create/update, object list/upload/download/
  remove/move (rename), and signed URLs.
- Realtime channel over SSE: `on`, `subscribe`, `send` (broadcast),
  `presence`, `unsubscribe`.
- Raw `http_client` escape hatch for service-side administration routes
  the typed surface does not cover (schema, permissions, auth admin).
