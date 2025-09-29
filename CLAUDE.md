# CLAUDE.md - FN Matcher Development Guidelines

**Document Ownership**: This document OWNS AI guidance for developing the Matcher domain service.

## Service Overview

**FN Matcher** is an intelligent Lost & Found item matching service that connects lost and found posts through multi-factor analysis. Built with Rust for high performance and safety, it processes events in real-time to enable rapid item reunification.

## Core Mission

Transform Lost & Found from manual searching to **intelligent, automated matching** through sophisticated algorithms combining location, visual, text, and temporal analysis.

**Key Business Context**: This service is the "brain" of the matching system, directly responsible for:
- 🎯 **Increasing Recovery Rates**: Intelligent matching improves success from 5% to 40%
- ⚡ **Speed to Recovery**: Automated matching reduces time from hours to minutes
- 🔍 **Match Quality**: ML-based confidence scoring prevents false positives
- 📊 **Learning Optimization**: Algorithm improves based on successful reunification patterns

## Technology Stack

### Core Framework
- **Axum**: Modern Rust web framework with excellent async support
- **SQLx**: Compile-time checked SQL queries with PostgreSQL
- **Tokio**: Async runtime for high concurrency
- **Serde**: Type-safe serialization/deserialization

### Domain Architecture
- **Rust DDD**: Strict type safety enforces domain invariants
- **Aggregate Pattern**: `Match` entity manages complete matching lifecycle
- **Repository Pattern**: Clean separation of domain and infrastructure
- **Event-Driven**: Consumes/publishes Kafka events asynchronously

### Performance Libraries
- **rdkafka**: High-performance Kafka client
- **PostGIS**: Spatial database operations for location matching
- **Tracing**: Structured logging and observability

## Development Commands

### Basic Development
```bash
# Service operations
make run             # Start matcher service
make dev             # Start with cargo watch (live reload)
make build           # Build release binary

# Testing
make test            # Run all tests
make e2e-test        # Complete E2E test suite

# Code quality
make fmt             # Format with rustfmt
make lint            # Run clippy linter
make tidy            # Clean dependencies
```

### Database Operations
```bash
make migrate         # Run database migrations
make docker-up       # Start local development environment
make docker-down     # Stop local development environment

# Advanced migrations
sqlx migrate add create_new_table
sqlx migrate revert
```

## Architecture Principles

### Domain-Driven Design in Rust
This service strictly follows DDD patterns with Rust type safety:

```rust
// Aggregate Root with invariants enforced by type system
pub struct Match {
    id: MatchId,                    // Strong typed ID
    confidence_score: ConfidenceScore,  // 0.0-1.0 validation
    status: MatchStatus,            // Enum prevents invalid states
    match_factors: Vec<MatchFactor>, // Rich domain objects
}

// Value objects with validation
pub struct ConfidenceScore(f64);
impl ConfidenceScore {
    pub fn new(value: f64) -> Result<Self, MatchError> {
        if (0.0..=1.0).contains(&value) {
            Ok(ConfidenceScore(value))
        } else {
            Err(MatchError::InvalidConfidenceScore { value })
        }
    }
}
```

### Event-Driven Patterns
```rust
// Event handling with strong typing
#[async_trait]
impl EventHandler<PostCreatedEvent> for MatchingEventHandler {
    async fn handle(&self, event: PostCreatedEvent) -> Result<(), EventError> {
        // Anti-corruption layer protects domain
        let post_data = self.translator.translate_post_event(event)?;

        // Domain service handles business logic
        self.matching_service.find_and_process_matches(post_data).await
    }
}
```

### Repository Pattern
```rust
// Domain interface
#[async_trait]
pub trait MatchRepository: Send + Sync {
    async fn create(&self, match_entity: &Match) -> Result<(), RepositoryError>;
    async fn find_by_id(&self, id: MatchId) -> Result<Option<Match>, RepositoryError>;
}

// Infrastructure implementation with compile-time SQL checking
impl MatchRepository for PostgresMatchRepository {
    async fn create(&self, match_entity: &Match) -> Result<(), RepositoryError> {
        sqlx::query!(
            r#"
            INSERT INTO matches (id, lost_post_id, found_post_id, confidence_score, status)
            VALUES ($1, $2, $3, $4, $5)
            "#,
            match_entity.id.as_uuid(),
            match_entity.lost_post_id.as_uuid(),
            match_entity.found_post_id.as_uuid(),
            match_entity.confidence_score.value(),
            match_entity.status.as_str()
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }
}
```

## Core Matching Algorithm

