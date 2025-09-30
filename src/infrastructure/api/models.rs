use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use validator::Validate;

// Response models
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiResponse<T> {
    pub success: bool,
    pub data: Option<T>,
    pub error: Option<String>,
    pub timestamp: DateTime<Utc>,
}

impl<T> ApiResponse<T> {
    pub fn success(data: T) -> Self {
        Self {
            success: true,
            data: Some(data),
            error: None,
            timestamp: Utc::now(),
        }
    }

    pub fn error(message: String) -> Self {
        Self {
            success: false,
            data: None,
            error: Some(message),
            timestamp: Utc::now(),
        }
    }
}

// Match-related models
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchResponse {
    pub id: Uuid,
    pub lost_post_id: Uuid,
    pub found_post_id: Uuid,
    pub reporter_id: String,
    pub finder_id: String,
    pub confidence_score: f64,
    pub confidence_level: String,
    pub match_reasons: serde_json::Value,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub expires_at: Option<DateTime<Utc>>,
    pub age_hours: i64,
    pub time_until_expiry_hours: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchSummary {
    pub id: Uuid,
    pub confidence_score: f64,
    pub status: String,
    pub primary_reason: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchListResponse {
    pub matches: Vec<MatchSummary>,
    pub total_count: usize,
    pub page: u32,
    pub page_size: u32,
    pub has_more: bool,
}

// Claim-related models
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct ClaimRequest {
    #[validate(length(min = 1, max = 1000, message = "Claim message must be between 1 and 1000 characters"))]
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClaimResponse {
    pub id: Uuid,
    pub match_id: Uuid,
    pub post_id: Uuid,
    pub claimer_id: String,
    pub reporter_id: String,
    pub claim_message: Option<String>,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub resolved_at: Option<DateTime<Utc>>,
}

// Action request models
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct ConfirmMatchRequest {
    #[validate(length(min = 1, message = "User ID is required"))]
    pub confirmed_by: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct RejectMatchRequest {
    #[validate(length(min = 1, message = "User ID is required"))]
    pub rejected_by: String,
    #[validate(length(max = 500, message = "Rejection reason must be less than 500 characters"))]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct ApproveClaimRequest {
    #[validate(length(min = 1, message = "User ID is required"))]
    pub approved_by: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct RejectClaimRequest {
    #[validate(length(min = 1, message = "User ID is required"))]
    pub rejected_by: String,
    #[validate(length(max = 500, message = "Rejection reason must be less than 500 characters"))]
    pub reason: Option<String>,
}

// Contact exchange models
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct ContactExchangeRequest {
    #[validate(length(min = 1, message = "User ID is required"))]
    pub user_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContactExchangeResponse {
    pub match_id: Uuid,
    pub contact: ContactInfo,
    pub exchange_id: String,
    pub expires_at: DateTime<Utc>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContactInfo {
    pub user_id: String,
    pub email: String,
    pub phone: Option<String>,
    pub display_name: Option<String>,
}

// Query parameters
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct MatchQueryParams {
    #[validate(range(min = 1, max = 100, message = "Page size must be between 1 and 100"))]
    pub page_size: Option<u32>,
    #[validate(range(min = 1, message = "Page must be at least 1"))]
    pub page: Option<u32>,
    pub status: Option<String>,
    pub min_confidence: Option<f64>,
    pub max_confidence: Option<f64>,
    pub user_id: Option<String>,
}

impl Default for MatchQueryParams {
    fn default() -> Self {
        Self {
            page_size: Some(20),
            page: Some(1),
            status: None,
            min_confidence: None,
            max_confidence: None,
            user_id: None,
        }
    }
}

// Statistics models
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchingStats {
    pub total_matches: i64,
    pub pending_matches: i64,
    pub confirmed_matches: i64,
    pub rejected_matches: i64,
    pub expired_matches: i64,
    pub claimed_matches: i64,
    pub average_confidence: f64,
    pub high_confidence_matches: i64,
    pub matches_last_24h: i64,
    pub matches_last_7d: i64,
    pub cache_stats: CacheStatsResponse,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheStatsResponse {
    pub total_posts: i64,
    pub lost_posts: i64,
    pub found_posts: i64,
    pub enhanced_posts: i64,
    pub expired_posts: i64,
}

// Error response model
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorResponse {
    pub error: String,
    pub code: String,
    pub details: Option<serde_json::Value>,
    pub timestamp: DateTime<Utc>,
}

impl ErrorResponse {
    pub fn new(error: String, code: String) -> Self {
        Self {
            error,
            code,
            details: None,
            timestamp: Utc::now(),
        }
    }

    pub fn with_details(error: String, code: String, details: serde_json::Value) -> Self {
        Self {
            error,
            code,
            details: Some(details),
            timestamp: Utc::now(),
        }
    }

    pub fn validation_error(details: serde_json::Value) -> Self {
        Self::with_details(
            "Validation failed".to_string(),
            "VALIDATION_ERROR".to_string(),
            details,
        )
    }

    pub fn not_found(resource: &str) -> Self {
        Self::new(
            format!("{} not found", resource),
            "NOT_FOUND".to_string(),
        )
    }

    pub fn internal_error() -> Self {
        Self::new(
            "Internal server error".to_string(),
            "INTERNAL_ERROR".to_string(),
        )
    }

    pub fn bad_request(message: String) -> Self {
        Self::new(message, "BAD_REQUEST".to_string())
    }
}

// Conversion implementations
impl From<&crate::domain::entities::Match> for MatchResponse {
    fn from(match_entity: &crate::domain::entities::Match) -> Self {
        let match_reasons_json = serde_json::to_value(match_entity.match_reasons())
            .unwrap_or(serde_json::Value::Null);

        Self {
            id: match_entity.id(),
            lost_post_id: match_entity.lost_post_id(),
            found_post_id: match_entity.found_post_id(),
            reporter_id: match_entity.reporter_id().to_string(),
            finder_id: match_entity.finder_id().to_string(),
            confidence_score: match_entity.confidence_score().value(),
            confidence_level: match_entity.confidence_score().confidence_level().to_string(),
            match_reasons: match_reasons_json,
            status: match_entity.status().to_string(),
            created_at: match_entity.created_at(),
            updated_at: match_entity.updated_at(),
            expires_at: match_entity.expires_at(),
            age_hours: match_entity.age_in_hours(),
            time_until_expiry_hours: match_entity.time_until_expiry().map(|d| d.num_hours()),
        }
    }
}

impl From<&crate::domain::entities::Match> for MatchSummary {
    fn from(match_entity: &crate::domain::entities::Match) -> Self {
        Self {
            id: match_entity.id(),
            confidence_score: match_entity.confidence_score().value(),
            status: match_entity.status().to_string(),
            primary_reason: match_entity.match_reasons().primary_reason().map(|r| r.to_string()),
            created_at: match_entity.created_at(),
        }
    }
}

impl From<&crate::domain::entities::Claim> for ClaimResponse {
    fn from(claim: &crate::domain::entities::Claim) -> Self {
        Self {
            id: claim.id(),
            match_id: claim.match_id(),
            post_id: claim.post_id(),
            claimer_id: claim.claimer_id().to_string(),
            reporter_id: claim.reporter_id().to_string(),
            claim_message: claim.claim_message().map(|s| s.to_string()),
            status: claim.status().to_string(),
            created_at: claim.created_at(),
            updated_at: claim.updated_at(),
            resolved_at: claim.resolved_at(),
        }
    }
}

impl From<&crate::infrastructure::repositories::postgres::CacheStats> for CacheStatsResponse {
    fn from(stats: &crate::infrastructure::repositories::postgres::CacheStats) -> Self {
        Self {
            total_posts: stats.total_posts,
            lost_posts: stats.lost_posts,
            found_posts: stats.found_posts,
            enhanced_posts: stats.enhanced_posts,
            expired_posts: stats.expired_posts,
        }
    }
}