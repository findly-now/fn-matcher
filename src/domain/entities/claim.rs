use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claim {
    id: Uuid,
    match_id: Uuid,
    post_id: Uuid,
    claimer_id: String,
    reporter_id: String,
    claim_message: Option<String>,
    status: ClaimStatus,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    resolved_at: Option<DateTime<Utc>>,

    events: Vec<ClaimEvent>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "claim_status", rename_all = "lowercase")]
pub enum ClaimStatus {
    Pending,
    Approved,
    Rejected,
    Withdrawn,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ClaimEvent {
    ClaimSubmitted {
        claim_id: Uuid,
        match_id: Uuid,
        claimer_id: String,
        message: Option<String>,
    },
    ClaimApproved {
        claim_id: Uuid,
        approved_by: String,
        approved_at: DateTime<Utc>,
    },
    ClaimRejected {
        claim_id: Uuid,
        rejected_by: String,
        rejection_reason: Option<String>,
        rejected_at: DateTime<Utc>,
    },
    ClaimWithdrawn {
        claim_id: Uuid,
        withdrawn_by: String,
        withdrawn_at: DateTime<Utc>,
    },
}

impl Claim {
    pub fn from_db(
        id: Uuid,
        match_id: Uuid,
        post_id: Uuid,
        claimer_id: String,
        reporter_id: String,
        claim_message: Option<String>,
        status: ClaimStatus,
        created_at: DateTime<Utc>,
        updated_at: DateTime<Utc>,
        resolved_at: Option<DateTime<Utc>>,
    ) -> Self {
        Self {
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
            events: Vec::new(),
        }
    }

    pub fn new(
        match_id: Uuid,
        post_id: Uuid,
        claimer_id: String,
        reporter_id: String,
        claim_message: Option<String>,
    ) -> Result<Self, ClaimError> {
        let id = Uuid::new_v4();
        let now = Utc::now();

        let mut claim = Self {
            id,
            match_id,
            post_id,
            claimer_id: claimer_id.clone(),
            reporter_id,
            claim_message: claim_message.clone(),
            status: ClaimStatus::Pending,
            created_at: now,
            updated_at: now,
            resolved_at: None,
            events: Vec::new(),
        };

        claim.events.push(ClaimEvent::ClaimSubmitted {
            claim_id: id,
            match_id,
            claimer_id,
            message: claim_message,
        });

        Ok(claim)
    }

    pub fn approve(&mut self, approved_by: String) -> Result<(), ClaimError> {
        if !self.can_approve() {
            return Err(ClaimError::InvalidStatusTransition {
                from: self.status.clone(),
                to: ClaimStatus::Approved,
            });
        }

        let now = Utc::now();
        self.status = ClaimStatus::Approved;
        self.updated_at = now;
        self.resolved_at = Some(now);

        self.events.push(ClaimEvent::ClaimApproved {
            claim_id: self.id,
            approved_by,
            approved_at: now,
        });

        Ok(())
    }

    pub fn reject(&mut self, rejected_by: String, reason: Option<String>) -> Result<(), ClaimError> {
        if !self.can_reject() {
            return Err(ClaimError::InvalidStatusTransition {
                from: self.status.clone(),
                to: ClaimStatus::Rejected,
            });
        }

        let now = Utc::now();
        self.status = ClaimStatus::Rejected;
        self.updated_at = now;
        self.resolved_at = Some(now);

        self.events.push(ClaimEvent::ClaimRejected {
            claim_id: self.id,
            rejected_by,
            rejection_reason: reason,
            rejected_at: now,
        });

        Ok(())
    }

    pub fn withdraw(&mut self, withdrawn_by: String) -> Result<(), ClaimError> {
        if !self.can_withdraw() {
            return Err(ClaimError::InvalidStatusTransition {
                from: self.status.clone(),
                to: ClaimStatus::Withdrawn,
            });
        }

        if self.claimer_id != withdrawn_by {
            return Err(ClaimError::UnauthorizedWithdrawal);
        }

        let now = Utc::now();
        self.status = ClaimStatus::Withdrawn;
        self.updated_at = now;
        self.resolved_at = Some(now);

        self.events.push(ClaimEvent::ClaimWithdrawn {
            claim_id: self.id,
            withdrawn_by,
            withdrawn_at: now,
        });

        Ok(())
    }

    pub fn can_approve(&self) -> bool {
        matches!(self.status, ClaimStatus::Pending)
    }

    pub fn can_reject(&self) -> bool {
        matches!(self.status, ClaimStatus::Pending)
    }

    pub fn can_withdraw(&self) -> bool {
        matches!(self.status, ClaimStatus::Pending)
    }

    pub fn is_pending(&self) -> bool {
        matches!(self.status, ClaimStatus::Pending)
    }

    pub fn is_approved(&self) -> bool {
        matches!(self.status, ClaimStatus::Approved)
    }

    pub fn is_rejected(&self) -> bool {
        matches!(self.status, ClaimStatus::Rejected)
    }

    pub fn is_withdrawn(&self) -> bool {
        matches!(self.status, ClaimStatus::Withdrawn)
    }

    pub fn is_resolved(&self) -> bool {
        self.resolved_at.is_some()
    }

    pub fn age_in_hours(&self) -> i64 {
        (Utc::now() - self.created_at).num_hours()
    }

    pub fn take_events(&mut self) -> Vec<ClaimEvent> {
        std::mem::take(&mut self.events)
    }

    // Getters
    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn match_id(&self) -> Uuid {
        self.match_id
    }

    pub fn post_id(&self) -> Uuid {
        self.post_id
    }

    pub fn claimer_id(&self) -> &str {
        &self.claimer_id
    }

    pub fn reporter_id(&self) -> &str {
        &self.reporter_id
    }

    pub fn claim_message(&self) -> Option<&str> {
        self.claim_message.as_deref()
    }

    pub fn status(&self) -> &ClaimStatus {
        &self.status
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn updated_at(&self) -> DateTime<Utc> {
        self.updated_at
    }

    pub fn resolved_at(&self) -> Option<DateTime<Utc>> {
        self.resolved_at
    }

    pub fn has_events(&self) -> bool {
        !self.events.is_empty()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ClaimError {
    #[error("Invalid status transition from {from:?} to {to:?}")]
    InvalidStatusTransition { from: ClaimStatus, to: ClaimStatus },

    #[error("Unauthorized withdrawal attempt")]
    UnauthorizedWithdrawal,

    #[error("Claim has already been resolved")]
    ClaimAlreadyResolved,
}

impl std::fmt::Display for ClaimStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ClaimStatus::Pending => write!(f, "pending"),
            ClaimStatus::Approved => write!(f, "approved"),
            ClaimStatus::Rejected => write!(f, "rejected"),
            ClaimStatus::Withdrawn => write!(f, "withdrawn"),
        }
    }
}