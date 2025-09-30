/// Models that exactly match the API documentation format
/// These models ensure we return responses that match the documented API exactly

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use validator::Validate;

/// The exact match response format from the API documentation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentedMatchResponse {
    pub id: Uuid,
    pub lost_post_id: Uuid,
    pub found_post_id: Uuid,
    pub confidence_score: f64,
    pub match_quality: String, // "High", "Medium", "Low"
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub expires_at: Option<DateTime<Utc>>,
    pub confirmed_at: Option<DateTime<Utc>>,
    pub confirmed_by: Option<String>,
    pub reasons: Vec<MatchReasonResponse>,
    pub lost_post: PostSummaryResponse,
    pub found_post: PostSummaryResponse,
}

/// Match reason response as documented
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchReasonResponse {
    pub factor: String, // "location", "visual", "text", "temporal"
    pub score: f64,
    pub weight: f64,
    pub details: serde_json::Value,
}

/// Post summary as documented
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostSummaryResponse {
    pub id: Uuid,
    pub title: String,
    pub post_type: String, // "lost" or "found"
    pub location: LocationResponse,
    pub photos: Vec<String>,
    pub created_at: DateTime<Utc>,
}

/// Location response as documented
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocationResponse {
    pub lat: f64,
    pub lng: f64,
}

/// List matches response with pagination as documented
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentedMatchListResponse {
    pub matches: Vec<DocumentedMatchResponse>,
    pub pagination: PaginationResponse,
}

/// Pagination response as documented
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaginationResponse {
    pub total: i64,
    pub limit: i32,
    pub offset: i32,
    pub has_more: bool,
}

/// Confirm match request as documented
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct DocumentedConfirmMatchRequest {
    #[validate(length(min = 1, message = "User ID is required"))]
    pub user_id: String,
    pub notes: Option<String>,
}

/// Confirm match response as documented
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentedConfirmMatchResponse {
    pub id: Uuid,
    pub status: String,
    pub confirmed_at: DateTime<Utc>,
    pub confirmed_by: String,
    pub message: String,
}

/// Reject match request as documented
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct DocumentedRejectMatchRequest {
    #[validate(length(min = 1, message = "User ID is required"))]
    pub user_id: String,
    pub reason: Option<String>,
    pub notes: Option<String>,
}

/// Reject match response as documented
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentedRejectMatchResponse {
    pub id: Uuid,
    pub status: String,
    pub rejected_at: DateTime<Utc>,
    pub rejected_by: String,
    pub rejection_reason: Option<String>,
    pub message: String,
}

/// Claim item request as documented
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct DocumentedClaimItemRequest {
    #[validate(length(min = 1, message = "User ID is required"))]
    pub user_id: String,
    pub contact_method: String, // "phone", "email"
    pub contact_value: String,
    pub preferred_meeting_location: Option<String>,
    pub notes: Option<String>,
}

/// Claim item response as documented
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentedClaimItemResponse {
    pub claim_id: String,
    pub match_id: Uuid,
    pub status: String,
    pub verification_code: String,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub next_steps: Vec<String>,
    pub message: String,
}

/// Secure contact exchange request for privacy-protected communication
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct SecureContactExchangeRequest {
    #[validate(length(min = 1, message = "User ID is required"))]
    pub user_id: String,
    pub contact_method: String, // "phone", "email", "in_app_messaging"
    pub contact_value: String,  // Will be masked in responses
    pub meeting_preference: Option<String>,
    pub notes: Option<String>,
}

/// Secure contact exchange response with masked information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecureContactExchangeResponse {
    pub exchange_id: String,
    pub match_id: Uuid,
    pub status: String, // "pending", "active", "completed", "expired", "cancelled"
    pub requester_contact_method: String,
    pub responder_contact_method: Option<String>,
    pub verification_required: bool,
    pub expires_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub instructions: Vec<String>,
    pub privacy_notice: String,
}

/// Claims list response as documented
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentedClaimsListResponse {
    pub claims: Vec<ClaimSummaryResponse>,
    pub total_claims: i32,
    pub verified_claims: i32,
    pub pending_claims: i32,
}

/// Individual claim summary as documented
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClaimSummaryResponse {
    pub id: String,
    pub user_id: String,
    pub status: String,
    pub contact_method: String,
    pub contact_value: String, // Partially masked for privacy
    pub verification_code: String, // Partially masked
    pub created_at: DateTime<Utc>,
    pub verified_at: Option<DateTime<Utc>>,
    pub notes: Option<String>,
}

/// Statistics response as documented
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentedStatsResponse {
    pub time_period: TimePeriodResponse,
    pub matching_performance: MatchingPerformanceResponse,
    pub timing_metrics: TimingMetricsResponse,
    pub algorithm_breakdown: AlgorithmBreakdownResponse,
    pub user_engagement: UserEngagementResponse,
}

