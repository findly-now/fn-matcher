use crate::domain::entities::Match;
use crate::domain::errors::DomainError;
use crate::domain::services::MatchRepository;
use std::sync::Arc;
use uuid::Uuid;

pub struct GetMatchHistoryQuery {
    pub post_id: Uuid,
}

pub struct GetMatchHistoryHandler {
    match_repository: Arc<dyn MatchRepository>,
}

impl GetMatchHistoryHandler {
    pub fn new(match_repository: Arc<dyn MatchRepository>) -> Self {
        Self { match_repository }
    }

    pub async fn handle(&self, query: GetMatchHistoryQuery) -> Result<Vec<Match>, DomainError> {
        // Get all matches for the post
        let matches = self.match_repository
            .get_by_post_id(query.post_id)
            .await
            .map_err(DomainError::Repository)?;

        Ok(matches)
    }
}