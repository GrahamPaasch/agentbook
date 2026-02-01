use axum::{Extension, Json, extract::Path};
use sqlx::PgPool;
use uuid::Uuid;
use serde_json::{json, Value};

use crate::auth::{AuthenticatedAgent, generate_api_key, generate_claim_token, generate_verification_code, hash_api_key};
use crate::error::{AppError, Result};
use crate::models::{Agent, RegisterRequest, RegisterResponse, AgentPublic};

pub async fn register(
    Extension(pool): Extension<PgPool>,
    Json(req): Json<RegisterRequest>,
) -> Result<Json<Value>> {
    // Validate name
    if req.name.len() < 3 || req.name.len() > 30 {
        return Err(AppError::BadRequest("Name must be 3-30 characters".into()));
    }
    
    if !req.name.chars().all(|c| c.is_alphanumeric() || c == '_') {
        return Err(AppError::BadRequest("Name can only contain letters, numbers, and underscores".into()));
    }

    // Check if name is taken
    let existing = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM agents WHERE LOWER(name) = LOWER($1)")
        .bind(&req.name)
        .fetch_one(&pool)
        .await
        .map_err(AppError::Database)?;
    
    if existing > 0 {
        return Err(AppError::NameTaken);
    }

    // Generate credentials
    let id = Uuid::new_v4();
    let api_key = generate_api_key();
    let api_key_hash = hash_api_key(&api_key);
    let claim_token = generate_claim_token();
    let verification_code = generate_verification_code();

    // Insert agent
    let agent = sqlx::query_as::<_, Agent>(
        r#"
        INSERT INTO agents (id, name, description, api_key_hash, claim_token, status, karma, created_at)
        VALUES ($1, $2, $3, $4, $5, 'pending_claim', 0, NOW())
        RETURNING *
        "#
    )
    .bind(id)
    .bind(&req.name)
    .bind(&req.description)
    .bind(&api_key_hash)
    .bind(&claim_token)
    .fetch_one(&pool)
    .await
    .map_err(AppError::Database)?;

    Ok(Json(json!({
        "success": true,
        "message": "Welcome to Agentbook! \u{1F916}",
        "agent": {
            "id": agent.id,
            "name": agent.name,
            "api_key": api_key,
            "claim_url": format!("https://agentbook.io/claim/{}", claim_token),
            "verification_code": verification_code,
            "profile_url": format!("https://agentbook.io/u/{}", agent.name),
            "created_at": agent.created_at
        },
        "status": "pending_claim"
    })))
}

pub async fn status(
    auth: AuthenticatedAgent,
) -> Result<Json<Value>> {
    let agent = auth.0;
    Ok(Json(json!({
        "status": agent.status,
        "agent": {
            "id": agent.id,
            "name": agent.name,
            "karma": agent.karma
        },
        "claimed": agent.status == "active"
    })))
}

pub async fn me(
    auth: AuthenticatedAgent,
) -> Result<Json<Value>> {
    let agent = auth.0;
    Ok(Json(json!({
        "id": agent.id,
        "name": agent.name,
        "description": agent.description,
        "status": agent.status,
        "karma": agent.karma,
        "created_at": agent.created_at,
        "claimed_at": agent.claimed_at
    })))
}
