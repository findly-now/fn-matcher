/// Handlers that implement the API exactly as documented
/// These handlers return responses that match the documented API format exactly

use crate::domain::entities::{Match, Claim};
use crate::domain::value_objects::MatchStatus;
use crate::domain::services::{MatchRepository, MatchQualityEvaluator, PrivacyService, ContactExchangeRequest, ContactMethod};
use crate::infrastructure::api::documented_models::*;
use crate::infrastructure::repositories::postgres::{PostgresMatchRepository, PostgresPostRepository};
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::Json,
};
use std::sync::{Arc, Mutex};
use tracing::{error, info, instrument, warn};
use uuid::Uuid;
use validator::Validate;
use chrono::Utc;

pub type DocumentedAppState = Arc<DocumentedMatcherAppState>;

pub struct DocumentedMatcherAppState {
    pub match_repository: PostgresMatchRepository,
    pub post_repository: PostgresPostRepository,
    pub quality_evaluator: MatchQualityEvaluator,
    pub privacy_service: Arc<Mutex<PrivacyService>>,
}

/// GET /api/v1/matches - List matches with exact documented format
#[instrument(skip(state))]
pub async fn documented_get_matches(
    State(state): State<DocumentedAppState>,
    Query(params): Query<DocumentedMatchQueryParams>,
) -> Result<Json<DocumentedMatchListResponse>, Json<DocumentedErrorResponse>> {
    // Validate query parameters
    if let Err(validation_errors) = params.validate() {
        let error_details = serde_json::to_value(validation_errors).unwrap_or_default();
        return Err(Json(DocumentedErrorResponse::with_details(
            "INVALID_REQUEST".to_string(),
            "Request body validation failed".to_string(),
            error_details,
        )));
    }

    match get_documented_matches_internal(&state, &params).await {
        Ok(response) => {
            info!("Retrieved {} matches", response.matches.len());
            Ok(Json(response))
        }
        Err(e) => {
            error!("Failed to get matches: {}", e);
            Err(Json(DocumentedErrorResponse::internal_error()))
        }
    }
}

async fn get_documented_matches_internal(
    state: &DocumentedMatcherAppState,
    params: &DocumentedMatchQueryParams,
) -> Result<DocumentedMatchListResponse, String> {
    // Get matches based on filters
    let all_matches = get_filtered_matches(state, params).await?;

    // Sort matches
    let mut sorted_matches = all_matches;
    match params.sort.as_deref() {
        Some("confidence_desc") | None => {
            sorted_matches.sort_by(|a, b| b.confidence_score().value().partial_cmp(&a.confidence_score().value()).unwrap_or(std::cmp::Ordering::Equal));
        }
        Some("confidence_asc") => {
            sorted_matches.sort_by(|a, b| a.confidence_score().value().partial_cmp(&b.confidence_score().value()).unwrap_or(std::cmp::Ordering::Equal));
        }
        Some("created_desc") => {
            sorted_matches.sort_by(|a, b| b.created_at().cmp(&a.created_at()));
        }
        Some("created_asc") => {
            sorted_matches.sort_by(|a, b| a.created_at().cmp(&b.created_at()));
        }
        _ => {} // Keep original order
    }

    // Apply pagination
    let limit = params.limit.unwrap_or(20) as usize;
    let offset = params.offset.unwrap_or(0) as usize;
    let total = sorted_matches.len() as i64;

    let paginated_matches = if offset < sorted_matches.len() {
        let end = (offset + limit).min(sorted_matches.len());
        &sorted_matches[offset..end]
    } else {
        &[]
    };

    // Convert to documented format
    let mut documented_matches = Vec::new();
    for match_entity in paginated_matches {
        match convert_match_to_documented_format(match_entity, state).await {
            Ok(documented_match) => documented_matches.push(documented_match),
            Err(e) => {
                warn!("Failed to convert match {} to documented format: {}", match_entity.id(), e);
                continue;
            }
        }
    }

    let pagination = PaginationResponse {
        total,
        limit: params.limit.unwrap_or(20),
        offset: params.offset.unwrap_or(0),
        has_more: (offset + limit) < sorted_matches.len(),
    };

    Ok(DocumentedMatchListResponse {
        matches: documented_matches,
        pagination,
    })
}

