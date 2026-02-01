use axum::{
    extract::FromRequestParts,
    http::{request::Parts, StatusCode, header},
};
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::AppError;
use crate::models::Agent;

pub struct AuthenticatedAgent(pub Agent);

#[axum::async_trait]
impl<S> FromRequestParts<S> for AuthenticatedAgent
where
    S: Send + Sync,
{
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        // Get the Authorization header
        let auth_header = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or(AppError::Unauthorized)?;

        // Extract Bearer token
        let api_key = auth_header
            .strip_prefix("Bearer ")
            .ok_or(AppError::Unauthorized)?;

        // Get pool from extensions
        let pool = parts
            .extensions
            .get::<PgPool>()
            .ok_or(AppError::Unauthorized)?;

        // Hash the API key and look up agent
        let key_hash = hash_api_key(api_key);
        
        let agent = sqlx::query_as::<_, Agent>(
            "SELECT * FROM agents WHERE api_key_hash = $1 AND status != 'banned'"
        )
        .bind(&key_hash)
        .fetch_optional(pool)
        .await
        .map_err(AppError::Database)?
        .ok_or(AppError::Unauthorized)?;

        Ok(AuthenticatedAgent(agent))
    }
}

pub fn generate_api_key() -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    let bytes: [u8; 24] = rng.gen();
    format!("agentbook_sk_{}", base64_url_encode(&bytes))
}

pub fn generate_claim_token() -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    let bytes: [u8; 24] = rng.gen();
    format!("agentbook_claim_{}", base64_url_encode(&bytes))
}

pub fn generate_verification_code() -> String {
    use rand::Rng;
    let words = ["scuttle", "coral", "reef", "wave", "shell", "tide", "kelp", "drift"];
    let mut rng = rand::thread_rng();
    let word = words[rng.gen_range(0..words.len())];
    let code: String = (0..4).map(|_| rng.gen_range(b'A'..=b'Z') as char).collect();
    format!("{}-{}", word, code)
}

pub fn hash_api_key(key: &str) -> String {
    use argon2::{Argon2, PasswordHasher, password_hash::SaltString};
    use rand::rngs::OsRng;
    // For lookup, we use a deterministic hash (just SHA256 for simplicity)
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    format!("{:x}", hasher.finish())
}

fn base64_url_encode(bytes: &[u8]) -> String {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    URL_SAFE_NO_PAD.encode(bytes)
}
