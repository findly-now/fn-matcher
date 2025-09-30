use crate::domain::entities::{Match, Claim};
use crate::domain::value_objects::MatchStatus;
use crate::domain::services::MatchRepository;
use crate::infrastructure::api::models::*;
use crate::infrastructure::repositories::postgres::{PostgresMatchRepository, PostgresPostRepository};
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::Json,
};
use std::sync::Arc;
use tracing::{error, info, instrument};
use uuid::Uuid;
use validator::Validate;

pub type AppState = Arc<MatcherAppState>;

pub struct MatcherAppState {
    pub match_repository: PostgresMatchRepository,
    pub post_repository: PostgresPostRepository,
}

#[instrument(skip(state))]
pub async fn get_matches(
    State(state): State<AppState>,
    Query(params): Query<MatchQueryParams>,
) -> Result<Json<ApiResponse<MatchListResponse>>, StatusCode> {
    // Validate query parameters
    if let Err(validation_errors) = params.validate() {
        let error_details = serde_json::to_value(validation_errors).unwrap_or_default();
        return Ok(Json(ApiResponse::error(format!(
            "Validation failed: {}",
            error_details
        ))));
    }

    let page = params.page.unwrap_or(1);
    let page_size = params.page_size.unwrap_or(20);

    match get_matches_internal(&state, &params).await {
        Ok(response) => {
            info!("Retrieved {} matches for page {}", response.matches.len(), page);
            Ok(Json(ApiResponse::success(response)))
        }
        Err(e) => {
            error!("Failed to get matches: {}", e);
            Err(StatusCode::INTERNAL_SERVER_ERROR)
        }
    }
}

async fn get_matches_internal(
    state: &MatcherAppState,
    params: &MatchQueryParams,
) -> Result<MatchListResponse, String> {
    // For simplicity, we'll get all matches and filter in memory
    // In a real implementation, you'd want to push filtering to the database
    let all_matches = if let Some(status_str) = &params.status {
        match status_str.as_str() {
            "pending" => state.match_repository.get_matches_by_status(MatchStatus::Pending).await.map_err(|e| e.to_string())?,
            "confirmed" => state.match_repository.get_matches_by_status(MatchStatus::Confirmed).await.map_err(|e| e.to_string())?,
            "rejected" => state.match_repository.get_matches_by_status(MatchStatus::Rejected).await.map_err(|e| e.to_string())?,
            "expired" => state.match_repository.get_matches_by_status(MatchStatus::Expired).await.map_err(|e| e.to_string())?,
            "claimed" => state.match_repository.get_matches_by_status(MatchStatus::Claimed).await.map_err(|e| e.to_string())?,
            _ => return Err("Invalid status filter".to_string()),
        }
    } else {
        // Get all matches - would need a separate method in real implementation
        let mut matches = Vec::new();
        matches.extend(state.match_repository.get_matches_by_status(MatchStatus::Pending).await.map_err(|e| e.to_string())?);
        matches.extend(state.match_repository.get_matches_by_status(MatchStatus::Confirmed).await.map_err(|e| e.to_string())?);
        matches.extend(state.match_repository.get_matches_by_status(MatchStatus::Rejected).await.map_err(|e| e.to_string())?);
        matches.extend(state.match_repository.get_matches_by_status(MatchStatus::Expired).await.map_err(|e| e.to_string())?);
        matches.extend(state.match_repository.get_matches_by_status(MatchStatus::Claimed).await.map_err(|e| e.to_string())?);
        matches
    };

    // Apply additional filters
    let filtered_matches: Vec<Match> = all_matches
        .into_iter()
        .filter(|m| {
            if let Some(min_conf) = params.min_confidence {
                if m.confidence_score().value() < min_conf {
                    return false;
                }
            }
            if let Some(max_conf) = params.max_confidence {
                if m.confidence_score().value() > max_conf {
                    return false;
                }
            }
            if let Some(user_id) = &params.user_id {
                if !m.involves_user(user_id) {
                    return false;
                }
            }
            true
        })
        .collect();

    // Pagination
    let page = params.page.unwrap_or(1);
    let page_size = params.page_size.unwrap_or(20) as usize;
    let total_count = filtered_matches.len();
    let start_idx = ((page - 1) as usize * page_size).min(total_count);
    let end_idx = (start_idx + page_size).min(total_count);

    let page_matches = &filtered_matches[start_idx..end_idx];
    let match_summaries: Vec<MatchSummary> = page_matches.iter().map(MatchSummary::from).collect();

    Ok(MatchListResponse {
        matches: match_summaries,
        total_count,
        page,
        page_size: page_size as u32,
        has_more: end_idx < total_count,
    })
}

