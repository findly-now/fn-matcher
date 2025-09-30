use crate::domain::entities::{Match, Claim, ClaimStatus};
use crate::domain::errors::RepositoryError;
use crate::domain::services::MatchRepository;
use crate::domain::value_objects::{ConfidenceScore, MatchReason, MatchStatus};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::{PgPool, Row};
use uuid::Uuid;

pub struct PostgresMatchRepository {
    pool: PgPool,
}

impl PostgresMatchRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl MatchRepository for PostgresMatchRepository {
    async fn save_match(&self, match_entity: &Match) -> Result<(), RepositoryError> {
        let query = r#"
            INSERT INTO matches (
                id, lost_post_id, found_post_id, reporter_id, finder_id,
                confidence_score, match_reasons, status, created_at, updated_at, expires_at
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
            ON CONFLICT (id)
            DO UPDATE SET
                confidence_score = EXCLUDED.confidence_score,
                match_reasons = EXCLUDED.match_reasons,
                status = EXCLUDED.status,
                updated_at = EXCLUDED.updated_at,
                expires_at = EXCLUDED.expires_at
        "#;

        let match_reasons_json = serde_json::to_value(match_entity.match_reasons())
            .map_err(|e| RepositoryError::serialization_error(e.to_string()))?;

        sqlx::query(query)
            .bind(&match_entity.id())
            .bind(&match_entity.lost_post_id())
            .bind(&match_entity.found_post_id())
            .bind(match_entity.reporter_id())
            .bind(match_entity.finder_id())
            .bind(match_entity.confidence_score().value())
            .bind(&match_reasons_json)
            .bind(match_entity.status())
            .bind(&match_entity.created_at())
            .bind(&match_entity.updated_at())
            .bind(&match_entity.expires_at())
            .execute(&self.pool)
            .await
            .map_err(RepositoryError::from)?;

        Ok(())
    }

    async fn get_existing_matches_for_posts(&self, post_ids: &[Uuid]) -> Result<Vec<Match>, RepositoryError> {
        if post_ids.is_empty() {
            return Ok(Vec::new());
        }

        let query = r#"
            SELECT
                id, lost_post_id, found_post_id, reporter_id, finder_id,
                confidence_score, match_reasons, status, created_at, updated_at, expires_at
            FROM matches
            WHERE lost_post_id = ANY($1) OR found_post_id = ANY($1)
            ORDER BY created_at DESC
        "#;

        let rows = sqlx::query(query)
            .bind(post_ids)
            .fetch_all(&self.pool)
            .await
            .map_err(RepositoryError::from)?;

        let mut matches = Vec::new();
        for row in rows {
            match self.row_to_match(row) {
                Ok(match_entity) => matches.push(match_entity),
                Err(e) => {
                    tracing::warn!("Failed to parse match from row: {}", e);
                    continue;
                }
            }
        }

        Ok(matches)
    }

    async fn get_match_by_id(&self, match_id: &Uuid) -> Result<Option<Match>, RepositoryError> {
        let query = r#"
            SELECT
                id, lost_post_id, found_post_id, reporter_id, finder_id,
                confidence_score, match_reasons, status, created_at, updated_at, expires_at
            FROM matches
            WHERE id = $1
        "#;

        let row = sqlx::query(query)
            .bind(match_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(RepositoryError::from)?;

        match row {
            Some(row) => Ok(Some(self.row_to_match(row)?)),
            None => Ok(None),
        }
    }

    async fn save(&self, match_entity: &Match) -> Result<(), RepositoryError> {
        self.save_match(match_entity).await
    }

    async fn get_by_id(&self, match_id: Uuid) -> Result<Option<Match>, RepositoryError> {
        self.get_match_by_id(&match_id).await
    }

    async fn get_by_status(&self, status: MatchStatus) -> Result<Vec<Match>, RepositoryError> {
        let query = r#"
            SELECT
                id, lost_post_id, found_post_id, reporter_id, finder_id,
                confidence_score, match_reasons, status, created_at, updated_at, expires_at
            FROM matches
            WHERE status = $1
            ORDER BY created_at DESC
        "#;

        let rows = sqlx::query(query)
            .bind(&status)
            .fetch_all(&self.pool)
            .await
            .map_err(RepositoryError::from)?;

        let mut matches = Vec::new();
        for row in rows {
            match self.row_to_match(row) {
                Ok(match_entity) => matches.push(match_entity),
                Err(e) => {
                    tracing::warn!("Failed to parse match from row: {}", e);
                    continue;
                }
            }
        }

        Ok(matches)
    }

    async fn get_by_post_id(&self, post_id: Uuid) -> Result<Vec<Match>, RepositoryError> {
        let query = r#"
            SELECT
                id, lost_post_id, found_post_id, reporter_id, finder_id,
                confidence_score, match_reasons, status, created_at, updated_at, expires_at
            FROM matches
            WHERE lost_post_id = $1 OR found_post_id = $1
            ORDER BY created_at DESC
        "#;

        let rows = sqlx::query(query)
            .bind(&post_id)
            .fetch_all(&self.pool)
            .await
            .map_err(RepositoryError::from)?;

        let mut matches = Vec::new();
        for row in rows {
            match self.row_to_match(row) {
                Ok(match_entity) => matches.push(match_entity),
                Err(e) => {
                    tracing::warn!("Failed to parse match from row: {}", e);
                    continue;
                }
            }
        }

        Ok(matches)
    }

    async fn list_recent(&self, limit: usize) -> Result<Vec<Match>, RepositoryError> {
        let query = r#"
            SELECT
                id, lost_post_id, found_post_id, reporter_id, finder_id,
                confidence_score, match_reasons, status, created_at, updated_at, expires_at
            FROM matches
            ORDER BY created_at DESC
            LIMIT $1
        "#;

        let rows = sqlx::query(query)
            .bind(limit as i64)
            .fetch_all(&self.pool)
            .await
            .map_err(RepositoryError::from)?;

        let mut matches = Vec::new();
        for row in rows {
            match self.row_to_match(row) {
                Ok(match_entity) => matches.push(match_entity),
                Err(e) => {
                    tracing::warn!("Failed to parse match from row: {}", e);
                    continue;
                }
            }
        }

        Ok(matches)
    }

    async fn save_claim(&self, claim: &Claim) -> Result<(), RepositoryError> {
        self.save_claim_impl(claim).await
    }

    async fn get_claims_for_match(&self, match_id: Uuid) -> Result<Vec<Claim>, RepositoryError> {
        let id_ref = &match_id;
        self.get_claims_for_match_impl(id_ref).await
    }
}

impl PostgresMatchRepository {
    fn row_to_match(&self, row: sqlx::postgres::PgRow) -> Result<Match, RepositoryError> {
        let id: Uuid = row.try_get("id").map_err(|e| RepositoryError::invalid_data("id", e.to_string()))?;

        let lost_post_id: Uuid = row.try_get("lost_post_id")
            .map_err(|e| RepositoryError::invalid_data("lost_post_id", e.to_string()))?;

        let found_post_id: Uuid = row.try_get("found_post_id")
            .map_err(|e| RepositoryError::invalid_data("found_post_id", e.to_string()))?;

        let reporter_id: String = row.try_get("reporter_id")
            .map_err(|e| RepositoryError::invalid_data("reporter_id", e.to_string()))?;

        let finder_id: String = row.try_get("finder_id")
            .map_err(|e| RepositoryError::invalid_data("finder_id", e.to_string()))?;

        let confidence_score_value: f64 = row.try_get("confidence_score")
            .map_err(|e| RepositoryError::invalid_data("confidence_score", e.to_string()))?;

        let confidence_score = ConfidenceScore::new(confidence_score_value)
            .map_err(|e| RepositoryError::invalid_data("confidence_score", e.to_string()))?;

        let match_reasons_json: serde_json::Value = row.try_get("match_reasons")
            .map_err(|e| RepositoryError::invalid_data("match_reasons", e.to_string()))?;

        let match_reasons: MatchReason = serde_json::from_value(match_reasons_json)
            .map_err(|e| RepositoryError::serialization_error(e.to_string()))?;

        let status: MatchStatus = row.try_get("status")
            .map_err(|e| RepositoryError::invalid_data("status", e.to_string()))?;

        let created_at: DateTime<Utc> = row.try_get("created_at")
            .map_err(|e| RepositoryError::invalid_data("created_at", e.to_string()))?;

        let updated_at: DateTime<Utc> = row.try_get("updated_at")
            .map_err(|e| RepositoryError::invalid_data("updated_at", e.to_string()))?;

        let expires_at: Option<DateTime<Utc>> = row.try_get("expires_at")
            .map_err(|e| RepositoryError::invalid_data("expires_at", e.to_string()))?;

        let match_entity = Match::from_db(
            id,
            lost_post_id,
            found_post_id,
            reporter_id,
            finder_id,
            confidence_score,
            match_reasons,
            status,
            created_at,
            updated_at,
            expires_at,
        );

        Ok(match_entity)
    }

    pub async fn get_matches_by_status(&self, status: MatchStatus) -> Result<Vec<Match>, RepositoryError> {
        let query = r#"
            SELECT
                id, lost_post_id, found_post_id, reporter_id, finder_id,
                confidence_score, match_reasons, status, created_at, updated_at, expires_at
            FROM matches
            WHERE status = $1
            ORDER BY created_at DESC
        "#;

        let rows = sqlx::query(query)
            .bind(&status)
            .fetch_all(&self.pool)
            .await
            .map_err(RepositoryError::from)?;

        let mut matches = Vec::new();
        for row in rows {
            match self.row_to_match(row) {
                Ok(match_entity) => matches.push(match_entity),
                Err(e) => {
                    tracing::warn!("Failed to parse match from row: {}", e);
                    continue;
                }
            }
        }

        Ok(matches)
    }

    pub async fn get_expired_matches(&self) -> Result<Vec<Match>, RepositoryError> {
        let query = r#"
            SELECT
                id, lost_post_id, found_post_id, reporter_id, finder_id,
                confidence_score, match_reasons, status, created_at, updated_at, expires_at
            FROM matches
            WHERE status = 'pending' AND expires_at IS NOT NULL AND expires_at < NOW()
            ORDER BY expires_at ASC
        "#;

        let rows = sqlx::query(query)
            .fetch_all(&self.pool)
            .await
            .map_err(RepositoryError::from)?;

        let mut matches = Vec::new();
        for row in rows {
            match self.row_to_match(row) {
                Ok(match_entity) => matches.push(match_entity),
                Err(e) => {
                    tracing::warn!("Failed to parse expired match from row: {}", e);
                    continue;
                }
            }
        }

        Ok(matches)
    }

    pub async fn save_claim_impl(&self, claim: &Claim) -> Result<(), RepositoryError> {
        let query = r#"
            INSERT INTO claims (
                id, match_id, post_id, claimer_id, reporter_id,
                claim_message, status, created_at, updated_at, resolved_at
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
            ON CONFLICT (id)
            DO UPDATE SET
                claim_message = EXCLUDED.claim_message,
                status = EXCLUDED.status,
                updated_at = EXCLUDED.updated_at,
                resolved_at = EXCLUDED.resolved_at
        "#;

        sqlx::query(query)
            .bind(&claim.id())
            .bind(&claim.match_id())
            .bind(&claim.post_id())
            .bind(claim.claimer_id())
            .bind(claim.reporter_id())
            .bind(claim.claim_message())
            .bind(claim.status())
            .bind(&claim.created_at())
            .bind(&claim.updated_at())
            .bind(&claim.resolved_at())
            .execute(&self.pool)
            .await
            .map_err(RepositoryError::from)?;

        Ok(())
    }

    pub async fn get_claims_for_match_impl(&self, match_id: &Uuid) -> Result<Vec<Claim>, RepositoryError> {
        let query = r#"
            SELECT
                id, match_id, post_id, claimer_id, reporter_id,
                claim_message, status, created_at, updated_at, resolved_at
            FROM claims
            WHERE match_id = $1
            ORDER BY created_at DESC
        "#;

        let rows = sqlx::query(query)
            .bind(match_id)
            .fetch_all(&self.pool)
            .await
            .map_err(RepositoryError::from)?;

        let mut claims = Vec::new();
        for row in rows {
            match self.row_to_claim(row) {
                Ok(claim) => claims.push(claim),
                Err(e) => {
                    tracing::warn!("Failed to parse claim from row: {}", e);
                    continue;
                }
            }
        }

        Ok(claims)
    }

    fn row_to_claim(&self, row: sqlx::postgres::PgRow) -> Result<Claim, RepositoryError> {
        let id: Uuid = row.try_get("id").map_err(|e| RepositoryError::invalid_data("id", e.to_string()))?;
        let match_id: Uuid = row.try_get("match_id").map_err(|e| RepositoryError::invalid_data("match_id", e.to_string()))?;
        let post_id: Uuid = row.try_get("post_id").map_err(|e| RepositoryError::invalid_data("post_id", e.to_string()))?;
        let claimer_id: String = row.try_get("claimer_id").map_err(|e| RepositoryError::invalid_data("claimer_id", e.to_string()))?;
        let reporter_id: String = row.try_get("reporter_id").map_err(|e| RepositoryError::invalid_data("reporter_id", e.to_string()))?;
        let claim_message: Option<String> = row.try_get("claim_message").map_err(|e| RepositoryError::invalid_data("claim_message", e.to_string()))?;
        let status: ClaimStatus = row.try_get("status").map_err(|e| RepositoryError::invalid_data("status", e.to_string()))?;
        let created_at: DateTime<Utc> = row.try_get("created_at").map_err(|e| RepositoryError::invalid_data("created_at", e.to_string()))?;
        let updated_at: DateTime<Utc> = row.try_get("updated_at").map_err(|e| RepositoryError::invalid_data("updated_at", e.to_string()))?;
        let resolved_at: Option<DateTime<Utc>> = row.try_get("resolved_at").map_err(|e| RepositoryError::invalid_data("resolved_at", e.to_string()))?;

        let claim = Claim::from_db(
            id,
            match_id,
            post_id,
            claimer_id,
            reporter_id,
            claim_message,
            status,
            created_at,
            updated_at,
            resolved_at,
        );

        Ok(claim)
    }
}