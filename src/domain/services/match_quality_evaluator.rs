use crate::domain::value_objects::ConfidenceScore;
use crate::infrastructure::config::ConfidenceThresholds;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum MatchQuality {
    High,    // 0.85+ - Auto-notify, high priority
    Medium,  // 0.70+ - Surface in UI, manual review
    Low,     // 0.50+ - Store but don't surface
    Discard, // <0.30 - Don't store
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchAction {
    pub quality: MatchQuality,
    pub should_notify: bool,
    pub should_surface: bool,
    pub should_store: bool,
    pub priority_level: u8, // 1-5, where 5 is highest priority
    pub reason: String,
}

pub struct MatchQualityEvaluator {
    thresholds: ConfidenceThresholds,
}

impl MatchQualityEvaluator {
    pub fn new(thresholds: ConfidenceThresholds) -> Self {
        Self { thresholds }
    }

    pub fn evaluate_match(&self, confidence: &ConfidenceScore) -> MatchAction {
        let score = confidence.value();

        if score >= self.thresholds.auto_notify {
            MatchAction {
                quality: MatchQuality::High,
                should_notify: true,
                should_surface: true,
                should_store: true,
                priority_level: 5,
                reason: format!(
                    "High confidence match ({:.2}) - automatically notify both parties",
                    score
                ),
            }
        } else if score >= self.thresholds.surface_match {
            MatchAction {
                quality: MatchQuality::Medium,
                should_notify: false,
                should_surface: true,
                should_store: true,
                priority_level: 3,
                reason: format!(
                    "Medium confidence match ({:.2}) - surface in UI for user review",
                    score
                ),
            }
        } else if score >= self.thresholds.human_review {
            MatchAction {
                quality: MatchQuality::Low,
                should_notify: false,
                should_surface: false,
                should_store: true,
                priority_level: 2,
                reason: format!(
                    "Low confidence match ({:.2}) - store for potential manual review",
                    score
                ),
            }
        } else if score >= self.thresholds.discard {
            MatchAction {
                quality: MatchQuality::Discard,
                should_notify: false,
                should_surface: false,
                should_store: false,
                priority_level: 1,
                reason: format!(
                    "Very low confidence match ({:.2}) - discard to avoid noise",
                    score
                ),
            }
        } else {
            MatchAction {
                quality: MatchQuality::Discard,
                should_notify: false,
                should_surface: false,
                should_store: false,
                priority_level: 0,
                reason: format!(
                    "Extremely low confidence match ({:.2}) - discard immediately",
                    score
                ),
            }
        }
    }

    pub fn should_process_match(&self, confidence: &ConfidenceScore) -> bool {
        confidence.value() >= self.thresholds.discard
    }

    pub fn get_notification_priority(&self, confidence: &ConfidenceScore) -> Option<u8> {
        let action = self.evaluate_match(confidence);
        if action.should_notify {
            Some(action.priority_level)
        } else {
            None
        }
    }

    pub fn requires_immediate_action(&self, confidence: &ConfidenceScore) -> bool {
        confidence.value() >= self.thresholds.auto_notify
    }

    pub fn get_match_category(&self, confidence: &ConfidenceScore) -> MatchQuality {
        self.evaluate_match(confidence).quality
    }

    pub fn get_user_facing_description(&self, confidence: &ConfidenceScore) -> String {
        let score = confidence.value();

        if score >= self.thresholds.auto_notify {
            "Excellent match - we're confident this is your item!".to_string()
        } else if score >= self.thresholds.surface_match {
            "Good match - this could be your item, please review".to_string()
        } else if score >= self.thresholds.human_review {
            "Possible match - check if this looks familiar".to_string()
        } else {
            "Low confidence match - unlikely to be your item".to_string()
        }
    }

    pub fn get_confidence_level_name(&self, confidence: &ConfidenceScore) -> &'static str {
        let score = confidence.value();

        if score >= self.thresholds.auto_notify {
            "High"
        } else if score >= self.thresholds.surface_match {
            "Medium"
        } else if score >= self.thresholds.human_review {
            "Low"
        } else {
            "Very Low"
        }
    }

    pub fn estimate_false_positive_rate(&self, confidence: &ConfidenceScore) -> f64 {
        let score = confidence.value();

        // Empirical estimates based on confidence scores
        // These would be tuned based on actual data
        if score >= 0.95 {
            0.02 // 2% false positive rate for very high confidence
        } else if score >= self.thresholds.auto_notify {
            0.05 // 5% false positive rate for auto-notify threshold
        } else if score >= self.thresholds.surface_match {
            0.15 // 15% false positive rate for surface threshold
        } else if score >= self.thresholds.human_review {
            0.35 // 35% false positive rate for human review threshold
        } else {
            0.70 // 70% false positive rate for low confidence
        }
    }

    pub fn get_recommended_user_action(&self, confidence: &ConfidenceScore) -> String {
        let score = confidence.value();

        if score >= self.thresholds.auto_notify {
            "Contact the finder immediately - this is very likely your item!".to_string()
        } else if score >= self.thresholds.surface_match {
            "Review the photos and details carefully, then contact if it matches".to_string()
        } else if score >= self.thresholds.human_review {
            "Take a look when you have time - it might be worth checking".to_string()
        } else {
            "This is probably not your item, but you can check if curious".to_string()
        }
    }
}