#[instrument(skip(state))]
pub async fn get_match_by_id(
    State(state): State<AppState>,
    Path(match_id): Path<Uuid>,
) -> Result<Json<ApiResponse<MatchResponse>>, StatusCode> {
    match state.match_repository.get_match_by_id(&match_id).await {
        Ok(Some(match_entity)) => {
            info!("Retrieved match {}", match_id);
            Ok(Json(ApiResponse::success(MatchResponse::from(&match_entity))))
        }
        Ok(None) => {
            info!("Match {} not found", match_id);
            Ok(Json(ApiResponse::error("Match not found".to_string())))
        }
        Err(e) => {
            error!("Failed to get match {}: {}", match_id, e);
            Err(StatusCode::INTERNAL_SERVER_ERROR)
        }
    }
}

#[instrument(skip(state))]
pub async fn confirm_match(
    State(state): State<AppState>,
    Path(match_id): Path<Uuid>,
    Json(request): Json<ConfirmMatchRequest>,
) -> Result<Json<ApiResponse<MatchResponse>>, StatusCode> {
    // Validate request
    if let Err(validation_errors) = request.validate() {
        let error_details = serde_json::to_value(validation_errors).unwrap_or_default();
        return Ok(Json(ApiResponse::error(format!(
            "Validation failed: {}",
            error_details
        ))));
    }

    match confirm_match_internal(&state, match_id, request).await {
        Ok(match_entity) => {
            info!("Confirmed match {} by {}", match_id, match_entity.reporter_id());
            Ok(Json(ApiResponse::success(MatchResponse::from(&match_entity))))
        }
        Err(e) => {
            error!("Failed to confirm match {}: {}", match_id, e);
            if e.contains("not found") {
                Ok(Json(ApiResponse::error(e)))
            } else {
                Err(StatusCode::INTERNAL_SERVER_ERROR)
            }
        }
    }
}

async fn confirm_match_internal(
    state: &MatcherAppState,
    match_id: Uuid,
    request: ConfirmMatchRequest,
) -> Result<Match, String> {
    // Get the match
    let mut match_entity = state
        .match_repository
        .get_match_by_id(&match_id)
        .await.map_err(|e| e.to_string())?
        .ok_or("Match not found".to_string())?;

    // Confirm the match
    match_entity
        .confirm(request.confirmed_by)
        .map_err(|e| e.to_string())?;

    // Save the updated match
    state.match_repository.save_match(&match_entity).await.map_err(|e| e.to_string())?;

    Ok(match_entity)
}

#[instrument(skip(state))]
pub async fn reject_match(
    State(state): State<AppState>,
    Path(match_id): Path<Uuid>,
    Json(request): Json<RejectMatchRequest>,
) -> Result<Json<ApiResponse<MatchResponse>>, StatusCode> {
    // Validate request
    if let Err(validation_errors) = request.validate() {
        let error_details = serde_json::to_value(validation_errors).unwrap_or_default();
        return Ok(Json(ApiResponse::error(format!(
            "Validation failed: {}",
            error_details
        ))));
    }

    match reject_match_internal(&state, match_id, request).await {
        Ok(match_entity) => {
            info!("Rejected match {} by {}", match_id, match_entity.reporter_id());
            Ok(Json(ApiResponse::success(MatchResponse::from(&match_entity))))
        }
        Err(e) => {
            error!("Failed to reject match {}: {}", match_id, e);
            if e.contains("not found") {
                Ok(Json(ApiResponse::error(e)))
            } else {
                Err(StatusCode::INTERNAL_SERVER_ERROR)
            }
        }
    }
}

async fn reject_match_internal(
    state: &MatcherAppState,
    match_id: Uuid,
    request: RejectMatchRequest,
) -> Result<Match, String> {
    // Get the match
    let mut match_entity = state
        .match_repository
        .get_match_by_id(&match_id)
        .await.map_err(|e| e.to_string())?
        .ok_or("Match not found".to_string())?;

    // Reject the match
    match_entity
        .reject(request.rejected_by, request.reason)
        .map_err(|e| e.to_string())?;

    // Save the updated match
    state.match_repository.save_match(&match_entity).await.map_err(|e| e.to_string())?;

    Ok(match_entity)
}

