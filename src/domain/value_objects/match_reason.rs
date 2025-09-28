use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MatchReason {
    pub reasons: Vec<ReasonType>,
    pub details: HashMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReasonType {
    LocationProximity,
    VisualSimilarity,
    TextSimilarity,
    TagMatching,
    ColorSimilarity,
    ObjectMatching,
    SceneSimilarity,
    TemporalProximity,
}

impl MatchReason {
    pub fn new() -> Self {
        Self {
            reasons: Vec::new(),
            details: HashMap::new(),
        }
    }

    pub fn add_reason(&mut self, reason: ReasonType) {
        if !self.reasons.contains(&reason) {
            self.reasons.push(reason);
        }
    }

    pub fn add_detail(&mut self, key: String, value: serde_json::Value) {
        self.details.insert(key, value);
    }

    pub fn location_proximity(distance_meters: f64, radius_overlap: f64) -> Self {
        let mut reason = Self::new();
        reason.add_reason(ReasonType::LocationProximity);
        reason.add_detail("distance_meters".to_string(), serde_json::json!(distance_meters));
        reason.add_detail("radius_overlap".to_string(), serde_json::json!(radius_overlap));
        reason
    }

    pub fn visual_similarity(similarity_score: f64, matching_tags: Vec<String>) -> Self {
        let mut reason = Self::new();
        reason.add_reason(ReasonType::VisualSimilarity);
        reason.add_detail("similarity_score".to_string(), serde_json::json!(similarity_score));
        reason.add_detail("matching_tags".to_string(), serde_json::json!(matching_tags));
        reason
    }

    pub fn text_similarity(similarity_score: f64, matching_terms: Vec<String>) -> Self {
        let mut reason = Self::new();
        reason.add_reason(ReasonType::TextSimilarity);
        reason.add_detail("similarity_score".to_string(), serde_json::json!(similarity_score));
        reason.add_detail("matching_terms".to_string(), serde_json::json!(matching_terms));
        reason
    }

    pub fn tag_matching(common_tags: Vec<String>, tag_similarity: f64) -> Self {
        let mut reason = Self::new();
        reason.add_reason(ReasonType::TagMatching);
        reason.add_detail("common_tags".to_string(), serde_json::json!(common_tags));
        reason.add_detail("tag_similarity".to_string(), serde_json::json!(tag_similarity));
        reason
    }

    pub fn color_similarity(matching_colors: Vec<String>, similarity_score: f64) -> Self {
        let mut reason = Self::new();
        reason.add_reason(ReasonType::ColorSimilarity);
        reason.add_detail("matching_colors".to_string(), serde_json::json!(matching_colors));
        reason.add_detail("similarity_score".to_string(), serde_json::json!(similarity_score));
        reason
    }

    pub fn object_matching(matching_objects: Vec<String>, confidence_scores: Vec<f64>) -> Self {
        let mut reason = Self::new();
        reason.add_reason(ReasonType::ObjectMatching);
        reason.add_detail("matching_objects".to_string(), serde_json::json!(matching_objects));
        reason.add_detail("confidence_scores".to_string(), serde_json::json!(confidence_scores));
        reason
    }

    pub fn temporal_proximity(time_diff_hours: f64) -> Self {
        let mut reason = Self::new();
        reason.add_reason(ReasonType::TemporalProximity);
        reason.add_detail("time_diff_hours".to_string(), serde_json::json!(time_diff_hours));
        reason
    }

    pub fn merge(&mut self, other: MatchReason) {
        for reason in other.reasons {
            self.add_reason(reason);
        }
        for (key, value) in other.details {
            self.details.insert(key, value);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.reasons.is_empty()
    }

    pub fn has_reason(&self, reason_type: &ReasonType) -> bool {
        self.reasons.contains(reason_type)
    }

    pub fn primary_reason(&self) -> Option<&ReasonType> {
        self.reasons.first()
    }
}

impl Default for MatchReason {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for ReasonType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReasonType::LocationProximity => write!(f, "Location Proximity"),
            ReasonType::VisualSimilarity => write!(f, "Visual Similarity"),
            ReasonType::TextSimilarity => write!(f, "Text Similarity"),
            ReasonType::TagMatching => write!(f, "Tag Matching"),
            ReasonType::ColorSimilarity => write!(f, "Color Similarity"),
            ReasonType::ObjectMatching => write!(f, "Object Matching"),
            ReasonType::SceneSimilarity => write!(f, "Scene Similarity"),
            ReasonType::TemporalProximity => write!(f, "Temporal Proximity"),
        }
    }
}

impl fmt::Display for MatchReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.reasons.is_empty() {
            write!(f, "No specific reasons")
        } else {
            let reason_strs: Vec<String> = self.reasons.iter().map(|r| r.to_string()).collect();
            write!(f, "{}", reason_strs.join(", "))
        }
    }
}