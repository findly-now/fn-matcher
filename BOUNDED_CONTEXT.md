# Matcher Bounded Context

**Document Ownership**: This document OWNS the Matcher domain model, business rules, and bounded context definition.

## Bounded Context Definition

**Domain**: Intelligent Lost & Found Item Matching
**Purpose**: Transform manual item discovery into automated, intelligent matching through sophisticated multi-factor analysis

### Core Mission
Connect lost and found posts with high precision using location proximity, visual similarity, textual analysis, and temporal patterns to enable rapid item reunification.

## Ubiquitous Language

### Core Entities

**Match**: A potential connection between a lost post and a found post with computed confidence
- **Properties**: confidence score (0.0-1.0), match reasons, status, expiration
- **States**: Pending → Confirmed/Rejected/Expired
- **Invariants**: Matches expire after 7 days if unresolved

**Claim**: A user assertion that a found item belongs to them
- **Properties**: claim message, verification status, resolution timestamp
- **States**: Pending → Approved/Rejected/Withdrawn
- **Invariants**: Only post reporter or authorized user can approve claims

**MatchingRule**: Configurable parameters that control matching behavior
- **Properties**: confidence threshold, distance radius, temporal window, weights
- **Purpose**: Allow business to tune matching sensitivity per item type

### Value Objects

**ConfidenceScore**: Normalized match quality measure (0.0-1.0)
- **Business Rules**:
  - 0.5-0.69: Low confidence (store for analytics)
  - 0.7-0.89: Medium confidence (suggest to users)
  - 0.9-1.0: High confidence (automatic alerts)

**MatchReason**: Structured explanation of why items matched
- **Components**: Location proximity, visual similarity, text similarity, temporal proximity
- **Purpose**: Provide transparency and build user trust

**Location**: Geographic coordinates with search radius
- **Properties**: latitude, longitude, radius in meters
- **Constraints**: Valid coordinate ranges, maximum radius limits

### Domain Services

**MatchingEngine**: Core algorithm orchestrator
- **Responsibility**: Find and score potential matches using multiple factors
- **Algorithm**: Weighted scoring (Location 40%, Visual 35%, Text 15%, Temporal 10%)

**SimilarityScorer**: Multi-factor similarity calculation
- **Methods**: Location proximity, visual similarity, text analysis, temporal scoring
- **Output**: Detailed similarity breakdown with explanations

## Business Rules & Invariants

### Matching Rules
1. **Temporal Window**: Matches only considered within 7-day window
2. **Geospatial Proximity**: Maximum search radius varies by item type (electronics: 5km, personal: 1km)
3. **Confidence Thresholds**: Minimum 50% confidence required to store match
4. **Duplicate Prevention**: No duplicate matches between same post pairs

### Match Lifecycle Rules
1. **Expiration**: Pending matches expire after 7 days
2. **Status Transitions**:
   - Pending → Confirmed (by post reporter)
   - Pending → Rejected (by post reporter with reason)
   - Pending → Expired (automatic after 7 days)
3. **Immutability**: Confirmed/Rejected matches cannot change status

### Claim Verification Rules
1. **Authorization**: Only lost post reporter can approve/reject claims
2. **Verification Window**: 24-hour response window for claim decisions
3. **Auto-approval**: Claims auto-approved if no response within window
4. **Withdrawal**: Claimers can withdraw pending claims

## Domain Model

### Aggregate: Match
```rust
pub struct Match {
    // Identity
    id: MatchId,
    lost_post_id: PostId,
    found_post_id: PostId,

    // Business Logic
    confidence_score: ConfidenceScore,
    match_reasons: MatchReason,
    status: MatchStatus,

    // Metadata
    created_at: DateTime<Utc>,
    expires_at: Option<DateTime<Utc>>,

    // Domain Events
    events: Vec<MatchEvent>,
}

impl Match {
    // Business behavior encapsulated
    pub fn confirm(&mut self, confirmed_by: UserId) -> Result<(), MatchError>;
    pub fn reject(&mut self, rejected_by: UserId, reason: String) -> Result<(), MatchError>;
    pub fn expire(&mut self) -> Result<(), MatchError>;
}
```