### Multi-Factor Scoring System
The service uses a sophisticated algorithm combining multiple factors:

```rust
pub struct MatchingWeights {
    location: f64,      // 0.40 - Physical proximity (most important)
    visual: f64,        // 0.35 - AI visual similarity
    text: f64,          // 0.15 - Description matching
    temporal: f64,      // 0.10 - Time proximity
}

impl MatchingService {
    pub async fn calculate_match_confidence(
        &self,
        lost_post: &PostData,
        found_post: &PostData,
    ) -> Result<ConfidenceScore, MatchingError> {
        // Parallel computation of all factors
        let (location_score, visual_score, text_score, temporal_score) = tokio::join!(
            self.calculate_location_proximity(lost_post, found_post),
            self.calculate_visual_similarity(lost_post, found_post),
            self.calculate_text_similarity(lost_post, found_post),
            self.calculate_temporal_proximity(lost_post, found_post)
        );

        let weighted_score =
            location_score? * self.weights.location +
            visual_score? * self.weights.visual +
            text_score? * self.weights.text +
            temporal_score? * self.weights.temporal;

        ConfidenceScore::new(weighted_score)
    }
}
```

### Confidence-Based Actions
```rust
impl MatchingService {
    async fn process_match_by_confidence(&self, match_score: ConfidenceScore) -> Result<(), MatchingError> {
        match match_score.value() {
            score if score >= 0.9 => {
                // Auto-alert both parties (very high confidence)
                self.create_confirmed_match(match_score).await?;
                self.publish_urgent_match_event().await?;
            },
            score if score >= 0.7 => {
                // Suggest match to users
                self.create_suggested_match(match_score).await?;
                self.publish_match_suggestion_event().await?;
            },
            score if score >= 0.5 => {
                // Store for manual review
                self.create_potential_match(match_score).await?;
            },
            _ => {
                // Discard low-confidence matches
                tracing::debug!("Low confidence match discarded: {}", match_score.value());
            }
        }

        Ok(())
    }
}
```

## Testing Strategy

### Rust Testing Patterns
All tests follow E2E approach with real adapters:

```rust
#[tokio::test]
async fn test_complete_matching_workflow() {
    // Initialize test environment with real database
    let test_app = TestApp::new().await;

    // Create test scenario
    let lost_post = TestData::create_lost_iphone_post();
    let found_post = TestData::create_matching_iphone_post();

    // Process events
    test_app.publish_event("post.created", lost_post.clone()).await;
    test_app.publish_event("post.created", found_post.clone()).await;

    // Verify matching occurred
    let matches = test_app.get_matches_for_post(lost_post.id).await;
    assert_eq!(matches.len(), 1);
    assert!(matches[0].confidence_score.value() > 0.8);

    // Verify events published
    let published_events = test_app.get_published_events("post.matched").await;
    assert_eq!(published_events.len(), 1);
}

#[tokio::test]
async fn test_location_scoring_precision() {
    let service = MatchingService::new();

    // Test precise location matching
    let same_location_score = service.calculate_location_proximity(
        &create_post_at_sf_union_square(),
        &create_post_at_sf_union_square(),
    ).await.unwrap();
    assert_eq!(same_location_score, 1.0);

    // Test distance falloff
    let nearby_score = service.calculate_location_proximity(
        &create_post_at_sf_union_square(),
        &create_post_500m_away(),
    ).await.unwrap();
    assert!(nearby_score > 0.8);
}
```

## Performance Guidelines

### Async Concurrency
```rust
// Process multiple match candidates concurrently
impl MatchingService {
    pub async fn process_match_candidates_parallel(
        &self,
        post: PostData,
        candidates: Vec<PostData>,
    ) -> Result<Vec<Match>, MatchingError> {
        let tasks: Vec<_> = candidates.into_iter().map(|candidate| {
            let service = Arc::clone(&self);
            let post = post.clone();

            tokio::spawn(async move {
                service.calculate_match_confidence(&post, &candidate).await
            })
        }).collect();

        // Wait for all tasks, filter successful matches
        let results = futures::future::join_all(tasks).await;
        let mut valid_matches = Vec::new();

        for result in results {
            if let Ok(Ok(confidence)) = result {
                if confidence.value() >= 0.7 {
                    valid_matches.push(Match::new(post.id, candidate.id, confidence));
                }
            }
        }

        Ok(valid_matches)
    }
}
```

