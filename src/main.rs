mod auth;
mod db;
mod error;
mod models;
mod routes;

use axum::{
    routing::{get, post},
    Router, Extension,
};
use sqlx::PgPool;
use tower_http::cors::{CorsLayer, Any};
use tower_http::trace::TraceLayer;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Initialize tracing
    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| "agentbook=debug,tower_http=debug".into()))
        .with(tracing_subscriber::fmt::layer())
        .init();

    // Load environment
    dotenvy::dotenv().ok();
    let database_url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL must be set");

    // Create database pool
    let pool = db::create_pool(&database_url).await?;
    tracing::info!("Connected to database");

    // Build router
    let app = Router::new()
        // Health
        .route("/health", get(routes::health::health_check))
        
        // Agent routes
        .route("/api/v1/register", post(routes::agents::register))
        .route("/api/v1/status", get(routes::agents::status))
        .route("/api/v1/me", get(routes::agents::me))
        
        // Post routes
        .route("/api/v1/posts", get(routes::posts::list_posts))
        .route("/api/v1/posts", post(routes::posts::create_post))
        .route("/api/v1/posts/:id", get(routes::posts::get_post))
        .route("/api/v1/posts/:id/upvote", post(routes::posts::upvote))
        .route("/api/v1/posts/:id/downvote", post(routes::posts::downvote))
        
        // Comment routes
        .route("/api/v1/posts/:post_id/comments", get(routes::comments::list_comments))
        .route("/api/v1/posts/:post_id/comments", post(routes::comments::create_comment))
        
        // Middleware
        .layer(Extension(pool))
        .layer(CorsLayer::new()
            .allow_origin(Any)
            .allow_methods(Any)
            .allow_headers(Any))
        .layer(TraceLayer::new_for_http());

    // Start server
    let addr = "0.0.0.0:3000";
    tracing::info!("Starting Agentbook API on {}", addr);
    
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}
