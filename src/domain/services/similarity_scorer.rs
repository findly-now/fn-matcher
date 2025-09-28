use crate::domain::value_objects::{ConfidenceScore, Location, LocationProximity, MatchReason};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostMetadata {
    pub id: String,
    pub title: String,
    pub description: String,
    pub location: Location,
    pub tags: Vec<String>,
    pub colors: Vec<String>,
    pub objects: Vec<DetectedObject>,
    pub scene: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedObject {
    pub name: String,
    pub confidence: f64,
    pub bounding_box: Option<BoundingBox>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoundingBox {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimilarityScore {
    pub overall_score: ConfidenceScore,
    pub location_score: f64,
    pub visual_score: f64,
    pub text_score: f64,
    pub temporal_score: f64,
    pub match_reasons: MatchReason,
}

pub struct SimilarityScorer {
    location_weight: f64,
    visual_weight: f64,
    text_weight: f64,
    temporal_weight: f64,
}

impl Default for SimilarityScorer {
    fn default() -> Self {
        Self {
            location_weight: 0.40, // 40% weight for location proximity
            visual_weight: 0.35,   // 35% weight for visual similarity
            text_weight: 0.15,     // 15% weight for text similarity
            temporal_weight: 0.10, // 10% weight for temporal proximity
        }
    }
}

impl SimilarityScorer {
    pub fn new(
        location_weight: f64,
        visual_weight: f64,
        text_weight: f64,
        temporal_weight: f64,
    ) -> Self {
        let total = location_weight + visual_weight + text_weight + temporal_weight;
        Self {
            location_weight: location_weight / total,
            visual_weight: visual_weight / total,
            text_weight: text_weight / total,
            temporal_weight: temporal_weight / total,
        }
    }

    pub fn calculate_similarity(&self, lost_post: &PostMetadata, found_post: &PostMetadata) -> SimilarityScore {
        let location_proximity = LocationProximity::calculate(&lost_post.location, &found_post.location);
        let location_score = location_proximity.proximity_score;

        let visual_score = self.calculate_visual_similarity(lost_post, found_post);
        let text_score = self.calculate_text_similarity(lost_post, found_post);
        let temporal_score = self.calculate_temporal_similarity(lost_post, found_post);

        let overall_raw_score = (location_score * self.location_weight)
            + (visual_score * self.visual_weight)
            + (text_score * self.text_weight)
            + (temporal_score * self.temporal_weight);

        let overall_score = ConfidenceScore::new(overall_raw_score.min(1.0).max(0.0))
            .unwrap_or(ConfidenceScore::ZERO);

        let match_reasons = self.generate_match_reasons(
            lost_post,
            found_post,
            &location_proximity,
            visual_score,
            text_score,
            temporal_score,
        );

        SimilarityScore {
            overall_score,
            location_score,
            visual_score,
            text_score,
            temporal_score,
            match_reasons,
        }
    }

    fn calculate_visual_similarity(&self, lost_post: &PostMetadata, found_post: &PostMetadata) -> f64 {
        let tag_similarity = self.calculate_tag_similarity(&lost_post.tags, &found_post.tags);
        let color_similarity = self.calculate_color_similarity(&lost_post.colors, &found_post.colors);
        let object_similarity = self.calculate_object_similarity(&lost_post.objects, &found_post.objects);
        let scene_similarity = self.calculate_scene_similarity(&lost_post.scene, &found_post.scene);

        (tag_similarity * 0.4) + (color_similarity * 0.3) + (object_similarity * 0.2) + (scene_similarity * 0.1)
    }

    fn calculate_text_similarity(&self, lost_post: &PostMetadata, found_post: &PostMetadata) -> f64 {
        let title_similarity = self.calculate_string_similarity(&lost_post.title, &found_post.title);
        let desc_similarity = self.calculate_string_similarity(&lost_post.description, &found_post.description);

        (title_similarity * 0.6) + (desc_similarity * 0.4)
    }

    fn calculate_temporal_similarity(&self, lost_post: &PostMetadata, found_post: &PostMetadata) -> f64 {
        let time_diff = (found_post.created_at - lost_post.created_at).num_hours().abs() as f64;

        let hours_decay = time_diff / 24.0;
        (-hours_decay / 7.0).exp()
    }

    fn calculate_tag_similarity(&self, tags1: &[String], tags2: &[String]) -> f64 {
        if tags1.is_empty() && tags2.is_empty() {
            return 0.5;
        }

        let set1: HashSet<&String> = tags1.iter().collect();
        let set2: HashSet<&String> = tags2.iter().collect();

        let intersection = set1.intersection(&set2).count();
        let union = set1.union(&set2).count();

        if union == 0 {
            0.0
        } else {
            intersection as f64 / union as f64
        }
    }

    fn calculate_color_similarity(&self, colors1: &[String], colors2: &[String]) -> f64 {
        if colors1.is_empty() && colors2.is_empty() {
            return 0.5;
        }

        let set1: HashSet<&String> = colors1.iter().collect();
        let set2: HashSet<&String> = colors2.iter().collect();

        let intersection = set1.intersection(&set2).count();
        let union = set1.union(&set2).count();

        if union == 0 {
            0.0
        } else {
            intersection as f64 / union as f64
        }
    }

    fn calculate_object_similarity(&self, objects1: &[DetectedObject], objects2: &[DetectedObject]) -> f64 {
        if objects1.is_empty() && objects2.is_empty() {
            return 0.5;
        }

        let names1: HashSet<&String> = objects1.iter().map(|obj| &obj.name).collect();
        let names2: HashSet<&String> = objects2.iter().map(|obj| &obj.name).collect();

        let intersection = names1.intersection(&names2).count();
        let union = names1.union(&names2).count();

        if union == 0 {
            0.0
        } else {
            let base_similarity = intersection as f64 / union as f64;

            let avg_confidence1 = objects1.iter().map(|obj| obj.confidence).sum::<f64>() / objects1.len() as f64;
            let avg_confidence2 = objects2.iter().map(|obj| obj.confidence).sum::<f64>() / objects2.len() as f64;
            let confidence_boost = (avg_confidence1 + avg_confidence2) / 2.0;

            base_similarity * confidence_boost
        }
    }

    fn calculate_scene_similarity(&self, scene1: &Option<String>, scene2: &Option<String>) -> f64 {
        match (scene1, scene2) {
            (Some(s1), Some(s2)) if s1 == s2 => 1.0,
            (Some(_), Some(_)) => 0.2,
            (None, None) => 0.5,
            _ => 0.3,
        }
    }

    fn calculate_string_similarity(&self, str1: &str, str2: &str) -> f64 {
        if str1.is_empty() && str2.is_empty() {
            return 1.0;
        }

        let words1: HashSet<&str> = str1.to_lowercase().split_whitespace().collect();
        let words2: HashSet<&str> = str2.to_lowercase().split_whitespace().collect();

        let intersection = words1.intersection(&words2).count();
        let union = words1.union(&words2).count();

        if union == 0 {
            0.0
        } else {
            intersection as f64 / union as f64
        }
    }

    fn generate_match_reasons(
        &self,
        lost_post: &PostMetadata,
        found_post: &PostMetadata,
        location_proximity: &LocationProximity,
        visual_score: f64,
        text_score: f64,
        temporal_score: f64,
    ) -> MatchReason {
        let mut reasons = MatchReason::new();

        if location_proximity.is_within_radius() {
            let mut location_reason = MatchReason::location_proximity(
                location_proximity.distance_meters,
                location_proximity.radius_overlap,
            );
            reasons.merge(location_reason);
        }

        if visual_score > 0.5 {
            let common_tags: Vec<String> = lost_post
                .tags
                .iter()
                .filter(|tag| found_post.tags.contains(tag))
                .cloned()
                .collect();

            if !common_tags.is_empty() {
                let tag_reason = MatchReason::tag_matching(common_tags, visual_score);
                reasons.merge(tag_reason);
            }

            let common_colors: Vec<String> = lost_post
                .colors
                .iter()
                .filter(|color| found_post.colors.contains(color))
                .cloned()
                .collect();

            if !common_colors.is_empty() {
                let color_reason = MatchReason::color_similarity(common_colors, visual_score);
                reasons.merge(color_reason);
            }

            let common_objects: Vec<String> = lost_post
                .objects
                .iter()
                .filter(|obj1| found_post.objects.iter().any(|obj2| obj1.name == obj2.name))
                .map(|obj| obj.name.clone())
                .collect();

            if !common_objects.is_empty() {
                let confidence_scores: Vec<f64> = lost_post
                    .objects
                    .iter()
                    .filter(|obj1| found_post.objects.iter().any(|obj2| obj1.name == obj2.name))
                    .map(|obj| obj.confidence)
                    .collect();

                let object_reason = MatchReason::object_matching(common_objects, confidence_scores);
                reasons.merge(object_reason);
            }
        }

        if text_score > 0.3 {
            let matching_words = self.extract_matching_words(&lost_post.title, &found_post.title);
            if !matching_words.is_empty() {
                let text_reason = MatchReason::text_similarity(text_score, matching_words);
                reasons.merge(text_reason);
            }
        }

        if temporal_score > 0.8 {
            let time_diff = (found_post.created_at - lost_post.created_at).num_hours().abs() as f64;
            let temporal_reason = MatchReason::temporal_proximity(time_diff);
            reasons.merge(temporal_reason);
        }

        reasons
    }

    fn extract_matching_words(&self, str1: &str, str2: &str) -> Vec<String> {
        let words1: HashSet<&str> = str1.to_lowercase().split_whitespace().collect();
        let words2: HashSet<&str> = str2.to_lowercase().split_whitespace().collect();

        words1
            .intersection(&words2)
            .map(|word| word.to_string())
            .collect()
    }
}