use serde::{Deserialize, Serialize};
use std::fmt;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct ConfidenceScore(f64);

#[derive(Debug, Error)]
pub enum ConfidenceScoreError {
    #[error("Confidence score must be between 0.0 and 1.0, got: {0}")]
    InvalidRange(f64),
}

impl ConfidenceScore {
    pub fn new(value: f64) -> Result<Self, ConfidenceScoreError> {
        if !(0.0..=1.0).contains(&value) {
            return Err(ConfidenceScoreError::InvalidRange(value));
        }
        Ok(ConfidenceScore(value))
    }

    pub fn value(&self) -> f64 {
        self.0
    }

    pub fn as_percentage(&self) -> u8 {
        (self.0 * 100.0).round() as u8
    }

    pub fn is_high(&self) -> bool {
        self.0 >= 0.8
    }

    pub fn is_medium(&self) -> bool {
        (0.5..0.8).contains(&self.0)
    }

    pub fn is_low(&self) -> bool {
        self.0 < 0.5
    }

    pub fn confidence_level(&self) -> ConfidenceLevel {
        match self.0 {
            x if x >= 0.8 => ConfidenceLevel::High,
            x if x >= 0.5 => ConfidenceLevel::Medium,
            _ => ConfidenceLevel::Low,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConfidenceLevel {
    Low,
    Medium,
    High,
}

impl fmt::Display for ConfidenceScore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.1}%", self.as_percentage())
    }
}

impl fmt::Display for ConfidenceLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfidenceLevel::Low => write!(f, "Low"),
            ConfidenceLevel::Medium => write!(f, "Medium"),
            ConfidenceLevel::High => write!(f, "High"),
        }
    }
}

// Constants for common confidence scores
impl ConfidenceScore {
    pub const ZERO: ConfidenceScore = ConfidenceScore(0.0);
    pub const LOW_THRESHOLD: ConfidenceScore = ConfidenceScore(0.3);
    pub const MEDIUM_THRESHOLD: ConfidenceScore = ConfidenceScore(0.5);
    pub const HIGH_THRESHOLD: ConfidenceScore = ConfidenceScore(0.8);
    pub const PERFECT: ConfidenceScore = ConfidenceScore(1.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_valid_confidence_score() {
        let score = ConfidenceScore::new(0.75).unwrap();
        assert_eq!(score.value(), 0.75);
        assert_eq!(score.as_percentage(), 75);
        assert!(score.is_medium());
    }

    #[test]
    fn test_invalid_confidence_score() {
        assert!(ConfidenceScore::new(-0.1).is_err());
        assert!(ConfidenceScore::new(1.1).is_err());
    }

    #[test]
    fn test_confidence_levels() {
        let low = ConfidenceScore::new(0.3).unwrap();
        let medium = ConfidenceScore::new(0.6).unwrap();
        let high = ConfidenceScore::new(0.9).unwrap();

        assert!(low.is_low());
        assert!(medium.is_medium());
        assert!(high.is_high());
    }
}