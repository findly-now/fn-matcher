use crate::domain::entities::{Match, MatchError};
use crate::domain::errors::RepositoryError;
use crate::domain::services::{PostMetadata, SimilarityScorer, SimilarityScore, MatchQualityEvaluator, MatchAction, MatchQuality};
use crate::domain::value_objects::ConfidenceScore;
use crate::infrastructure::config::ConfidenceThresholds;
use async_trait::async_trait;
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct MatchingRule {
    pub id: String,
    pub name: String,
    pub min_confidence_threshold: ConfidenceScore,
    pub max_distance_meters: f64,
    pub max_age_hours: i64,
    pub enabled: bool,
    pub weights: MatchingWeights,
}

#[derive(Debug, Clone)]
pub struct MatchingWeights {
    pub location_weight: f64,
    pub visual_weight: f64,
    pub text_weight: f64,
    pub temporal_weight: f64,
}

impl Default for MatchingWeights {
    fn default() -> Self {
        Self {
            location_weight: 0.40,
            visual_weight: 0.35,
            text_weight: 0.15,
            temporal_weight: 0.10,
        }
    }
}

impl Default for MatchingRule {
    fn default() -> Self {
        Self {
            id: "default".to_string(),
            name: "Default Matching Rule".to_string(),
            min_confidence_threshold: ConfidenceScore::new(0.5).unwrap(),
            max_distance_meters: 5000.0, // 5km
            max_age_hours: 168, // 7 days
            enabled: true,
            weights: MatchingWeights::default(),
        }
    }
}

#[derive(Debug)]
pub struct MatchCandidate {
    pub lost_post: PostMetadata,
    pub found_post: PostMetadata,
    pub similarity: SimilarityScore,
}

#[async_trait]
pub trait PostRepository: Send + Sync {
    async fn get_active_lost_posts(&self) -> Result<Vec<PostMetadata>, RepositoryError>;
    async fn get_active_found_posts(&self) -> Result<Vec<PostMetadata>, RepositoryError>;
    async fn get_posts_near_location(
        &self,
        latitude: f64,
        longitude: f64,
        radius_meters: f64,
    ) -> Result<Vec<PostMetadata>, RepositoryError>;
    async fn get_post_by_id(&self, id: &str) -> Result<Option<PostMetadata>, RepositoryError>;
    async fn get_by_id(&self, id: Uuid) -> Result<Option<PostMetadata>, RepositoryError>;
}

#[async_trait]
pub trait MatchRepository: Send + Sync {
    async fn save_match(&self, match_entity: &Match) -> Result<(), RepositoryError>;
    async fn save(&self, match_entity: &Match) -> Result<(), RepositoryError>;
    async fn get_existing_matches_for_posts(&self, post_ids: &[Uuid]) -> Result<Vec<Match>, RepositoryError>;
    async fn get_match_by_id(&self, match_id: &Uuid) -> Result<Option<Match>, RepositoryError>;
    async fn get_by_id(&self, match_id: Uuid) -> Result<Option<Match>, RepositoryError>;
    async fn get_by_status(&self, status: crate::domain::value_objects::MatchStatus) -> Result<Vec<Match>, RepositoryError>;
    async fn get_by_post_id(&self, post_id: Uuid) -> Result<Vec<Match>, RepositoryError>;
    async fn list_recent(&self, limit: usize) -> Result<Vec<Match>, RepositoryError>;
    async fn save_claim(&self, claim: &crate::domain::entities::Claim) -> Result<(), RepositoryError>;
    async fn get_claims_for_match(&self, match_id: Uuid) -> Result<Vec<crate::domain::entities::Claim>, RepositoryError>;
}

pub struct MatchingEngine {
    similarity_scorer: SimilarityScorer,
    matching_rules: HashMap<String, MatchingRule>,
    quality_evaluator: MatchQualityEvaluator,
}