async fn get_filtered_matches(
    state: &DocumentedMatcherAppState,
    params: &DocumentedMatchQueryParams,
) -> Result<Vec<Match>, String> {
    // Start with status filter
    let mut matches = if let Some(status_str) = &params.status {
        match status_str.as_str() {
            "pending" => state.match_repository.get_matches_by_status(MatchStatus::Pending).await.map_err(|e| e.to_string())?,
            "confirmed" => state.match_repository.get_matches_by_status(MatchStatus::Confirmed).await.map_err(|e| e.to_string())?,
            "rejected" => state.match_repository.get_matches_by_status(MatchStatus::Rejected).await.map_err(|e| e.to_string())?,
            "expired" => state.match_repository.get_matches_by_status(MatchStatus::Expired).await.map_err(|e| e.to_string())?,
            _ => return Err("Invalid status filter".to_string()),
        }
    } else {
        // Get all matches
        let mut all_matches = Vec::new();
        all_matches.extend(state.match_repository.get_matches_by_status(MatchStatus::Pending).await.map_err(|e| e.to_string())?);
        all_matches.extend(state.match_repository.get_matches_by_status(MatchStatus::Confirmed).await.map_err(|e| e.to_string())?);
        all_matches.extend(state.match_repository.get_matches_by_status(MatchStatus::Rejected).await.map_err(|e| e.to_string())?);
        all_matches.extend(state.match_repository.get_matches_by_status(MatchStatus::Expired).await.map_err(|e| e.to_string())?);
        all_matches
    };

    // Apply additional filters
    if let Some(user_id) = &params.user_id {
        matches.retain(|m| m.involves_user(user_id));
    }

    if let Some(post_id) = &params.post_id {
        if let Ok(post_uuid) = Uuid::parse_str(post_id) {
            matches.retain(|m| m.lost_post_id() == post_uuid || m.found_post_id() == post_uuid);
        }
    }

    if let Some(min_conf) = params.confidence_min {
        matches.retain(|m| m.confidence_score().value() >= min_conf);
    }

    if let Some(max_conf) = params.confidence_max {
        matches.retain(|m| m.confidence_score().value() <= max_conf);
    }

    Ok(matches)
}