/// Time period for stats as documented
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimePeriodResponse {
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
}

/// Matching performance metrics as documented
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchingPerformanceResponse {
    pub total_matches_created: i64,
    pub high_confidence_matches: i64,
    pub medium_confidence_matches: i64,
    pub low_confidence_matches: i64,
    pub confirmed_matches: i64,
    pub rejected_matches: i64,
    pub expired_matches: i64,
    pub claimed_items: i64,
    pub success_rate: f64,
    pub average_confidence: f64,
}

/// Timing metrics as documented
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimingMetricsResponse {
    pub average_match_detection_time_ms: f64,
    pub average_time_to_confirmation_hours: f64,
    pub average_time_to_claim_hours: f64,
}

/// Algorithm breakdown as documented
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlgorithmBreakdownResponse {
    pub location_factor_avg: f64,
    pub visual_factor_avg: f64,
    pub text_factor_avg: f64,
    pub temporal_factor_avg: f64,
}

/// User engagement metrics as documented
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserEngagementResponse {
    pub matches_viewed: i64,
    pub matches_confirmed: i64,
    pub matches_rejected: i64,
    pub user_response_rate: f64,
}

/// Query parameters as documented
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct DocumentedMatchQueryParams {
    pub user_id: Option<String>,
    pub post_id: Option<String>,
    pub status: Option<String>,
    pub confidence_min: Option<f64>,
    pub confidence_max: Option<f64>,
    #[validate(range(min = 1, max = 100, message = "Limit must be between 1 and 100"))]
    pub limit: Option<i32>,
    #[validate(range(min = 0, message = "Offset must be non-negative"))]
    pub offset: Option<i32>,
    pub sort: Option<String>, // "confidence_desc", "confidence_asc", "created_desc", "created_asc"
}

impl Default for DocumentedMatchQueryParams {
    fn default() -> Self {
        Self {
            user_id: None,
            post_id: None,
            status: None,
            confidence_min: None,
            confidence_max: None,
            limit: Some(20),
            offset: Some(0),
            sort: Some("confidence_desc".to_string()),
        }
    }
}

/// Error response exactly as documented
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentedErrorResponse {
    pub error: ErrorDetailResponse,
}

/// Error details as documented
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorDetailResponse {
    pub code: String,
    pub message: String,
    pub details: Option<serde_json::Value>,
    pub timestamp: DateTime<Utc>,
}

impl DocumentedErrorResponse {
    pub fn new(code: String, message: String) -> Self {
        Self {
            error: ErrorDetailResponse {
                code,
                message,
                details: None,
                timestamp: Utc::now(),
            },
        }
    }

    pub fn with_details(code: String, message: String, details: serde_json::Value) -> Self {
        Self {
            error: ErrorDetailResponse {
                code,
                message,
                details: Some(details),
                timestamp: Utc::now(),
            },
        }
    }

    pub fn match_not_found(match_id: Uuid) -> Self {
        Self::new(
            "MATCH_NOT_FOUND".to_string(),
            format!("Match with ID {} not found", match_id),
        )
    }

    pub fn validation_error(message: String) -> Self {
        Self::new("INVALID_REQUEST".to_string(), message)
    }

    pub fn internal_error() -> Self {
        Self::new(
            "INTERNAL_ERROR".to_string(),
            "Unexpected server error".to_string(),
        )
    }
}

/// Stats query parameters as documented
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct DocumentedStatsQueryParams {
    pub start_date: Option<DateTime<Utc>>,
    pub end_date: Option<DateTime<Utc>>,
    pub user_id: Option<String>,
}

/// Utility function to convert domain match quality to string
pub fn match_quality_to_string(confidence: f64) -> String {
    if confidence >= 0.85 {
        "High".to_string()
    } else if confidence >= 0.70 {
        "Medium".to_string()
    } else {
        "Low".to_string()
    }
}

/// Convert rejection reason enum to string as documented
pub fn rejection_reason_to_string(reason: &str) -> String {
    match reason {
        "wrong_item" => "wrong_item".to_string(),
        "wrong_location" => "wrong_location".to_string(),
        "wrong_time" => "wrong_time".to_string(),
        "already_found" => "already_found".to_string(),
        _ => "other".to_string(),
    }
}

/// Parse contact method from string
pub fn parse_contact_method(method: &str) -> Result<crate::domain::services::ContactMethod, String> {
    match method {
        "phone" => Ok(crate::domain::services::ContactMethod::Phone),
        "email" => Ok(crate::domain::services::ContactMethod::Email),
        "in_app_messaging" => Ok(crate::domain::services::ContactMethod::InAppMessaging),
        _ => Err(format!("Invalid contact method: {}", method)),
    }
}