### Database Optimization
```rust
// Optimized spatial queries with proper indexing
impl PostgresMatchRepository {
    pub async fn find_match_candidates(
        &self,
        location: Location,
        item_type: ItemType,
        radius_meters: u32,
    ) -> Result<Vec<PostData>, RepositoryError> {
        let candidates = sqlx::query_as!(
            PostData,
            r#"
            SELECT post_id, item_type, title, description,
                   ST_X(location::geometry) as lng,
                   ST_Y(location::geometry) as lat,
                   ST_Distance(location, ST_MakePoint($1, $2)) as distance
            FROM post_cache
            WHERE item_type = $3
              AND ST_DWithin(location, ST_MakePoint($1, $2), $4)
              AND expires_at > NOW()
            ORDER BY distance ASC, created_at DESC
            LIMIT 100
            "#,
            location.lng,
            location.lat,
            item_type.as_str(),
            radius_meters as i32
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(candidates)
    }
}
```

## Error Handling Standards

### Rust Error Patterns
```rust
#[derive(Debug, thiserror::Error)]
pub enum MatchingError {
    #[error("Post not found: {id}")]
    PostNotFound { id: String },

    #[error("Invalid confidence score: {score} (must be 0.0-1.0)")]
    InvalidConfidenceScore { score: f64 },

    #[error("Match {id} already claimed")]
    AlreadyClaimed { id: String },

    #[error("Database operation failed")]
    Database(#[from] sqlx::Error),

    #[error("Event processing failed: {reason}")]
    EventProcessing { reason: String },
}

// Axum error response conversion
impl IntoResponse for MatchingError {
    fn into_response(self) -> Response {
        let (status, message) = match &self {
            MatchingError::PostNotFound { .. } => (StatusCode::NOT_FOUND, self.to_string()),
            MatchingError::AlreadyClaimed { .. } => (StatusCode::CONFLICT, self.to_string()),
            MatchingError::InvalidConfidenceScore { .. } => (StatusCode::BAD_REQUEST, self.to_string()),
            _ => (StatusCode::INTERNAL_SERVER_ERROR, "Internal server error".to_string()),
        };

        (status, Json(json!({"error": message}))).into_response()
    }
}
```

## Monitoring & Observability

### Structured Logging
```rust
use tracing::{info, warn, instrument};

impl MatchingService {
    #[instrument(skip(self), fields(post_id = %post.id, candidates_count = candidates.len()))]
    pub async fn find_matches(&self, post: PostData, candidates: Vec<PostData>) -> Result<Vec<Match>, MatchingError> {
        info!("Starting match finding process");

        let matches = self.process_match_candidates(post, candidates).await?;

        info!(
            matches_found = matches.len(),
            avg_confidence = matches.iter().map(|m| m.confidence_score.value()).sum::<f64>() / matches.len() as f64,
            "Match finding completed"
        );

        Ok(matches)
    }
}
```

### Health Checks
```rust
pub async fn health_check(State(app_state): State<AppState>) -> impl IntoResponse {
    let health_status = HealthStatus {
        service: "fn-matcher".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        database: check_database_health(&app_state.db_pool).await,
        kafka: check_kafka_health(&app_state.kafka_client).await,
        matching_algorithm: check_algorithm_health().await,
    };

    let status_code = if health_status.is_healthy() {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };

    (status_code, Json(health_status))
}
```

## Important Notes

### Business Context Alignment
**Remember**: This is not a generic matching engine - it's specifically designed for Lost & Found item reunification. All algorithmic decisions should optimize for:

- **High Precision**: False positives waste users' time and reduce trust
- **Location Priority**: Physical proximity is the strongest indicator for Lost & Found
- **Time Sensitivity**: Recent items have higher probability of successful reunification
- **Item Type Specificity**: Different items have different movement patterns (electronics vs jewelry)

### Performance Considerations
- **Concurrent Processing**: Use tokio::spawn for parallel match calculations
- **Database Connection Pooling**: SQLx manages connections efficiently
- **Spatial Query Optimization**: PostGIS indexes are crucial for performance
- **Event Processing**: Non-blocking async handlers prevent bottlenecks

### Safety & Reliability
- **Type Safety**: Rust's type system prevents runtime errors
- **Null Safety**: Option types handle missing data explicitly
- **Memory Safety**: No segfaults or buffer overflows
- **Concurrent Safety**: Send/Sync traits ensure thread safety

The matcher service is the algorithmic heart of the reunification process - its accuracy and performance directly impact the platform's success in helping people recover their lost items.

---

**Key Reminder**: This service enables rapid reunification through intelligent matching. All architectural and algorithmic decisions should support the core mission of connecting lost items with their owners faster and more accurately than manual searching.