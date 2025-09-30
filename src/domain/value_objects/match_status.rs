use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "match_status", rename_all = "lowercase")]
pub enum MatchStatus {
    Pending,
    Confirmed,
    Rejected,
    Expired,
    Claimed,
}

impl fmt::Display for MatchStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MatchStatus::Pending => write!(f, "pending"),
            MatchStatus::Confirmed => write!(f, "confirmed"),
            MatchStatus::Rejected => write!(f, "rejected"),
            MatchStatus::Expired => write!(f, "expired"),
            MatchStatus::Claimed => write!(f, "claimed"),
        }
    }
}

impl Default for MatchStatus {
    fn default() -> Self {
        MatchStatus::Pending
    }
}

impl MatchStatus {
    pub fn is_pending(&self) -> bool {
        matches!(self, MatchStatus::Pending)
    }

    pub fn is_confirmed(&self) -> bool {
        matches!(self, MatchStatus::Confirmed)
    }

    pub fn is_rejected(&self) -> bool {
        matches!(self, MatchStatus::Rejected)
    }

    pub fn is_expired(&self) -> bool {
        matches!(self, MatchStatus::Expired)
    }

    pub fn is_claimed(&self) -> bool {
        matches!(self, MatchStatus::Claimed)
    }

    pub fn can_confirm(&self) -> bool {
        matches!(self, MatchStatus::Pending)
    }

    pub fn can_reject(&self) -> bool {
        matches!(self, MatchStatus::Pending)
    }

    pub fn can_claim(&self) -> bool {
        matches!(self, MatchStatus::Confirmed)
    }
}