impl MatchingEngine {
    pub fn new() -> Self {
        let mut rules = HashMap::new();
        rules.insert("default".to_string(), MatchingRule::default());

        Self {
            similarity_scorer: SimilarityScorer::default(),
            matching_rules: rules,
            quality_evaluator: MatchQualityEvaluator::default(),
        }
    }

    pub fn with_rules(rules: Vec<MatchingRule>) -> Self {
        let mut rule_map = HashMap::new();
        for rule in rules {
            rule_map.insert(rule.id.clone(), rule);
        }

        Self {
            similarity_scorer: SimilarityScorer::default(),
            matching_rules: rule_map,
            quality_evaluator: MatchQualityEvaluator::default(),
        }
    }

    pub fn with_weights(
        location_weight: f64,
        visual_weight: f64,
        text_weight: f64,
        temporal_weight: f64,
    ) -> Self {
        let mut rules = HashMap::new();
        rules.insert("default".to_string(), MatchingRule::default());

        Self {
            similarity_scorer: SimilarityScorer::new(
                location_weight,
                visual_weight,
                text_weight,
                temporal_weight,
            ),
            matching_rules: rules,
            quality_evaluator: MatchQualityEvaluator::default(),
        }
    }

    pub fn with_thresholds(thresholds: ConfidenceThresholds) -> Self {
        let mut rules = HashMap::new();
        rules.insert("default".to_string(), MatchingRule::default());

        Self {
            similarity_scorer: SimilarityScorer::default(),
            matching_rules: rules,
            quality_evaluator: MatchQualityEvaluator::new(thresholds),
        }
    }

    pub fn with_weights_and_thresholds(
        location_weight: f64,
        visual_weight: f64,
        text_weight: f64,
        temporal_weight: f64,
        thresholds: ConfidenceThresholds,
    ) -> Self {
        let mut rules = HashMap::new();
        rules.insert("default".to_string(), MatchingRule::default());

        Self {
            similarity_scorer: SimilarityScorer::new(
                location_weight,
                visual_weight,
                text_weight,
                temporal_weight,
            ),
            matching_rules: rules,
            quality_evaluator: MatchQualityEvaluator::new(thresholds),
        }
    }

