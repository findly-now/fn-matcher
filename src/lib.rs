pub mod application;
pub mod domain;
pub mod infrastructure;

use anyhow::{Context, Result};
use axum::Router;
use sqlx::PgPool;
use std::sync::Arc;
use tokio::task::JoinSet;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;
use tracing::{error, info, warn};

use crate::application::event_handlers::{PostCreatedHandler, PostEnhancedHandler};
use crate::domain::services::MatchingEngine;
use crate::infrastructure::{
    api::{create_api_routes, MatcherAppState},
    config::AppConfig,
    kafka::{ConsumerEvent, KafkaConsumerManager, KafkaEventProducer},
    repositories::postgres::{PostgresMatchRepository, PostgresPostRepository},
};

pub async fn run() -> Result<()> {
    // Load configuration
    let config = AppConfig::load()?;

    info!("Starting fn-matcher service on port {}", config.server.port);

    // Setup database connection
    let database_pool = setup_database(&config.database.url).await?;

    // Setup Kafka components
    let event_producer = Arc::new(
        KafkaEventProducer::new(config.kafka.clone())
            .await
            .context("Failed to create Kafka producer")?,
    );

    let (mut kafka_consumer, event_receiver) = KafkaConsumerManager::new(config.kafka.clone());

    // Setup repositories
    let match_repository = Arc::new(PostgresMatchRepository::new(database_pool.clone()));
    let post_repository = Arc::new(PostgresPostRepository::new(database_pool.clone()));

    // Setup domain services with configured weights
    let matching_engine = Arc::new(MatchingEngine::with_weights(
        config.matching.location_weight,
        config.matching.visual_weight,
        config.matching.text_weight,
        config.matching.temporal_weight,
    ));

    // Setup event handlers
    let mut post_created_handler = PostCreatedHandler::new(
        matching_engine.clone(),
        post_repository.clone(),
        match_repository.clone(),
        event_producer.clone(),
    );

    let post_enhanced_handler = PostEnhancedHandler::new(
        matching_engine.clone(),
        post_repository.clone(),
        match_repository.clone(),
        event_producer.clone(),
    );

    // Create application state for API
    let app_state = Arc::new(MatcherAppState {
        match_repository: PostgresMatchRepository::new(database_pool.clone()),
        post_repository: PostgresPostRepository::new(database_pool),
    });

    // Build API router
    let app = create_api_routes()
        .with_state(app_state)
        .layer(TraceLayer::new_for_http())
        .layer(CorsLayer::permissive());

    // Create task set for concurrent operations
    let mut tasks = JoinSet::new();

    // Start Kafka consumers
    tasks.spawn(async move {
        if let Err(e) = kafka_consumer.start().await {
            error!("Failed to start Kafka consumers: {}", e);
        }
    });

    // Start event processing loop
    tasks.spawn(async move {
        process_events(event_receiver, post_created_handler, post_enhanced_handler).await;
    });

    // Start web server
    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{}", config.server.port))
        .await
        .context("Failed to bind to port")?;

    info!("fn-matcher service is running on http://0.0.0.0:{}", config.server.port);

    tasks.spawn(async move {
        if let Err(e) = axum::serve(listener, app).await {
            error!("Web server error: {}", e);
        }
    });

    // Wait for any task to complete (which shouldn't happen in normal operation)
    while let Some(result) = tasks.join_next().await {
        match result {
            Ok(_) => warn!("A service task completed unexpectedly"),
            Err(e) => error!("A service task failed: {}", e),
        }
    }

    Ok(())
}

async fn setup_database(database_url: &str) -> Result<PgPool> {
    info!("Connecting to database...");

    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(10)
        .connect(database_url)
        .await
        .context("Failed to connect to database")?;

    // Run migrations
    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .context("Failed to run database migrations")?;

    info!("Database connection established and migrations applied");
    Ok(pool)
}

async fn process_events(
    mut event_receiver: tokio::sync::mpsc::UnboundedReceiver<ConsumerEvent>,
    mut post_created_handler: PostCreatedHandler,
    post_enhanced_handler: PostEnhancedHandler,
) {
    info!("Starting event processing loop");

    while let Some(event) = event_receiver.recv().await {
        match event {
            ConsumerEvent::PostCreated(post_created_event) => {
                if let Err(e) = post_created_handler.handle(post_created_event).await {
                    error!("Failed to handle PostCreated event: {}", e);
                }
            }
            ConsumerEvent::PostEnhanced(post_enhanced_event) => {
                if let Err(e) = post_enhanced_handler
                    .handle(post_enhanced_event, &mut post_created_handler)
                    .await
                {
                    error!("Failed to handle PostEnhanced event: {}", e);
                }
            }
        }
    }

    warn!("Event processing loop ended");
}