impl Default for MatchQualityEvaluator {
    fn default() -> Self {
        Self::new(ConfidenceThresholds {
            auto_notify: 0.85,
            surface_match: 0.70,
            human_review: 0.50,
            discard: 0.30,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_high_confidence_evaluation() {
        let evaluator = MatchQualityEvaluator::default();
        let confidence = ConfidenceScore::new(0.90).unwrap();

        let action = evaluator.evaluate_match(&confidence);

        assert_eq!(action.quality, MatchQuality::High);
        assert!(action.should_notify);
        assert!(action.should_surface);
        assert!(action.should_store);
        assert_eq!(action.priority_level, 5);
    }

    #[test]
    fn test_medium_confidence_evaluation() {
        let evaluator = MatchQualityEvaluator::default();
        let confidence = ConfidenceScore::new(0.75).unwrap();

        let action = evaluator.evaluate_match(&confidence);

        assert_eq!(action.quality, MatchQuality::Medium);
        assert!(!action.should_notify);
        assert!(action.should_surface);
        assert!(action.should_store);
        assert_eq!(action.priority_level, 3);
    }

    #[test]
    fn test_low_confidence_evaluation() {
        let evaluator = MatchQualityEvaluator::default();
        let confidence = ConfidenceScore::new(0.55).unwrap();

        let action = evaluator.evaluate_match(&confidence);

        assert_eq!(action.quality, MatchQuality::Low);
        assert!(!action.should_notify);
        assert!(!action.should_surface);
        assert!(action.should_store);
        assert_eq!(action.priority_level, 2);
    }

    #[test]
    fn test_discard_confidence_evaluation() {
        let evaluator = MatchQualityEvaluator::default();
        let confidence = ConfidenceScore::new(0.25).unwrap();

        let action = evaluator.evaluate_match(&confidence);

        assert_eq!(action.quality, MatchQuality::Discard);
        assert!(!action.should_notify);
        assert!(!action.should_surface);
        assert!(!action.should_store);
        assert_eq!(action.priority_level, 0);
    }

    #[test]
    fn test_immediate_action_detection() {
        let evaluator = MatchQualityEvaluator::default();

        let high_confidence = ConfidenceScore::new(0.90).unwrap();
        let medium_confidence = ConfidenceScore::new(0.75).unwrap();

        assert!(evaluator.requires_immediate_action(&high_confidence));
        assert!(!evaluator.requires_immediate_action(&medium_confidence));
    }

    #[test]
    fn test_user_facing_descriptions() {
        let evaluator = MatchQualityEvaluator::default();

        let high_confidence = ConfidenceScore::new(0.90).unwrap();
        let description = evaluator.get_user_facing_description(&high_confidence);

        assert!(description.contains("Excellent match"));
        assert!(description.contains("confident"));
    }
}