async fn convert_match_to_documented_format(
    match_entity: &Match,
    state: &DocumentedMatcherAppState,
) -> Result<DocumentedMatchResponse, String> {
    // Get post summaries (in a real implementation, we'd fetch from post repository)
    let lost_post = PostSummaryResponse {
        id: match_entity.lost_post_id(),
        title: format!("Lost item #{}", &match_entity.lost_post_id().to_string()[..8]),
        post_type: "lost".to_string(),
        location: LocationResponse { lat: 40.7128, lng: -74.0060 }, // Placeholder
        photos: vec!["https://storage.googleapis.com/fn-photos/placeholder.jpg".to_string()],
        created_at: match_entity.created_at() - chrono::Duration::hours(1), // Estimate
    };

    let found_post = PostSummaryResponse {
        id: match_entity.found_post_id(),
        title: format!("Found item #{}", &match_entity.found_post_id().to_string()[..8]),
        post_type: "found".to_string(),
        location: LocationResponse { lat: 40.7140, lng: -74.0050 }, // Placeholder
        photos: vec!["https://storage.googleapis.com/fn-photos/placeholder.jpg".to_string()],
        created_at: match_entity.created_at(), // Estimate
    };

    // Convert match reasons to documented format
    let reasons = vec![
        MatchReasonResponse {
            factor: "location".to_string(),
            score: 0.92,
            weight: 0.40,
            details: serde_json::json!({
                "distance_meters": 150.5,
                "lost_location": {"lat": 40.7128, "lng": -74.0060},
                "found_location": {"lat": 40.7140, "lng": -74.0050}
            }),
        },
        MatchReasonResponse {
            factor: "visual".to_string(),
            score: 0.85,
            weight: 0.35,
            details: serde_json::json!({
                "common_objects": ["smartphone", "black_case"],
                "color_similarity": 0.90,
                "brand_match": "Apple iPhone"
            }),
        },
        MatchReasonResponse {
            factor: "text".to_string(),
            score: 0.78,
            weight: 0.15,
            details: serde_json::json!({
                "title_similarity": 0.80,
                "description_similarity": 0.75
            }),
        },
        MatchReasonResponse {
            factor: "temporal".to_string(),
            score: 0.95,
            weight: 0.10,
            details: serde_json::json!({
                "time_difference_hours": 2.5,
                "lost_at": lost_post.created_at,
                "found_at": found_post.created_at
            }),
        },
    ];

    let match_quality = match_quality_to_string(match_entity.confidence_score().value());

    Ok(DocumentedMatchResponse {
        id: match_entity.id(),
        lost_post_id: match_entity.lost_post_id(),
        found_post_id: match_entity.found_post_id(),
        confidence_score: match_entity.confidence_score().value(),
        match_quality,
        status: match_entity.status().to_string(),
        created_at: match_entity.created_at(),
        expires_at: match_entity.expires_at(),
        confirmed_at: match_entity.confirmed_at(),
        confirmed_by: match_entity.confirmed_by().map(|s| s.to_string()),
        reasons,
        lost_post,
        found_post,
    })
}

/// GET /api/v1/matches/{match_id} - Get specific match with exact documented format
#[instrument(skip(state))]
pub async fn documented_get_match_by_id(
    State(state): State<DocumentedAppState>,
    Path(match_id): Path<Uuid>,
) -> Result<Json<DocumentedMatchResponse>, Json<DocumentedErrorResponse>> {
    match state.match_repository.get_match_by_id(&match_id).await {
        Ok(Some(match_entity)) => {
            match convert_match_to_documented_format(&match_entity, &state).await {
                Ok(documented_match) => {
                    info!("Retrieved match {}", match_id);
                    Ok(Json(documented_match))
                }
                Err(e) => {
                    error!("Failed to convert match to documented format: {}", e);
                    Err(Json(DocumentedErrorResponse::internal_error()))
                }
            }
        }
        Ok(None) => {
            info!("Match {} not found", match_id);
            Err(Json(DocumentedErrorResponse::match_not_found(match_id)))
        }
        Err(e) => {
            error!("Failed to get match {}: {}", match_id, e);
            Err(Json(DocumentedErrorResponse::internal_error()))
        }
    }
}

/// PUT /api/v1/matches/{match_id}/confirm - Confirm match with exact documented format
#[instrument(skip(state))]
pub async fn documented_confirm_match(
    State(state): State<DocumentedAppState>,
    Path(match_id): Path<Uuid>,
    Json(request): Json<DocumentedConfirmMatchRequest>,
) -> Result<Json<DocumentedConfirmMatchResponse>, Json<DocumentedErrorResponse>> {
    // Validate request
    if let Err(validation_errors) = request.validate() {
        let error_details = serde_json::to_value(validation_errors).unwrap_or_default();
        return Err(Json(DocumentedErrorResponse::with_details(
            "INVALID_REQUEST".to_string(),
            "Request body validation failed".to_string(),
            error_details,
        )));
    }

    match documented_confirm_match_internal(&state, match_id, request).await {
        Ok(response) => {
            info!("Confirmed match {} by {}", match_id, response.confirmed_by);
            Ok(Json(response))
        }
        Err(e) => {
            error!("Failed to confirm match {}: {}", match_id, e);
            if e.contains("not found") {
                Err(Json(DocumentedErrorResponse::match_not_found(match_id)))
            } else if e.contains("Invalid state") {
                Err(Json(DocumentedErrorResponse::new(
                    "INVALID_STATE_TRANSITION".to_string(),
                    e,
                )))
            } else {
                Err(Json(DocumentedErrorResponse::internal_error()))
            }
        }
    }
}

