use crate::application::anti_corruption::EventTranslator;
use crate::application::event_handlers::PostCreatedHandler;
use crate::domain::services::{MatchingEngine, PostRepository, MatchRepository, PostMetadata, MatchAction};
use crate::infrastructure::kafka::events::PostEnhancedEvent;
use crate::infrastructure::kafka::producer::KafkaEventProducer;
use anyhow::Result;
use std::sync::Arc;
use tracing::{debug, error, info, instrument, warn};
use uuid::Uuid;

pub struct PostEnhancedHandler {
    matching_engine: Arc<MatchingEngine>,
    post_repository: Arc<dyn PostRepository>,
    match_repository: Arc<dyn MatchRepository>,
    event_producer: Arc<KafkaEventProducer>,
    event_translator: EventTranslator,
}

impl PostEnhancedHandler {
    pub fn new(
        matching_engine: Arc<MatchingEngine>,
        post_repository: Arc<dyn PostRepository>,
        match_repository: Arc<dyn MatchRepository>,
        event_producer: Arc<KafkaEventProducer>,
    ) -> Self {
        Self {
            matching_engine,
            post_repository,
            match_repository,
            event_producer,
            event_translator: EventTranslator::new(),
        }
    }

    #[instrument(skip(self, event, post_created_handler), fields(post_id = %event.data.post_id))]
    pub async fn handle(
        &self,
        event: PostEnhancedEvent,
        post_created_handler: &mut PostCreatedHandler,
    ) -> Result<()> {
        info!("Handling PostEnhanced event for post {}", event.data.post_id);

        // Get the cached post from PostCreatedHandler
        let post_id_str = event.data.post_id.to_string();
        let mut post_metadata = match post_created_handler.get_cached_post(&post_id_str) {
            Some(cached_post) => {
                debug!("Found cached post metadata for {}", post_id_str);
                cached_post.clone()
            }
            None => {
                // Post not in cache, try to fetch from repository
                warn!("Post {} not found in cache, fetching from repository", post_id_str);
                match self.post_repository.get_post_by_id(&post_id_str).await {
                    Ok(Some(post)) => post,
                    Ok(None) => {
                        error!("Post {} not found in repository", post_id_str);
                        return Err(anyhow::anyhow!("Post not found: {}", post_id_str));
                    }
                    Err(e) => {
                        error!("Failed to fetch post {} from repository: {}", post_id_str, e);
                        return Err(anyhow::anyhow!("Repository error: {}", e));
                    }
                }
            }
        };

        if let Err(e) = self.event_translator.apply_post_enhancement(&event, &mut post_metadata) {
            error!("Failed to apply AI enhancement for post {}: {}", post_id_str, e);
            return Ok(());
        }

        post_created_handler.remove_from_cache(&post_id_str);

        // Perform enhanced matching with AI-enriched metadata
        self.process_enhanced_matching(&post_metadata, &event).await?;

        info!("Successfully processed PostEnhanced event for post {}", event.data.post_id);
        Ok(())
    }

