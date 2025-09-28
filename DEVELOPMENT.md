# fn-matcher Development Guide

**Document Ownership**: This document OWNS all development workflows for the Matcher domain service.

## Prerequisites

- **Rust** 1.70+ with Cargo
- **Docker** for local testing
- **PostgreSQL** with PostGIS extension
- **sqlx-cli** for migrations
- **Cloud credentials** configured (see [../fn-docs/CLOUD-SETUP.md](../fn-docs/CLOUD-SETUP.md))

## Environment Setup

```bash
# Clone and navigate
git clone <repository-url>
cd fn-matcher

# Setup environment
cp .env.example .env
# Edit .env with your cloud credentials

# Install sqlx-cli for migrations
cargo install sqlx-cli --no-default-features --features rustls,postgres

# Start development environment
make docker-up

# Run database migrations
make migrate

# Start service with live reload
make dev
```

## Development Commands

### Service Operations
```bash
make run                   # Start service
make dev                   # Start with cargo watch (live reload)
make build                 # Build release binary
make docker-up             # Start local development environment
make docker-down           # Stop local development environment
```

### Database Operations
```bash
make migrate               # Run database migrations
sqlx migrate add <name>    # Create new migration
sqlx migrate revert        # Rollback last migration
```

### Testing
```bash
make test                  # Run all tests
make e2e-test             # Complete E2E test suite
```

### Code Quality
```bash
make fmt                   # Format code with rustfmt
make lint                  # Run clippy linter
make tidy                  # Clean up dependencies
```

## Domain-Driven Design Architecture

### Aggregate Root: Match
The Match entity manages the complete matching lifecycle:

```rust
pub struct Match {
    pub id: MatchId,
    pub lost_post_id: PostId,
    pub found_post_id: PostId,
    pub confidence_score: ConfidenceScore,
    pub match_factors: Vec<MatchFactor>,
    pub status: MatchStatus,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub claimed_at: Option<DateTime<Utc>>,
    pub claimer_id: Option<UserId>,
}

impl Match {
    // Business rules enforced
    pub fn claim(&mut self, user_id: UserId, verification_data: ClaimData) -> Result<(), MatchError> {
        if self.status != MatchStatus::Pending {
            return Err(MatchError::AlreadyClaimed);
        }

        if self.is_expired() {
            return Err(MatchError::Expired);
        }

        self.status = MatchStatus::Claimed;
        self.claimer_id = Some(user_id);
        self.claimed_at = Some(Utc::now());

        Ok(())
    }
}
```

### Value Objects
```rust
pub struct ConfidenceScore(f64);  // 0.0 to 1.0

pub enum MatchFactor {
    LocationProximity { distance_meters: u32, score: f64 },
    VisualSimilarity { similarity_score: f64 },
    TextSimilarity { description_match: f64 },
    TemporalProximity { hours_apart: u32, score: f64 },
    CategoryMatch { exact_match: bool },
}

pub enum MatchStatus {
    Pending,
    Claimed,
    Verified,
    Rejected,
    Expired,
}
```

### Repository Pattern
```rust
#[async_trait]
pub trait MatchRepository: Send + Sync {
    async fn create(&self, match_entity: &Match) -> Result<(), RepositoryError>;
    async fn find_by_id(&self, id: MatchId) -> Result<Option<Match>, RepositoryError>;
    async fn find_pending_for_post(&self, post_id: PostId) -> Result<Vec<Match>, RepositoryError>;
    async fn update_status(&self, id: MatchId, status: MatchStatus) -> Result<(), RepositoryError>;
}

// Implementation in infrastructure layer
pub struct PostgresMatchRepository {
    pool: PgPool,
}
```

## Matching Algorithm

### Multi-Factor Scoring
The service uses a weighted algorithm combining multiple factors:

```rust
pub struct MatchingService {
    location_weight: f64,      // 0.4 - Most important for Lost & Found
    visual_weight: f64,        // 0.3 - AI-powered similarity
    text_weight: f64,          // 0.2 - Description matching
    temporal_weight: f64,      // 0.1 - Time proximity
}

impl MatchingService {
    pub async fn calculate_match_score(
        &self,
        lost_post: &PostData,
        found_post: &PostData,
    ) -> Result<ConfidenceScore, MatchingError> {
        let location_score = self.calculate_location_proximity(lost_post, found_post).await?;
        let visual_score = self.calculate_visual_similarity(lost_post, found_post).await?;
        let text_score = self.calculate_text_similarity(lost_post, found_post).await?;
        let temporal_score = self.calculate_temporal_proximity(lost_post, found_post);

        let weighted_score = (
            location_score * self.location_weight +
            visual_score * self.visual_weight +
            text_score * self.text_weight +
            temporal_score * self.temporal_weight
        );

        Ok(ConfidenceScore::new(weighted_score))
    }
}
```