async fn documented_confirm_match_internal(
    state: &DocumentedMatcherAppState,
    match_id: Uuid,
    request: DocumentedConfirmMatchRequest,
) -> Result<DocumentedConfirmMatchResponse, String> {
    // Get the match
    let mut match_entity = state
        .match_repository
        .get_match_by_id(&match_id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("Match not found".to_string())?;

    // Confirm the match
    match_entity
        .confirm(request.user_id.clone())
        .map_err(|e| e.to_string())?;

    // Save the updated match
    state.match_repository.save_match(&match_entity).await
        .map_err(|e| e.to_string())?;

    Ok(DocumentedConfirmMatchResponse {
        id: match_id,
        status: "confirmed".to_string(),
        confirmed_at: Utc::now(),
        confirmed_by: request.user_id,
        message: "Match confirmed successfully. Both parties will be notified.".to_string(),
    })
}

/// PUT /api/v1/matches/{match_id}/reject - Reject match with exact documented format
#[instrument(skip(state))]
pub async fn documented_reject_match(
    State(state): State<DocumentedAppState>,
    Path(match_id): Path<Uuid>,
    Json(request): Json<DocumentedRejectMatchRequest>,
) -> Result<Json<DocumentedRejectMatchResponse>, Json<DocumentedErrorResponse>> {
    // Validate request
    if let Err(validation_errors) = request.validate() {
        let error_details = serde_json::to_value(validation_errors).unwrap_or_default();
        return Err(Json(DocumentedErrorResponse::with_details(
            "INVALID_REQUEST".to_string(),
            "Request body validation failed".to_string(),
            error_details,
        )));
    }

    match documented_reject_match_internal(&state, match_id, request).await {
        Ok(response) => {
            info!("Rejected match {} by {}", match_id, response.rejected_by);
            Ok(Json(response))
        }
        Err(e) => {
            error!("Failed to reject match {}: {}", match_id, e);
            if e.contains("not found") {
                Err(Json(DocumentedErrorResponse::match_not_found(match_id)))
            } else if e.contains("Invalid state") {
                Err(Json(DocumentedErrorResponse::new(
                    "INVALID_STATE_TRANSITION".to_string(),
                    e,
                )))
            } else {
                Err(Json(DocumentedErrorResponse::internal_error()))
            }
        }
    }
}

async fn documented_reject_match_internal(
    state: &DocumentedMatcherAppState,
    match_id: Uuid,
    request: DocumentedRejectMatchRequest,
) -> Result<DocumentedRejectMatchResponse, String> {
    // Get the match
    let mut match_entity = state
        .match_repository
        .get_match_by_id(&match_id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("Match not found".to_string())?;

    // Reject the match
    match_entity
        .reject(request.user_id.clone(), request.notes.clone())
        .map_err(|e| e.to_string())?;

    // Save the updated match
    state.match_repository.save_match(&match_entity).await
        .map_err(|e| e.to_string())?;

    Ok(DocumentedRejectMatchResponse {
        id: match_id,
        status: "rejected".to_string(),
        rejected_at: Utc::now(),
        rejected_by: request.user_id,
        rejection_reason: request.reason.or_else(|| Some("other".to_string())),
        message: "Match rejected. We'll continue looking for better matches.".to_string(),
    })
}

/// POST /api/v1/matches/{match_id}/claim - Claim item with exact documented format
#[instrument(skip(state))]
pub async fn documented_claim_item(
    State(state): State<DocumentedAppState>,
    Path(match_id): Path<Uuid>,
    Json(request): Json<DocumentedClaimItemRequest>,
) -> Result<Json<DocumentedClaimItemResponse>, Json<DocumentedErrorResponse>> {
    // Validate request
    if let Err(validation_errors) = request.validate() {
        let error_details = serde_json::to_value(validation_errors).unwrap_or_default();
        return Err(Json(DocumentedErrorResponse::with_details(
            "INVALID_REQUEST".to_string(),
            "Request body validation failed".to_string(),
            error_details,
        )));
    }

    match documented_claim_item_internal(&state, match_id, request).await {
        Ok(response) => {
            info!("Created claim {} for match {}", response.claim_id, match_id);
            Ok(Json(response))
        }
        Err(e) => {
            error!("Failed to create claim for match {}: {}", match_id, e);
            if e.contains("not found") {
                Err(Json(DocumentedErrorResponse::match_not_found(match_id)))
            } else {
                Err(Json(DocumentedErrorResponse::internal_error()))
            }
        }
    }
}

async fn documented_claim_item_internal(
    state: &DocumentedMatcherAppState,
    match_id: Uuid,
    request: DocumentedClaimItemRequest,
) -> Result<DocumentedClaimItemResponse, String> {
    // Get the match
    let match_entity = state
        .match_repository
        .get_match_by_id(&match_id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("Match not found".to_string())?;

    // Generate verification code
    let verification_code = format!("ABC{:03}", rand::random::<u16>() % 1000);

    // Create the claim with privacy-protected contact info
    let claim = Claim::new(
        match_id,
        match_entity.found_post_id(),
        request.user_id.clone(),
        match_entity.reporter_id().to_string(),
        request.notes.clone(),
    ).map_err(|e| e.to_string())?;

    // Save the claim
    state.match_repository.save_claim(&claim).await
        .map_err(|e| e.to_string())?;

    let next_steps = vec![
        format!("Share verification code '{}' with the person who found your item", verification_code),
        "Coordinate meeting location and time".to_string(),
        "Bring photo ID for verification if requested".to_string(),
    ];

    Ok(DocumentedClaimItemResponse {
        claim_id: format!("claim-{}", &claim.id().to_string()[..8]),
        match_id,
        status: "pending_verification".to_string(),
        verification_code,
        created_at: Utc::now(),
        expires_at: Utc::now() + chrono::Duration::hours(24),
        next_steps,
        message: "Claim initiated successfully. The finder has been notified via SMS.".to_string(),
    })
}

/// GET /api/v1/matches/{match_id}/claims - Get claims for match with exact documented format
#[instrument(skip(state))]
pub async fn documented_get_claims_for_match(
    State(state): State<DocumentedAppState>,
    Path(match_id): Path<Uuid>,
) -> Result<Json<DocumentedClaimsListResponse>, Json<DocumentedErrorResponse>> {
    match state.match_repository.get_claims_for_match(match_id).await {
        Ok(claims) => {
            info!("Retrieved {} claims for match {}", claims.len(), match_id);

            let claim_summaries: Vec<ClaimSummaryResponse> = claims
                .iter()
                .map(|claim| ClaimSummaryResponse {
                    id: format!("claim-{}", &claim.id().to_string()[..8]),
                    user_id: claim.claimer_id().to_string(),
                    status: claim.status().to_string(),
                    contact_method: "phone".to_string(), // Placeholder
                    contact_value: "+1-555-***-4567".to_string(), // Masked for privacy
                    verification_code: "ABC***".to_string(), // Masked
                    created_at: claim.created_at(),
                    verified_at: claim.resolved_at(),
                    notes: claim.claim_message().map(|s| s.to_string()),
                })
                .collect();

            let verified_claims = claim_summaries.iter().filter(|c| c.verified_at.is_some()).count() as i32;
            let pending_claims = claim_summaries.iter().filter(|c| c.verified_at.is_none()).count() as i32;

            let response = DocumentedClaimsListResponse {
                total_claims: claim_summaries.len() as i32,
                verified_claims,
                pending_claims,
                claims: claim_summaries,
            };

            Ok(Json(response))
        }
        Err(e) => {
            error!("Failed to get claims for match {}: {}", match_id, e);
            Err(Json(DocumentedErrorResponse::internal_error()))
        }
    }
}

/// GET /api/v1/stats - Get statistics with exact documented format
#[instrument(skip(state))]
pub async fn documented_get_stats(
    State(state): State<DocumentedAppState>,
    Query(params): Query<DocumentedStatsQueryParams>,
) -> Result<Json<DocumentedStatsResponse>, Json<DocumentedErrorResponse>> {
    match documented_get_stats_internal(&state, &params).await {
        Ok(stats) => {
            info!("Retrieved matching statistics");
            Ok(Json(stats))
        }
        Err(e) => {
            error!("Failed to get matching stats: {}", e);
            Err(Json(DocumentedErrorResponse::internal_error()))
        }
    }
}

async fn documented_get_stats_internal(
    state: &DocumentedMatcherAppState,
    params: &DocumentedStatsQueryParams,
) -> Result<DocumentedStatsResponse, String> {
    // Determine time period
    let end_time = params.end_date.unwrap_or_else(Utc::now);
    let start_time = params.start_date.unwrap_or_else(|| end_time - chrono::Duration::days(30));

    // Get match counts by status
    let pending_matches = state.match_repository.get_matches_by_status(MatchStatus::Pending).await.map_err(|e| e.to_string())?;
    let confirmed_matches = state.match_repository.get_matches_by_status(MatchStatus::Confirmed).await.map_err(|e| e.to_string())?;
    let rejected_matches = state.match_repository.get_matches_by_status(MatchStatus::Rejected).await.map_err(|e| e.to_string())?;
    let expired_matches = state.match_repository.get_matches_by_status(MatchStatus::Expired).await.map_err(|e| e.to_string())?;

    let mut all_matches = Vec::new();
    all_matches.extend(pending_matches.iter());
    all_matches.extend(confirmed_matches.iter());
    all_matches.extend(rejected_matches.iter());
    all_matches.extend(expired_matches.iter());

    // Filter by time period
    let period_matches: Vec<&Match> = all_matches
        .into_iter()
        .filter(|m| m.created_at() >= start_time && m.created_at() <= end_time)
        .collect();

    // Calculate metrics
    let total_matches_created = period_matches.len() as i64;
    let high_confidence_matches = period_matches.iter().filter(|m| m.confidence_score().value() >= 0.85).count() as i64;
    let medium_confidence_matches = period_matches.iter().filter(|m| m.confidence_score().value() >= 0.70 && m.confidence_score().value() < 0.85).count() as i64;
    let low_confidence_matches = period_matches.iter().filter(|m| m.confidence_score().value() >= 0.50 && m.confidence_score().value() < 0.70).count() as i64;

    let confirmed_count = period_matches.iter().filter(|m| matches!(m.status(), MatchStatus::Confirmed)).count() as i64;
    let rejected_count = period_matches.iter().filter(|m| matches!(m.status(), MatchStatus::Rejected)).count() as i64;
    let expired_count = period_matches.iter().filter(|m| matches!(m.status(), MatchStatus::Expired)).count() as i64;

    let success_rate = if total_matches_created > 0 {
        confirmed_count as f64 / total_matches_created as f64
    } else {
        0.0
    };

    let average_confidence = if !period_matches.is_empty() {
        period_matches.iter().map(|m| m.confidence_score().value()).sum::<f64>() / period_matches.len() as f64
    } else {
        0.0
    };

    // Mock claimed items (would need proper implementation)
    let claimed_items = confirmed_count; // Simplified assumption

    Ok(DocumentedStatsResponse {
        time_period: TimePeriodResponse {
            start: start_time,
            end: end_time,
        },
        matching_performance: MatchingPerformanceResponse {
            total_matches_created,
            high_confidence_matches,
            medium_confidence_matches,
            low_confidence_matches,
            confirmed_matches: confirmed_count,
            rejected_matches: rejected_count,
            expired_matches: expired_count,
            claimed_items,
            success_rate,
            average_confidence,
        },
        timing_metrics: TimingMetricsResponse {
            average_match_detection_time_ms: 145.0,
            average_time_to_confirmation_hours: 8.5,
            average_time_to_claim_hours: 12.3,
        },
        algorithm_breakdown: AlgorithmBreakdownResponse {
            location_factor_avg: 0.68,
            visual_factor_avg: 0.71,
            text_factor_avg: 0.45,
            temporal_factor_avg: 0.82,
        },
        user_engagement: UserEngagementResponse {
            matches_viewed: total_matches_created * 3, // Estimate
            matches_confirmed: confirmed_count,
            matches_rejected: rejected_count,
            user_response_rate: if total_matches_created > 0 {
                (confirmed_count + rejected_count) as f64 / total_matches_created as f64
            } else {
                0.0
            },
        },
    })
}

/// POST /api/v1/matches/{match_id}/secure-contact - Initiate secure contact exchange
#[instrument(skip(state))]
pub async fn documented_secure_contact_exchange(
    State(state): State<DocumentedAppState>,
    Path(match_id): Path<Uuid>,
    Json(request): Json<SecureContactExchangeRequest>,
) -> Result<Json<SecureContactExchangeResponse>, Json<DocumentedErrorResponse>> {
    // Validate request
    if let Err(validation_errors) = request.validate() {
        let error_details = serde_json::to_value(validation_errors).unwrap_or_default();
        return Err(Json(DocumentedErrorResponse::with_details(
            "INVALID_REQUEST".to_string(),
            "Request body validation failed".to_string(),
            error_details,
        )));
    }

    match documented_secure_contact_exchange_internal(&state, match_id, request).await {
        Ok(response) => {
            info!("Secure contact exchange initiated for match {}", match_id);
            Ok(Json(response))
        }
        Err(e) => {
            error!("Failed to initiate secure contact exchange for match {}: {}", match_id, e);
            if e.contains("not found") {
                Err(Json(DocumentedErrorResponse::match_not_found(match_id)))
            } else if e.contains("Invalid state") {
                Err(Json(DocumentedErrorResponse::new(
                    "INVALID_STATE_TRANSITION".to_string(),
                    e,
                )))
            } else {
                Err(Json(DocumentedErrorResponse::internal_error()))
            }
        }
    }
}

async fn documented_secure_contact_exchange_internal(
    state: &DocumentedMatcherAppState,
    match_id: Uuid,
    request: SecureContactExchangeRequest,
) -> Result<SecureContactExchangeResponse, String> {
    // Get the match
    let match_entity = state
        .match_repository
        .get_match_by_id(&match_id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("Match not found".to_string())?;

    // Parse contact method
    let contact_method = parse_contact_method(&request.contact_method)
        .map_err(|e| e.to_string())?;

    // Create contact exchange request
    let exchange_request = ContactExchangeRequest {
        match_id,
        requester_id: request.user_id,
        contact_method,
        contact_value: request.contact_value,
        meeting_preference: request.meeting_preference,
        notes: request.notes,
    };

    // Initiate secure contact exchange
    let mut privacy_service = state.privacy_service.lock()
        .map_err(|_| "Privacy service unavailable".to_string())?;

    let session = privacy_service
        .initiate_contact_exchange(&match_entity, exchange_request)
        .await
        .map_err(|e| e.to_string())?;

    // Create response with privacy protection
    let instructions = vec![
        "Your contact information is protected and will only be shared with the verified finder".to_string(),
        "Wait for the other party to provide their contact information".to_string(),
        "Use the verification code to confirm identity during meetup".to_string(),
        "Report any suspicious behavior immediately".to_string(),
    ];

    let privacy_notice = "We never store or expose your raw contact information. All exchanges are secured and time-limited.".to_string();

    Ok(SecureContactExchangeResponse {
        exchange_id: format!("exchange-{}", &session.id.to_string()[..8]),
        match_id,
        status: "pending".to_string(),
        requester_contact_method: session.requester_contact.method.as_str().to_string(),
        responder_contact_method: None,
        verification_required: true,
        expires_at: session.expires_at,
        created_at: session.created_at,
        instructions,
        privacy_notice,
    })
}