    async fn process_enhanced_matching(
        &self,
        post_metadata: &PostMetadata,
        event: &PostEnhancedEvent,
    ) -> Result<()> {
        debug!("Processing enhanced matching for post {}", post_metadata.id);

        // Check if AI confidence is sufficient for matching
        if event.data.ai_confidence < 0.5 {
            warn!(
                "AI confidence too low ({:.2}) for reliable matching of post {}",
                event.data.ai_confidence, post_metadata.id
            );
            return Ok(());
        }

        match self
            .matching_engine
            .find_matches_for_post(
                post_metadata,
                self.post_repository.as_ref(),
                self.match_repository.as_ref(),
            )
            .await
        {
            Ok(matches_with_actions) => {
                info!(
                    "Found {} enhanced matches for post {} (AI confidence: {:.2})",
                    matches_with_actions.len(),
                    post_metadata.id,
                    event.data.ai_confidence
                );

                // Process enhanced matches with quality evaluation
                for (match_entity, action) in matches_with_actions {
                    // Check if this match already exists to avoid duplicates
                    if let Ok(existing_matches) = self
                        .match_repository
                        .get_existing_matches_for_posts(&[match_entity.lost_post_id(), match_entity.found_post_id()])
                        .await
                    {
                        if existing_matches.iter().any(|existing| {
                            existing.lost_post_id() == match_entity.lost_post_id()
                                && existing.found_post_id() == match_entity.found_post_id()
                        }) {
                            debug!(
                                "Enhanced match already exists for posts {} and {}, potentially updating if better",
                                match_entity.lost_post_id(), match_entity.found_post_id()
                            );
                            // Could implement match quality comparison and update if enhanced match is better
                            continue;
                        }
                    }

                    // Only process matches that should be stored
                    if !action.should_store {
                        debug!("Skipping enhanced match {} with confidence {:.2} - below storage threshold",
                              match_entity.id(), match_entity.confidence_score().value());
                        continue;
                    }

                    // Save the enhanced match
                    if let Err(e) = self.match_repository.save_match(&match_entity).await {
                        error!("Failed to save enhanced match {}: {}", match_entity.id(), e);
                        continue;
                    }

                    // Publish events based on enhanced match quality
                    if action.should_notify {
                        // High confidence enhanced match - publish urgent notification
                        if let Err(e) = self.event_producer.publish_urgent_match_detected(&match_entity).await {
                            error!("Failed to publish urgent PostMatched event for enhanced match {}: {}", match_entity.id(), e);
                        }
                        info!("High confidence enhanced match {} detected - urgent notification sent", match_entity.id());
                    } else if action.should_surface {
                        // Medium confidence enhanced match - publish standard notification
                        if let Err(e) = self.event_producer.publish_match_detected(&match_entity).await {
                            error!("Failed to publish PostMatched event for enhanced match {}: {}", match_entity.id(), e);
                        }
                        info!("Medium confidence enhanced match {} detected - standard notification sent", match_entity.id());
                    } else {
                        // Low confidence enhanced match - just store, no notification
                        debug!("Low confidence enhanced match {} stored without notification", match_entity.id());
                    }

                    info!(
                        "Successfully processed enhanced match {} with confidence {:.2} and quality {:?}",
                        match_entity.id(),
                        match_entity.confidence_score().value(),
                        action.quality
                    );
                }
            }
            Err(e) => {
                error!("Failed to find enhanced matches for post {}: {}", post_metadata.id, e);
                // Don't fail completely - the enhancement was still processed
            }
        }

        Ok(())
    }

    // Helper method to get enhancement quality metrics
    pub fn get_enhancement_quality(&self, event: &PostEnhancedEvent) -> EnhancementQuality {
        let ai_confidence = event.data.ai_confidence;
        let tag_count = event.data.enhanced_metadata.tags.len();
        let object_count = event.data.enhanced_metadata.attributes.objects.len();
        let has_colors = !event.data.enhanced_metadata.attributes.colors.is_empty();
        let has_scene = event.data.enhanced_metadata.attributes.scene.is_some();
        let has_location_inference = event.data.enhanced_metadata.location_inference.is_some();

        let quality_score = ai_confidence
            + if tag_count > 0 { 0.1 } else { 0.0 }
            + if object_count > 0 { 0.1 } else { 0.0 }
            + if has_colors { 0.05 } else { 0.0 }
            + if has_scene { 0.05 } else { 0.0 }
            + if has_location_inference { 0.1 } else { 0.0 };

        EnhancementQuality {
            ai_confidence,
            tag_count,
            object_count,
            has_colors,
            has_scene,
            has_location_inference,
            overall_quality: quality_score.min(1.0),
        }
    }
}

#[derive(Debug, Clone)]
pub struct EnhancementQuality {
    pub ai_confidence: f64,
    pub tag_count: usize,
    pub object_count: usize,
    pub has_colors: bool,
    pub has_scene: bool,
    pub has_location_inference: bool,
    pub overall_quality: f64,
}

impl EnhancementQuality {
    pub fn is_high_quality(&self) -> bool {
        self.overall_quality > 0.8
    }

    pub fn is_sufficient_for_matching(&self) -> bool {
        self.ai_confidence > 0.5 && (self.tag_count > 0 || self.object_count > 0)
    }
}