### Location Proximity Algorithm
```rust
impl MatchingService {
    async fn calculate_location_proximity(
        &self,
        lost_post: &PostData,
        found_post: &PostData,
    ) -> Result<f64, MatchingError> {
        let distance = calculate_haversine_distance(
            lost_post.location,
            found_post.location,
        );

        // Score based on item type and distance
        let max_distance = match lost_post.item_type {
            ItemType::Electronics => 5000.0,  // 5km for mobile items
            ItemType::Jewelry => 2000.0,      // 2km for valuable items
            ItemType::Documents => 1000.0,    // 1km for documents
            ItemType::Clothing => 3000.0,     // 3km for clothing
            _ => 2500.0,                       // Default
        };

        Ok((max_distance - distance.min(max_distance)) / max_distance)
    }
}
```

## Event-Driven Architecture

### Event Consumption
The service consumes events from other domains:

```rust
#[derive(Debug, Clone, Deserialize)]
pub struct PostCreatedEvent {
    pub post_id: String,
    pub item_type: String,
    pub location: Location,
    pub description: String,
    pub photo_urls: Vec<String>,
    pub created_at: DateTime<Utc>,
}

#[async_trait]
impl EventHandler<PostCreatedEvent> for MatchingEventHandler {
    async fn handle(&self, event: PostCreatedEvent) -> Result<(), EventError> {
        let post_data = self.translator.translate_post_event(event)?;

        // Find potential matches
        let potential_matches = self.matching_service
            .find_potential_matches(&post_data)
            .await?;

        // Process each match above threshold
        for match_candidate in potential_matches {
            if match_candidate.confidence_score.value() >= 0.7 {
                self.process_match(match_candidate).await?;
            }
        }

        Ok(())
    }
}
```

### Event Publishing
```rust
#[derive(Debug, Clone, Serialize)]
pub struct PostMatchedEvent {
    pub match_id: String,
    pub lost_post_id: String,
    pub found_post_id: String,
    pub confidence_score: f64,
    pub match_factors: Vec<MatchFactor>,
    pub timestamp: DateTime<Utc>,
}

impl MatchingService {
    async fn publish_match_found(&self, match_entity: &Match) -> Result<(), EventError> {
        let event = PostMatchedEvent {
            match_id: match_entity.id.to_string(),
            lost_post_id: match_entity.lost_post_id.to_string(),
            found_post_id: match_entity.found_post_id.to_string(),
            confidence_score: match_entity.confidence_score.value(),
            match_factors: match_entity.match_factors.clone(),
            timestamp: Utc::now(),
        };

        self.event_publisher.publish("post.matched", event).await
    }
}
```

## Database Schema

### Matches Table
```sql
CREATE TABLE matches (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    lost_post_id UUID NOT NULL,
    found_post_id UUID NOT NULL,
    confidence_score DECIMAL(3,2) NOT NULL CHECK (confidence_score >= 0 AND confidence_score <= 1),
    match_factors JSONB NOT NULL,
    status VARCHAR(20) NOT NULL DEFAULT 'pending',
    created_at TIMESTAMP WITH TIME ZONE DEFAULT NOW(),
    expires_at TIMESTAMP WITH TIME ZONE NOT NULL,
    claimed_at TIMESTAMP WITH TIME ZONE,
    claimer_id UUID,
    verification_data JSONB
);

-- Indexes for performance
CREATE INDEX idx_matches_lost_post_id ON matches(lost_post_id);
CREATE INDEX idx_matches_found_post_id ON matches(found_post_id);
CREATE INDEX idx_matches_status ON matches(status);
CREATE INDEX idx_matches_confidence ON matches(confidence_score DESC);
```

### Post Cache Table
```sql
CREATE TABLE post_cache (
    post_id UUID PRIMARY KEY,
    item_type VARCHAR(50) NOT NULL,
    title VARCHAR(200) NOT NULL,
    description TEXT,
    location GEOGRAPHY(POINT, 4326) NOT NULL,
    search_radius INTEGER NOT NULL,
    photo_embeddings VECTOR(512),  -- For visual similarity
    created_at TIMESTAMP WITH TIME ZONE NOT NULL,
    expires_at TIMESTAMP WITH TIME ZONE NOT NULL,
    last_updated TIMESTAMP WITH TIME ZONE DEFAULT NOW()
);

-- PostGIS spatial index
CREATE INDEX idx_post_cache_location ON post_cache USING GIST (location);
CREATE INDEX idx_post_cache_type ON post_cache(item_type);
```

## Testing Guidelines