    pub async fn find_matches_for_post(
        &self,
        post: &PostMetadata,
        post_repo: &dyn PostRepository,
        match_repo: &dyn MatchRepository,
    ) -> Result<Vec<(Match, MatchAction)>, MatchingError> {
        let candidates = if self.is_lost_post(post) {
            self.find_found_post_candidates(post, post_repo).await?
        } else {
            self.find_lost_post_candidates(post, post_repo).await?
        };

        let post_ids: Vec<Uuid> = candidates
            .iter()
            .map(|c| {
                if self.is_lost_post(post) {
                    Uuid::parse_str(&c.found_post.id).unwrap_or_default()
                } else {
                    Uuid::parse_str(&c.lost_post.id).unwrap_or_default()
                }
            })
            .collect();

        let existing_matches = match_repo.get_existing_matches_for_posts(&post_ids).await
            .map_err(MatchingError::Repository)?;

        let filtered_candidates = self.filter_existing_matches(candidates, &existing_matches);

        let mut matches_with_actions = Vec::new();
        for candidate in filtered_candidates {
            if let Some((match_entity, action)) = self.evaluate_candidate(candidate)? {
                matches_with_actions.push((match_entity, action));
            }
        }

        // Sort by confidence score (highest first)
        matches_with_actions.sort_by(|a, b| {
            b.0.confidence_score().value()
                .partial_cmp(&a.0.confidence_score().value())
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        Ok(matches_with_actions)
    }

    async fn find_lost_post_candidates(
        &self,
        found_post: &PostMetadata,
        post_repo: &dyn PostRepository,
    ) -> Result<Vec<MatchCandidate>, MatchingError> {
        let nearby_lost_posts = post_repo
            .get_posts_near_location(
                found_post.location.latitude,
                found_post.location.longitude,
                self.get_max_search_radius(),
            )
            .await
            .map_err(MatchingError::Repository)?;

        let candidates: Vec<MatchCandidate> = nearby_lost_posts
            .into_iter()
            .filter(|lost_post| self.passes_temporal_filter(lost_post, found_post))
            .map(|lost_post| {
                let similarity = self.similarity_scorer.calculate_similarity(&lost_post, found_post);
                MatchCandidate {
                    lost_post,
                    found_post: found_post.clone(),
                    similarity,
                }
            })
            .collect();

        Ok(candidates)
    }

    async fn find_found_post_candidates(
        &self,
        lost_post: &PostMetadata,
        post_repo: &dyn PostRepository,
    ) -> Result<Vec<MatchCandidate>, MatchingError> {
        let nearby_found_posts = post_repo
            .get_posts_near_location(
                lost_post.location.latitude,
                lost_post.location.longitude,
                self.get_max_search_radius(),
            )
            .await
            .map_err(MatchingError::Repository)?;

        let candidates: Vec<MatchCandidate> = nearby_found_posts
            .into_iter()
            .filter(|found_post| self.passes_temporal_filter(lost_post, found_post))
            .map(|found_post| {
                let similarity = self.similarity_scorer.calculate_similarity(lost_post, &found_post);
                MatchCandidate {
                    lost_post: lost_post.clone(),
                    found_post,
                    similarity,
                }
            })
            .collect();

        Ok(candidates)
    }

    fn evaluate_candidate(&self, candidate: MatchCandidate) -> Result<Option<(Match, MatchAction)>, MatchingError> {
        for rule in self.matching_rules.values() {
            if !rule.enabled {
                continue;
            }

            if !self.passes_rule(&candidate, rule) {
                continue;
            }

            // Evaluate match quality using the confidence thresholds
            let action = self.quality_evaluator.evaluate_match(&candidate.similarity.overall_score);

            // Only proceed if the match should be stored
            if !action.should_store {
                return Ok(None);
            }

            let lost_post_id = Uuid::parse_str(&candidate.lost_post.id)
                .map_err(|_| MatchingError::InvalidPostId(candidate.lost_post.id.clone()))?;

            let found_post_id = Uuid::parse_str(&candidate.found_post.id)
                .map_err(|_| MatchingError::InvalidPostId(candidate.found_post.id.clone()))?;

            let reporter_id = format!("user-{}", &candidate.lost_post.id[..8]);
            let finder_id = format!("user-{}", &candidate.found_post.id[..8]);

            let match_entity = Match::new(
                lost_post_id,
                found_post_id,
                reporter_id,
                finder_id,
                candidate.similarity.overall_score,
                candidate.similarity.match_reasons,
            );

            return Ok(Some((match_entity, action)));
        }

        Ok(None)
    }

    fn passes_rule(&self, candidate: &MatchCandidate, rule: &MatchingRule) -> bool {
        if candidate.similarity.overall_score.value() < rule.min_confidence_threshold.value() {
            return false;
        }

        if candidate.similarity.location_score == 0.0 {
            return false;
        }

        let age_hours = (candidate.found_post.created_at - candidate.lost_post.created_at)
            .num_hours()
            .abs();

        if age_hours > rule.max_age_hours {
            return false;
        }

        true
    }

    fn passes_temporal_filter(&self, lost_post: &PostMetadata, found_post: &PostMetadata) -> bool {
        let age_hours = (found_post.created_at - lost_post.created_at).num_hours().abs();
        age_hours <= self.get_max_age_hours()
    }

    fn filter_existing_matches(
        &self,
        candidates: Vec<MatchCandidate>,
        existing_matches: &[Match],
    ) -> Vec<MatchCandidate> {
        candidates
            .into_iter()
            .filter(|candidate| {
                let lost_id = Uuid::parse_str(&candidate.lost_post.id).unwrap_or_default();
                let found_id = Uuid::parse_str(&candidate.found_post.id).unwrap_or_default();

                !existing_matches.iter().any(|existing| {
                    existing.lost_post_id() == lost_id && existing.found_post_id() == found_id
                })
            })
            .collect()
    }

    fn is_lost_post(&self, post: &PostMetadata) -> bool {
        let content = format!("{} {}", post.title, post.description).to_lowercase();
        content.contains("lost") || content.contains("missing") || content.contains("misplaced") ||
        content.contains("looking for") || content.contains("searching for") || content.contains("can't find")
    }

    fn get_max_search_radius(&self) -> f64 {
        self.matching_rules
            .values()
            .filter(|rule| rule.enabled)
            .map(|rule| rule.max_distance_meters)
            .max_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
            .unwrap_or(5000.0)
    }

    fn get_max_age_hours(&self) -> i64 {
        self.matching_rules
            .values()
            .filter(|rule| rule.enabled)
            .map(|rule| rule.max_age_hours)
            .max()
            .unwrap_or(168)
    }

    pub fn add_rule(&mut self, rule: MatchingRule) {
        self.matching_rules.insert(rule.id.clone(), rule);
    }

    pub fn remove_rule(&mut self, rule_id: &str) {
        self.matching_rules.remove(rule_id);
    }

    pub fn get_rule(&self, rule_id: &str) -> Option<&MatchingRule> {
        self.matching_rules.get(rule_id)
    }

    pub fn list_rules(&self) -> Vec<&MatchingRule> {
        self.matching_rules.values().collect()
    }

    /// Get match quality for a given confidence score
    pub fn get_match_quality(&self, confidence: &ConfidenceScore) -> MatchQuality {
        self.quality_evaluator.get_match_category(confidence)
    }

    /// Determine if a match requires immediate notification
    pub fn requires_immediate_notification(&self, confidence: &ConfidenceScore) -> bool {
        self.quality_evaluator.requires_immediate_action(confidence)
    }

    /// Get user-facing description for match quality
    pub fn get_match_description(&self, confidence: &ConfidenceScore) -> String {
        self.quality_evaluator.get_user_facing_description(confidence)
    }

    /// Get recommended action for a user based on match confidence
    pub fn get_recommended_action(&self, confidence: &ConfidenceScore) -> String {
        self.quality_evaluator.get_recommended_user_action(confidence)
    }

    /// Estimate false positive rate for a match
    pub fn estimate_false_positive_rate(&self, confidence: &ConfidenceScore) -> f64 {
        self.quality_evaluator.estimate_false_positive_rate(confidence)
    }
}

impl Default for MatchingEngine {
    fn default() -> Self {
        Self::new()
    }
}

/// Result of a matching operation including both the match and recommended action
#[derive(Debug, Clone)]
pub struct MatchResult {
    pub match_entity: Match,
    pub action: MatchAction,
    pub explanations: Vec<String>,
}

impl MatchResult {
    pub fn new(match_entity: Match, action: MatchAction) -> Self {
        let explanations = vec![
            format!("Confidence: {:.2}%", match_entity.confidence_score().value() * 100.0),
            action.reason.clone(),
        ];

        Self {
            match_entity,
            action,
            explanations,
        }
    }

    pub fn should_notify_user(&self) -> bool {
        self.action.should_notify
    }

    pub fn should_surface_in_ui(&self) -> bool {
        self.action.should_surface
    }

    pub fn priority_level(&self) -> u8 {
        self.action.priority_level
    }
}

#[derive(Debug, thiserror::Error)]
pub enum MatchingError {
    #[error("Repository error: {0}")]
    Repository(#[from] RepositoryError),

    #[error("Invalid post ID: {0}")]
    InvalidPostId(String),

    #[error("Match creation error: {0}")]
    MatchCreation(#[from] MatchError),

    #[error("No matching rules defined")]
    NoMatchingRules,

    #[error("Invalid matching configuration: {0}")]
    InvalidConfiguration(String),
}