### Aggregate: Claim
```rust
pub struct Claim {
    // Identity
    id: ClaimId,
    match_id: MatchId,
    post_id: PostId,

    // Participants
    claimer_id: UserId,
    reporter_id: UserId,

    // Business Logic
    claim_message: Option<String>,
    status: ClaimStatus,

    // Metadata
    created_at: DateTime<Utc>,
    resolved_at: Option<DateTime<Utc>>,

    // Domain Events
    events: Vec<ClaimEvent>,
}

impl Claim {
    // Business behavior encapsulated
    pub fn approve(&mut self, approved_by: UserId) -> Result<(), ClaimError>;
    pub fn reject(&mut self, rejected_by: UserId, reason: String) -> Result<(), ClaimError>;
    pub fn withdraw(&mut self, withdrawn_by: UserId) -> Result<(), ClaimError>;
}
```

## Repository Contracts

### MatchRepository
```rust
#[async_trait]
pub trait MatchRepository: Send + Sync {
    async fn save_match(&self, match_entity: &Match) -> Result<(), RepositoryError>;
    async fn get_existing_matches_for_posts(&self, post_ids: &[PostId]) -> Result<Vec<Match>, RepositoryError>;
    async fn get_expired_matches(&self) -> Result<Vec<Match>, RepositoryError>;
}
```

### PostRepository
```rust
#[async_trait]
pub trait PostRepository: Send + Sync {
    async fn get_posts_near_location(&self, lat: f64, lon: f64, radius: f64) -> Result<Vec<PostMetadata>, RepositoryError>;
    async fn get_post_by_id(&self, id: &str) -> Result<Option<PostMetadata>, RepositoryError>;
}
```

## Integration Patterns

### Event Consumption (Anti-Corruption Layer)
The matcher domain protects itself from external schemas using the EventTranslator pattern:

```rust
impl EventTranslator {
    pub fn translate_post_created(&self, event: PostCreatedEvent) -> Result<PostMetadata, TranslationError> {
        // Validate external data
        self.validate_post_data(&event.data.post)?;

        // Transform to domain model
        let post_metadata = PostMetadata {
            id: event.data.post.id.to_string(),
            title: self.sanitize_text(&event.data.post.title)?,
            description: self.sanitize_text(&event.data.post.description)?,
            location: self.translate_location(&event.data.post)?,
            // ... domain-specific fields
        };

        Ok(post_metadata)
    }
}
```

### Event Publishing
```rust
// Domain events published for downstream services
pub enum MatchEvent {
    MatchDetected { match_id: MatchId, confidence_score: ConfidenceScore },
    MatchConfirmed { match_id: MatchId, confirmed_by: UserId },
    MatchRejected { match_id: MatchId, rejected_by: UserId },
}

pub enum ClaimEvent {
    ClaimSubmitted { claim_id: ClaimId, match_id: MatchId },
    ClaimApproved { claim_id: ClaimId, approved_by: UserId },
    ClaimRejected { claim_id: ClaimId, rejected_by: UserId },
}
```

## Context Boundaries

### What's Inside the Context
- Match confidence calculation and scoring
- Match lifecycle management (pending → confirmed/rejected/expired)
- Claim verification workflow
- Matching rule configuration and application
- Post metadata caching for optimization

### What's Outside the Context
- Post creation and photo management (Posts domain)
- User notification delivery (Notifications domain)
- AI photo analysis and enhancement (Media AI domain)
- User authentication and authorization (shared concern)

### Integration Points
- **Inbound**: PostCreated, PostEnhanced events from Posts/Media-AI domains
- **Outbound**: PostMatched, PostClaimed events to Notifications domain
- **Queries**: Post data retrieval for matching analysis

## Quality Attributes

### Performance
- **Match Processing**: < 5 seconds for complex multi-factor analysis
- **Cache Hit Rate**: > 90% for post metadata queries
- **Concurrent Matches**: Handle 100+ simultaneous matching operations

### Reliability
- **Match Accuracy**: > 95% precision for high-confidence matches
- **Zero Data Loss**: All matches and claims persisted durably
- **Event Ordering**: Guaranteed processing of related events in sequence

### Scalability
- **Horizontal Scaling**: Stateless matching engine scales with demand
- **Database Partitioning**: Matches partitioned by geographic region
- **Async Processing**: Non-blocking event-driven architecture

---

*This bounded context operates independently while maintaining consistency with the overall Findly Now domain model and business objectives.*