#[instrument(skip(state))]
pub async fn claim_match(
    State(state): State<AppState>,
    Path(match_id): Path<Uuid>,
    Json(request): Json<ClaimRequest>,
) -> Result<Json<ApiResponse<ClaimResponse>>, StatusCode> {
    // Validate request
    if let Err(validation_errors) = request.validate() {
        let error_details = serde_json::to_value(validation_errors).unwrap_or_default();
        return Ok(Json(ApiResponse::error(format!(
            "Validation failed: {}",
            error_details
        ))));
    }

    match claim_match_internal(&state, match_id, request).await {
        Ok(claim) => {
            info!("Created claim {} for match {}", claim.id(), match_id);
            Ok(Json(ApiResponse::success(ClaimResponse::from(&claim))))
        }
        Err(e) => {
            error!("Failed to create claim for match {}: {}", match_id, e);
            if e.contains("not found") {
                Ok(Json(ApiResponse::error(e)))
            } else {
                Err(StatusCode::INTERNAL_SERVER_ERROR)
            }
        }
    }
}

async fn claim_match_internal(
    state: &MatcherAppState,
    match_id: Uuid,
    request: ClaimRequest,
) -> Result<Claim, String> {
    // Get the match
    let match_entity = state
        .match_repository
        .get_match_by_id(&match_id)
        .await.map_err(|e| e.to_string())?
        .ok_or("Match not found".to_string())?;

    // For now, use placeholder claimer ID
    let claimer_id = "current-user".to_string(); // In real app, get from auth context

    // Create the claim
    let claim = Claim::new(
        match_id,
        match_entity.found_post_id(),
        claimer_id,
        match_entity.reporter_id().to_string(),
        request.message,
    ).map_err(|e| e.to_string())?;

    // Save the claim
    state.match_repository.save_claim(&claim).await.map_err(|e| e.to_string())?;

    Ok(claim)
}

#[instrument(skip(state))]
pub async fn get_claims_for_match(
    State(state): State<AppState>,
    Path(match_id): Path<Uuid>,
) -> Result<Json<ApiResponse<Vec<ClaimResponse>>>, StatusCode> {
    match state.match_repository.get_claims_for_match(match_id).await {
        Ok(claims) => {
            info!("Retrieved {} claims for match {}", claims.len(), match_id);
            let claim_responses: Vec<ClaimResponse> = claims.iter().map(ClaimResponse::from).collect();
            Ok(Json(ApiResponse::success(claim_responses)))
        }
        Err(e) => {
            error!("Failed to get claims for match {}: {}", match_id, e);
            Err(StatusCode::INTERNAL_SERVER_ERROR)
        }
    }
}

#[instrument(skip(state))]
pub async fn get_matching_stats(
    State(state): State<AppState>,
) -> Result<Json<ApiResponse<MatchingStats>>, StatusCode> {
    match get_stats_internal(&state).await {
        Ok(stats) => {
            info!("Retrieved matching statistics");
            Ok(Json(ApiResponse::success(stats)))
        }
        Err(e) => {
            error!("Failed to get matching stats: {}", e);
            Err(StatusCode::INTERNAL_SERVER_ERROR)
        }
    }
}

async fn get_stats_internal(state: &MatcherAppState) -> Result<MatchingStats, String> {
    // Get match counts by status
    let pending_matches = state.match_repository.get_matches_by_status(MatchStatus::Pending).await.map_err(|e| e.to_string())?;
    let confirmed_matches = state.match_repository.get_matches_by_status(MatchStatus::Confirmed).await.map_err(|e| e.to_string())?;
    let rejected_matches = state.match_repository.get_matches_by_status(MatchStatus::Rejected).await.map_err(|e| e.to_string())?;
    let expired_matches = state.match_repository.get_matches_by_status(MatchStatus::Expired).await.map_err(|e| e.to_string())?;
    let claimed_matches = state.match_repository.get_matches_by_status(MatchStatus::Claimed).await.map_err(|e| e.to_string())?;

    let total_matches = pending_matches.len() + confirmed_matches.len() + rejected_matches.len() + expired_matches.len() + claimed_matches.len();

    // Calculate average confidence and high confidence count
    let mut all_matches = Vec::new();
    all_matches.extend(&pending_matches);
    all_matches.extend(&confirmed_matches);
    all_matches.extend(&rejected_matches);
    all_matches.extend(&expired_matches);
    all_matches.extend(&claimed_matches);

    let (average_confidence, high_confidence_count) = if !all_matches.is_empty() {
        let total_confidence: f64 = all_matches.iter().map(|m| m.confidence_score().value()).sum();
        let avg_conf = total_confidence / all_matches.len() as f64;
        let high_conf_count = all_matches.iter().filter(|m| m.confidence_score().is_high()).count();
        (avg_conf, high_conf_count)
    } else {
        (0.0, 0)
    };

    // Calculate recent match counts (simplified - would use proper date queries in real implementation)
    let now = chrono::Utc::now();
    let matches_last_24h = all_matches
        .iter()
        .filter(|m| (now - m.created_at()).num_seconds() <= 24 * 3600)
        .count();

    let matches_last_7d = all_matches
        .iter()
        .filter(|m| (now - m.created_at()).num_seconds() <= 7 * 24 * 3600)
        .count();

    // Get cache stats
    let cache_stats = state.post_repository.get_cache_stats().await.map_err(|e| e.to_string())?;

    Ok(MatchingStats {
        total_matches: total_matches as i64,
        pending_matches: pending_matches.len() as i64,
        confirmed_matches: confirmed_matches.len() as i64,
        rejected_matches: rejected_matches.len() as i64,
        expired_matches: expired_matches.len() as i64,
        claimed_matches: claimed_matches.len() as i64,
        average_confidence,
        high_confidence_matches: high_confidence_count as i64,
        matches_last_24h: matches_last_24h as i64,
        matches_last_7d: matches_last_7d as i64,
        cache_stats: CacheStatsResponse::from(&cache_stats),
    })
}

