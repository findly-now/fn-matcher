use crate::domain::entities::{Claim, ClaimError};
use crate::domain::errors::DomainError;
use crate::domain::services::MatchRepository;
use std::sync::Arc;
use uuid::Uuid;

pub struct ClaimItemCommand {
    pub match_id: Uuid,
    pub claimer_id: String,
    pub claim_message: Option<String>,
}

pub struct ClaimItemHandler {
    match_repository: Arc<dyn MatchRepository>,
}

impl ClaimItemHandler {
    pub fn new(match_repository: Arc<dyn MatchRepository>) -> Self {
        Self { match_repository }
    }

    pub async fn handle(&self, command: ClaimItemCommand) -> Result<Claim, DomainError> {
        // Get the match
        let match_entity = self.match_repository
            .get_by_id(command.match_id)
            .await
            .map_err(DomainError::Repository)?
            .ok_or_else(|| DomainError::validation("match_id", "Match not found".to_string()))?;

        // Create and validate claim
        let claim = Claim::new(
            command.match_id,
            match_entity.found_post_id(),
            command.claimer_id,
            match_entity.reporter_id().to_string(),
            command.claim_message,
        )?;

        // Save claim
        self.match_repository
            .save_claim(&claim)
            .await
            .map_err(DomainError::Repository)?;

        Ok(claim)
    }
}