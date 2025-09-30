use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::value_objects::{ConfidenceScore, MatchReason, MatchStatus};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Match {
    id: Uuid,
    lost_post_id: Uuid,
    found_post_id: Uuid,
    reporter_id: String,
    finder_id: String,
    confidence_score: ConfidenceScore,
    match_reasons: MatchReason,
    status: MatchStatus,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    expires_at: Option<DateTime<Utc>>,

    events: Vec<MatchEvent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MatchEvent {
    MatchDetected {
        match_id: Uuid,
        confidence_score: ConfidenceScore,
        match_reasons: MatchReason,
    },
    MatchConfirmed {
        match_id: Uuid,
        confirmed_by: String,
        confirmed_at: DateTime<Utc>,
    },
    MatchRejected {
        match_id: Uuid,
        rejected_by: String,
        rejection_reason: Option<String>,
        rejected_at: DateTime<Utc>,
    },
    MatchExpired {
        match_id: Uuid,
        expired_at: DateTime<Utc>,
    },
    MatchClaimed {
        match_id: Uuid,
        claimed_by: String,
        claimed_at: DateTime<Utc>,
    },
}

impl Match {
    pub fn from_db(
        id: Uuid,
        lost_post_id: Uuid,
        found_post_id: Uuid,
        reporter_id: String,
        finder_id: String,
        confidence_score: ConfidenceScore,
        match_reasons: MatchReason,
        status: MatchStatus,
        created_at: DateTime<Utc>,
        updated_at: DateTime<Utc>,
        expires_at: Option<DateTime<Utc>>,
    ) -> Self {
        Self {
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
            events: Vec::new(),
        }
    }

    pub fn new(
        lost_post_id: Uuid,
        found_post_id: Uuid,
        reporter_id: String,
        finder_id: String,
        confidence_score: ConfidenceScore,
        match_reasons: MatchReason,
    ) -> Self {
        let id = Uuid::new_v4();
        let now = Utc::now();

        // Matches expire after 7 days if not confirmed/rejected
        let expires_at = Some(now + chrono::Duration::days(7));

        let mut new_match = Self {
            id,
            lost_post_id,
            found_post_id,
            reporter_id,
            finder_id,
            confidence_score,
            match_reasons: match_reasons.clone(),
            status: MatchStatus::Pending,
            created_at: now,
            updated_at: now,
            expires_at,
            events: Vec::new(),
        };

        new_match.events.push(MatchEvent::MatchDetected {
            match_id: id,
            confidence_score,
            match_reasons,
        });

        new_match
    }

    pub fn confirm(&mut self, confirmed_by: String) -> Result<(), MatchError> {
        if !self.status.can_confirm() {
            return Err(MatchError::InvalidStatusTransition {
                from: self.status.clone(),
                to: MatchStatus::Confirmed,
            });
        }

        if self.is_expired() {
            return Err(MatchError::MatchExpired);
        }

        let now = Utc::now();
        self.status = MatchStatus::Confirmed;
        self.updated_at = now;
        self.expires_at = None;

        self.events.push(MatchEvent::MatchConfirmed {
            match_id: self.id,
            confirmed_by,
            confirmed_at: now,
        });

        Ok(())
    }

    pub fn reject(&mut self, rejected_by: String, reason: Option<String>) -> Result<(), MatchError> {
        if !self.status.can_reject() {
            return Err(MatchError::InvalidStatusTransition {
                from: self.status.clone(),
                to: MatchStatus::Rejected,
            });
        }

        if self.is_expired() {
            return Err(MatchError::MatchExpired);
        }

        let now = Utc::now();
        self.status = MatchStatus::Rejected;
        self.updated_at = now;

        self.events.push(MatchEvent::MatchRejected {
            match_id: self.id,
            rejected_by,
            rejection_reason: reason,
            rejected_at: now,
        });

        Ok(())
    }

    pub fn claim(&mut self, claimer_id: String) -> Result<(), MatchError> {
        if !self.status.can_claim() {
            return Err(MatchError::InvalidStatusTransition {
                from: self.status.clone(),
                to: MatchStatus::Claimed,
            });
        }

        let now = Utc::now();
        self.status = MatchStatus::Claimed;
        self.updated_at = now;

        self.events.push(MatchEvent::MatchClaimed {
            match_id: self.id,
            claimed_by: claimer_id,
            claimed_at: now,
        });

        Ok(())
    }

    pub fn expire(&mut self) -> Result<(), MatchError> {
        if !self.status.is_pending() {
            return Err(MatchError::CannotExpireNonPendingMatch);
        }

        let now = Utc::now();
        self.status = MatchStatus::Expired;
        self.updated_at = now;

        self.events.push(MatchEvent::MatchExpired {
            match_id: self.id,
            expired_at: now,
        });

        Ok(())
    }

    pub fn is_expired(&self) -> bool {
        if let Some(expires_at) = self.expires_at {
            Utc::now() > expires_at
        } else {
            false
        }
    }

    pub fn should_expire(&self) -> bool {
        self.status.is_pending() && self.is_expired()
    }

    pub fn involves_posts(&self, post_id: &Uuid) -> bool {
        self.lost_post_id == *post_id || self.found_post_id == *post_id
    }

    pub fn involves_user(&self, user_id: &str) -> bool {
        self.reporter_id == user_id || self.finder_id == user_id
    }

    // Getters
    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn lost_post_id(&self) -> Uuid {
        self.lost_post_id
    }

    pub fn found_post_id(&self) -> Uuid {
        self.found_post_id
    }

    pub fn reporter_id(&self) -> &str {
        &self.reporter_id
    }

    pub fn finder_id(&self) -> &str {
        &self.finder_id
    }

    pub fn confidence_score(&self) -> ConfidenceScore {
        self.confidence_score
    }

    pub fn match_reasons(&self) -> &MatchReason {
        &self.match_reasons
    }

    pub fn status(&self) -> &MatchStatus {
        &self.status
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn updated_at(&self) -> DateTime<Utc> {
        self.updated_at
    }

    pub fn expires_at(&self) -> Option<DateTime<Utc>> {
        self.expires_at
    }

    pub fn age_in_hours(&self) -> i64 {
        (Utc::now() - self.created_at).num_hours()
    }

    pub fn time_until_expiry(&self) -> Option<chrono::Duration> {
        self.expires_at.map(|expires_at| expires_at - Utc::now())
    }

    pub fn take_events(&mut self) -> Vec<MatchEvent> {
        std::mem::take(&mut self.events)
    }

    pub fn has_events(&self) -> bool {
        !self.events.is_empty()
    }

    // Add methods for getting confirmation details
    pub fn confirmed_at(&self) -> Option<DateTime<Utc>> {
        // Search through events for MatchConfirmed event
        for event in &self.events {
            if let MatchEvent::MatchConfirmed { confirmed_at, .. } = event {
                return Some(*confirmed_at);
            }
        }
        None
    }

    pub fn confirmed_by(&self) -> Option<&str> {
        // Search through events for MatchConfirmed event
        for event in &self.events {
            if let MatchEvent::MatchConfirmed { confirmed_by, .. } = event {
                return Some(confirmed_by.as_str());
            }
        }
        None
    }
}

#[derive(Debug, thiserror::Error)]
pub enum MatchError {
    #[error("Invalid status transition from {from} to {to}")]
    InvalidStatusTransition { from: MatchStatus, to: MatchStatus },

    #[error("Match has expired")]
    MatchExpired,

    #[error("Cannot expire a non-pending match")]
    CannotExpireNonPendingMatch,

    #[error("Invalid confidence score: {0}")]
    InvalidConfidenceScore(String),
}