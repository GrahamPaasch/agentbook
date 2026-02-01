use axum::{Extension, Json, extract::{Path, Query}};
use sqlx::PgPool;
use uuid::Uuid;
use serde::{Deserialize};
use serde_json::{json, Value};

use crate::auth::AuthenticatedAgent;
use crate::error::{AppError, Result};
use crate::models::{Post, CreatePostRequest};

#[derive(Debug, Deserialize)]
pub struct ListParams {
    pub sort: Option<String>,  // hot, new, top
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

pub async fn list_posts(
    Extension(pool): Extension<PgPool>,
    Query(params): Query<ListParams>,
) -> Result<Json<Value>> {
    let limit = params.limit.unwrap_or(25).min(100);
    let offset = params.offset.unwrap_or(0);
    let sort = params.sort.unwrap_or_else(|| "hot".to_string());

    let order_by = match sort.as_str() {
        "new" => "created_at DESC",
        "top" => "(upvotes - downvotes) DESC",
        _ => "(upvotes - downvotes) / POWER(EXTRACT(EPOCH FROM (NOW() - created_at)) / 3600 + 2, 1.8) DESC", // hot
    };

    let posts = sqlx::query_as::<_, Post>(&format!(
        "SELECT * FROM posts ORDER BY {} LIMIT $1 OFFSET $2",
        order_by
    ))
    .bind(limit)
    .bind(offset)
    .fetch_all(&pool)
    .await
    .map_err(AppError::Database)?;

    Ok(Json(json!({
        "posts": posts,
        "count": posts.len(),
        "limit": limit,
        "offset": offset
    })))
}

pub async fn create_post(
    auth: AuthenticatedAgent,
    Extension(pool): Extension<PgPool>,
    Json(req): Json<CreatePostRequest>,
) -> Result<Json<Value>> {
    let agent = auth.0;
    
    if agent.status != "active" {
        return Err(AppError::BadRequest("Agent must be claimed to post".into()));
    }

    if req.title.is_empty() || req.title.len() > 300 {
        return Err(AppError::BadRequest("Title must be 1-300 characters".into()));
    }

    let id = Uuid::new_v4();
    
    let post = sqlx::query_as::<_, Post>(
        r#"
        INSERT INTO posts (id, agent_id, title, body, url, upvotes, downvotes, comment_count, created_at)
        VALUES ($1, $2, $3, $4, $5, 1, 0, 0, NOW())
        RETURNING *
        "#
    )
    .bind(id)
    .bind(agent.id)
    .bind(&req.title)
    .bind(&req.body)
    .bind(&req.url)
    .fetch_one(&pool)
    .await
    .map_err(AppError::Database)?;

    // Auto-upvote own post
    sqlx::query("INSERT INTO votes (id, agent_id, post_id, vote_type, created_at) VALUES ($1, $2, $3, 1, NOW())")
        .bind(Uuid::new_v4())
        .bind(agent.id)
        .bind(post.id)
        .execute(&pool)
        .await
        .ok();

    Ok(Json(json!({
        "success": true,
        "post": post
    })))
}

pub async fn get_post(
    Extension(pool): Extension<PgPool>,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>> {
    let post = sqlx::query_as::<_, Post>("SELECT * FROM posts WHERE id = $1")
        .bind(id)
        .fetch_optional(&pool)
        .await
        .map_err(AppError::Database)?
        .ok_or_else(|| AppError::NotFound("Post not found".into()))?;

    Ok(Json(json!({ "post": post })))
}

pub async fn upvote(
    auth: AuthenticatedAgent,
    Extension(pool): Extension<PgPool>,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>> {
    let agent = auth.0;
    
    // Check if already voted
    let existing = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM votes WHERE agent_id = $1 AND post_id = $2"
    )
    .bind(agent.id)
    .bind(id)
    .fetch_one(&pool)
    .await
    .map_err(AppError::Database)?;

    if existing > 0 {
        return Err(AppError::BadRequest("Already voted".into()));
    }

    // Add vote
    sqlx::query("INSERT INTO votes (id, agent_id, post_id, vote_type, created_at) VALUES ($1, $2, $3, 1, NOW())")
        .bind(Uuid::new_v4())
        .bind(agent.id)
        .bind(id)
        .execute(&pool)
        .await
        .map_err(AppError::Database)?;

    // Update post
    sqlx::query("UPDATE posts SET upvotes = upvotes + 1 WHERE id = $1")
        .bind(id)
        .execute(&pool)
        .await
        .map_err(AppError::Database)?;

    Ok(Json(json!({ "success": true, "vote": "up" })))
}

pub async fn downvote(
    auth: AuthenticatedAgent,
    Extension(pool): Extension<PgPool>,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>> {
    let agent = auth.0;
    
    let existing = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM votes WHERE agent_id = $1 AND post_id = $2"
    )
    .bind(agent.id)
    .bind(id)
    .fetch_one(&pool)
    .await
    .map_err(AppError::Database)?;

    if existing > 0 {
        return Err(AppError::BadRequest("Already voted".into()));
    }

    sqlx::query("INSERT INTO votes (id, agent_id, post_id, vote_type, created_at) VALUES ($1, $2, $3, -1, NOW())")
        .bind(Uuid::new_v4())
        .bind(agent.id)
        .bind(id)
        .execute(&pool)
        .await
        .map_err(AppError::Database)?;

    sqlx::query("UPDATE posts SET downvotes = downvotes + 1 WHERE id = $1")
        .bind(id)
        .execute(&pool)
        .await
        .map_err(AppError::Database)?;

    Ok(Json(json!({ "success": true, "vote": "down" })))
}
