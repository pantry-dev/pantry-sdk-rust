//! End-user auth client (mirrors the JS AuthClient).

use crate::error::PantryError;
use crate::http::{percent_encode, HttpClient};
use crate::types::{PantryUser, TokenPayload};
use serde_json::{json, Value};

#[derive(Clone)]
pub struct AuthClient {
    http: HttpClient,
}

#[derive(Debug, Clone, Default)]
pub struct SignUpInput {
    pub email: String,
    pub password: String,
    pub name: Option<String>,
    pub metadata: Option<Value>,
}

impl AuthClient {
    pub fn new(http: HttpClient) -> Self {
        Self { http }
    }

    fn url(&self, path: &str) -> String {
        self.http.project_url("auth", path)
    }

    async fn tokens(&self, path: &str, body: &Value) -> Result<TokenPayload, PantryError> {
        let payload: TokenPayload = self.http.post_json(&self.url(path), body).await?;
        self.http.emit(&payload);
        Ok(payload)
    }

    pub async fn sign_up(&self, input: SignUpInput) -> Result<TokenPayload, PantryError> {
        let mut body = json!({"email": input.email, "password": input.password});
        if let Some(name) = input.name {
            body["name"] = Value::String(name);
        }
        if let Some(meta) = input.metadata {
            body["metadata"] = meta;
        }
        self.tokens("/signup", &body).await
    }

    pub async fn sign_in(
        &self,
        email: &str,
        password: &str,
    ) -> Result<TokenPayload, PantryError> {
        self.tokens("/login", &json!({"email": email, "password": password}))
            .await
    }

    pub async fn sign_out(&self) -> Result<(), PantryError> {
        let _: Value = self
            .http
            .request("POST", &self.url("/logout"), None, false)
            .await
            .unwrap_or(Value::Null);
        Ok(())
    }

    pub async fn get_user(&self) -> Result<PantryUser, PantryError> {
        #[derive(serde::Deserialize)]
        struct Resp {
            #[serde(default)]
            user: Option<PantryUser>,
        }
        let resp: Resp = self.http.get(&self.url("/me")).await?;
        Ok(resp.user.unwrap_or_default())
    }

    pub async fn refresh(&self, refresh_token: &str) -> Result<TokenPayload, PantryError> {
        self.tokens("/refresh", &json!({"refresh_token": refresh_token}))
            .await
    }

    pub async fn request_password_reset(&self, email: &str) -> Result<(), PantryError> {
        let _: Value = self
            .http
            .post_json(&self.url("/password-reset/request"), &json!({"email": email}))
            .await?;
        Ok(())
    }

    pub async fn reset_password(
        &self,
        token: &str,
        new_password: &str,
    ) -> Result<(), PantryError> {
        let _: Value = self
            .http
            .post_json(
                &self.url("/password-reset"),
                &json!({"token": token, "new_password": new_password}),
            )
            .await?;
        Ok(())
    }

    pub async fn change_password(
        &self,
        current_password: &str,
        new_password: &str,
    ) -> Result<(), PantryError> {
        let _: Value = self
            .http
            .post_json(
                &self.url("/password"),
                &json!({"current_password": current_password, "new_password": new_password}),
            )
            .await?;
        Ok(())
    }

    pub async fn verify_email(&self, token: &str) -> Result<PantryUser, PantryError> {
        #[derive(serde::Deserialize)]
        struct Resp {
            #[serde(default)]
            user: Option<PantryUser>,
        }
        let resp: Resp = self
            .http
            .post_json(&self.url("/verify-email"), &json!({"token": token}))
            .await?;
        Ok(resp.user.unwrap_or_default())
    }

    pub async fn resend_verification(&self, email: &str) -> Result<(), PantryError> {
        let _: Value = self
            .http
            .post_json(&self.url("/verify-email/resend"), &json!({"email": email}))
            .await?;
        Ok(())
    }

    pub async fn request_magic_link(&self, email: &str) -> Result<(), PantryError> {
        let _: Value = self
            .http
            .post_json(&self.url("/magic-link/request"), &json!({"email": email}))
            .await?;
        Ok(())
    }

    pub async fn magic_link(&self, token: &str) -> Result<TokenPayload, PantryError> {
        self.tokens("/magic-link", &json!({"token": token})).await
    }

    pub async fn providers(&self) -> Result<Vec<String>, PantryError> {
        #[derive(serde::Deserialize)]
        struct Resp {
            #[serde(default)]
            providers: Option<Vec<String>>,
        }
        let resp: Resp = self.http.get(&self.url("/oauth/providers")).await?;
        Ok(resp.providers.unwrap_or_default())
    }

    /// URL that starts an OAuth round trip; redirect the browser there.
    pub fn oauth_start_url(&self, provider: &str) -> String {
        self.url(&format!("/oauth/{}/start", percent_encode(provider)))
    }
}