### E2E Test Structure
```rust
#[tokio::test]
async fn test_complete_matching_workflow() {
    // Initialize test environment
    let test_app = TestApp::new().await;

    // Create lost post event
    let lost_post = create_test_lost_post();
    test_app.publish_event("post.created", lost_post).await;

    // Create found post event that should match
    let found_post = create_matching_found_post();
    test_app.publish_event("post.created", found_post).await;

    // Wait for async processing
    tokio::time::sleep(Duration::from_millis(100)).await;

    // Verify match was created
    let matches = test_app.get_matches_for_post(lost_post.id).await;
    assert_eq!(matches.len(), 1);
    assert!(matches[0].confidence_score.value() > 0.7);

    // Verify match event was published
    let published_events = test_app.get_published_events("post.matched").await;
    assert_eq!(published_events.len(), 1);
}
```

### Algorithm Testing
```rust
#[tokio::test]
async fn test_location_scoring_algorithm() {
    let service = MatchingService::new();

    // Test same location
    let score = service.calculate_location_proximity(
        &create_post_at_location(37.7749, -122.4194),
        &create_post_at_location(37.7749, -122.4194),
    ).await.unwrap();
    assert_eq!(score, 1.0);

    // Test maximum distance
    let score = service.calculate_location_proximity(
        &create_post_at_location(37.7749, -122.4194),
        &create_post_at_location(40.7128, -74.0060),  // 2500+ miles away
    ).await.unwrap();
    assert_eq!(score, 0.0);
}
```

## Performance Optimization

### Spatial Queries
```sql
-- Optimized match candidate query
SELECT pc.post_id, pc.item_type, pc.title, pc.description,
       ST_Distance(pc.location, ST_MakePoint($1, $2)) as distance
FROM post_cache pc
WHERE pc.item_type = $3
  AND pc.post_id != $4
  AND ST_DWithin(pc.location, ST_MakePoint($1, $2), $5)
  AND pc.expires_at > NOW()
ORDER BY
  pc.created_at DESC,
  distance ASC
LIMIT 100;
```

### Async Processing
```rust
impl MatchingService {
    pub async fn process_matches_concurrently(
        &self,
        post_data: PostData,
        candidates: Vec<PostData>,
    ) -> Result<Vec<Match>, MatchingError> {
        let tasks = candidates.into_iter().map(|candidate| {
            let service = self.clone();
            let post_data = post_data.clone();

            tokio::spawn(async move {
                service.calculate_match_score(&post_data, &candidate).await
            })
        });

        let results = futures::future::join_all(tasks).await;

        // Process results and filter by threshold
        let mut matches = Vec::new();
        for result in results {
            if let Ok(Ok(score)) = result {
                if score.value() >= 0.7 {
                    matches.push(Match::new(post_data.id, candidate.id, score));
                }
            }
        }

        Ok(matches)
    }
}
```

## Error Handling

### Custom Error Types
```rust
#[derive(Debug, thiserror::Error)]
pub enum MatchingError {
    #[error("Post not found: {id}")]
    PostNotFound { id: String },

    #[error("Invalid confidence score: {score}")]
    InvalidConfidenceScore { score: f64 },

    #[error("Match already claimed")]
    AlreadyClaimed,

    #[error("Match has expired")]
    Expired,

    #[error("Database error: {0}")]
    Database(#[from] sqlx::Error),

    #[error("Event processing error: {0}")]
    Event(String),
}

// HTTP error mapping
impl IntoResponse for MatchingError {
    fn into_response(self) -> Response {
        let (status, error_message) = match self {
            MatchingError::PostNotFound { .. } => (StatusCode::NOT_FOUND, self.to_string()),
            MatchingError::AlreadyClaimed | MatchingError::Expired => {
                (StatusCode::CONFLICT, self.to_string())
            }
            MatchingError::InvalidConfidenceScore { .. } => {
                (StatusCode::BAD_REQUEST, self.to_string())
            }
            _ => (StatusCode::INTERNAL_SERVER_ERROR, "Internal server error".to_string()),
        };

        let body = Json(json!({ "error": error_message }));
        (status, body).into_response()
    }
}
```

## API Endpoints

### Match Management
```rust
// GET /api/matches?post_id={id}
pub async fn get_matches_for_post(
    Query(params): Query<GetMatchesQuery>,
    State(app_state): State<AppState>,
) -> Result<Json<Vec<MatchResponse>>, MatchingError> {
    let matches = app_state.match_service
        .find_matches_for_post(params.post_id)
        .await?;

    Ok(Json(matches.into_iter().map(MatchResponse::from).collect()))
}

// POST /api/matches/{id}/claim
pub async fn claim_match(
    Path(match_id): Path<String>,
    Json(claim_data): Json<ClaimMatchRequest>,
    State(app_state): State<AppState>,
) -> Result<Json<MatchResponse>, MatchingError> {
    let updated_match = app_state.match_service
        .claim_match(match_id.parse()?, claim_data.user_id, claim_data.verification)
        .await?;

    Ok(Json(MatchResponse::from(updated_match)))
}
```

---

*For architecture and cross-service standards, see [../fn-docs/](../fn-docs/)*