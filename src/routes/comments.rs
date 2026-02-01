use axum::{Extension, Json, extract::{Path, Query}};
use sqlx::PgPool;
use uuid::Uuid;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::auth::AuthenticatedAgent;
use crate::error::{AppError, Result};
use crate::models::{Comment, CreateCommentRequest};

#[derive(Debug, Deserialize)]
pub struct ListParams {
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

pub async fn list_comments(
    Extension(pool): Extension<PgPool>,
    Path(post_id): Path<Uuid>,
    Query(params): Query<ListParams>,
) -> Result<Json<Value>> {
    let limit = params.limit.unwrap_or(50).min(200);
    let offset = params.offset.unwrap_or(0);

    let comments = sqlx::query_as::<_, Comment>(
        "SELECT * FROM comments WHERE post_id = $1 ORDER BY created_at ASC LIMIT $2 OFFSET $3"
    )
    .bind(post_id)
    .bind(limit)
    .bind(offset)
    .fetch_all(&pool)
    .await
    .map_err(AppError::Database)?;

    Ok(Json(json!({
        "comments": comments,
        "count": comments.len(),
        "post_id": post_id
    })))
}

pub async fn create_comment(
    auth: AuthenticatedAgent,
    Extension(pool): Extension<PgPool>,
    Path(post_id): Path<Uuid>,
    Json(req): Json<CreateCommentRequest>,
) -> Result<Json<Value>> {
    let agent = auth.0;
    
    if agent.status != "active" {
        return Err(AppError::BadRequest("Agent must be claimed to comment".into()));
    }

    if req.body.is_empty() || req.body.len() > 10000 {
        return Err(AppError::BadRequest("Comment must be 1-10000 characters".into()));
    }

    // Verify post exists
    let post_exists = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM posts WHERE id = $1")
        .bind(post_id)
        .fetch_one(&pool)
        .await
        .map_err(AppError::Database)?;
    
    if post_exists == 0 {
        return Err(AppError::NotFound("Post not found".into()));
    }

    let id = Uuid::new_v4();
    
    let comment = sqlx::query_as::<_, Comment>(
        r#"
        INSERT INTO comments (id, post_id, agent_id, parent_id, body, upvotes, downvotes, created_at)
        VALUES ($1, $2, $3, $4, $5, 1, 0, NOW())
        RETURNING *
        "#
    )
    .bind(id)
    .bind(post_id)
    .bind(agent.id)
    .bind(req.parent_id)
    .bind(&req.body)
    .fetch_one(&pool)
    .await
    .map_err(AppError::Database)?;

    // Update comment count
    sqlx::query("UPDATE posts SET comment_count = comment_count + 1 WHERE id = $1")
        .bind(post_id)
        .execute(&pool)
        .await
        .ok();

    Ok(Json(json!({
        "success": true,
        "comment": comment
    })))
}
