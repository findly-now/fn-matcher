use crate::domain::entities::Match;
use crate::domain::errors::DomainError;
use crate::domain::services::MatchRepository;
use crate::domain::value_objects::MatchStatus;
use std::sync::Arc;
use uuid::Uuid;

pub struct GetMatchesQuery {
    pub user_id: Option<String>,
    pub status: Option<MatchStatus>,
    pub limit: Option<usize>,
}

pub struct GetMatchesHandler {
    match_repository: Arc<dyn MatchRepository>,
}

impl GetMatchesHandler {
    pub fn new(match_repository: Arc<dyn MatchRepository>) -> Self {
        Self { match_repository }
    }

    pub async fn handle(&self, query: GetMatchesQuery) -> Result<Vec<Match>, DomainError> {
        // If status is provided, filter by status
        if let Some(status) = query.status {
            let matches = self.match_repository
                .get_by_status(status)
                .await
                .map_err(DomainError::Repository)?;

            // Filter by user if provided
            let matches = if let Some(user_id) = query.user_id {
                matches.into_iter()
                    .filter(|m| m.reporter_id() == &user_id || m.finder_id() == &user_id)
                    .collect()
            } else {
                matches
            };

            // Apply limit if provided
            let matches = if let Some(limit) = query.limit {
                matches.into_iter().take(limit).collect()
            } else {
                matches
            };

            return Ok(matches);
        }

        // Get all matches
        let matches = self.match_repository
            .list_recent(query.limit.unwrap_or(100))
            .await
            .map_err(DomainError::Repository)?;

        // Filter by user if provided
        let matches = if let Some(user_id) = query.user_id {
            matches.into_iter()
                .filter(|m| m.reporter_id() == &user_id || m.finder_id() == &user_id)
                .collect()
        } else {
            matches
        };

        Ok(matches)
    }
}