#[instrument(skip(state))]
pub async fn secure_contact_exchange(
    State(state): State<AppState>,
    Path(match_id): Path<Uuid>,
    Json(request): Json<ContactExchangeRequest>,
) -> Result<Json<ApiResponse<ContactExchangeResponse>>, StatusCode> {
    // Validate request
    if let Err(validation_errors) = request.validate() {
        let error_details = serde_json::to_value(validation_errors).unwrap_or_default();
        return Ok(Json(ApiResponse::error(format!(
            "Validation failed: {}",
            error_details
        ))));
    }

    match secure_contact_exchange_internal(&state, match_id, request).await {
        Ok(response) => {
            info!("Contact exchange initiated for match {}", match_id);
            Ok(Json(ApiResponse::success(response)))
        }
        Err(e) => {
            error!("Failed to initiate contact exchange for match {}: {}", match_id, e);
            if e.contains("not found") || e.contains("not confirmed") {
                Ok(Json(ApiResponse::error(e)))
            } else {
                Err(StatusCode::INTERNAL_SERVER_ERROR)
            }
        }
    }
}

async fn secure_contact_exchange_internal(
    state: &MatcherAppState,
    match_id: Uuid,
    request: ContactExchangeRequest,
) -> Result<ContactExchangeResponse, String> {
    // Get the match
    let match_entity = state
        .match_repository
        .get_match_by_id(&match_id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("Match not found".to_string())?;

    // Verify match is confirmed
    if match_entity.status() != &MatchStatus::Confirmed {
        return Err("Match must be confirmed before contact exchange".to_string());
    }

    // Verify user is part of this match
    if !match_entity.involves_user(&request.user_id) {
        return Err("User not authorized for this match".to_string());
    }

    // For simple implementation, we'll use the match entity's reporter and finder IDs
    // In real implementation, this would use secure token-based exchange

    // Determine which contact info to return based on who is requesting
    let contact_info = if request.user_id == match_entity.reporter_id() {
        // Lost item owner wants to contact finder
        ContactInfo {
            user_id: match_entity.finder_id().to_string(),
            email: format!("{}@example.com", match_entity.finder_id()), // Placeholder
            phone: Some("+1-555-0123".to_string()), // Placeholder
            display_name: Some("Finder".to_string()),
        }
    } else {
        // Finder wants to contact lost item owner
        ContactInfo {
            user_id: match_entity.reporter_id().to_string(),
            email: format!("{}@example.com", match_entity.reporter_id()), // Placeholder
            phone: Some("+1-555-0456".to_string()), // Placeholder
            display_name: Some("Lost Item Owner".to_string()),
        }
    };

    Ok(ContactExchangeResponse {
        match_id,
        contact: contact_info,
        exchange_id: Uuid::new_v4().to_string(),
        expires_at: chrono::Utc::now() + chrono::Duration::hours(24),
        message: "Contact information shared. Please arrange meetup safely.".to_string(),
    })
}

#[instrument]
pub async fn health_check() -> Json<ApiResponse<serde_json::Value>> {
    let health_data = serde_json::json!({
        "status": "healthy",
        "service": "fn-matcher",
        "version": "0.1.0"
    });

    Json(ApiResponse::success(health_data))
}