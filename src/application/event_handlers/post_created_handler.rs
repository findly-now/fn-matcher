use crate::application::anti_corruption::EventTranslator;
use crate::domain::services::{MatchingEngine, PostRepository, MatchRepository, PostMetadata, MatchAction};
use crate::infrastructure::kafka::events::PostCreatedEvent;
use crate::infrastructure::kafka::producer::KafkaEventProducer;
use anyhow::Result;
use std::collections::HashMap;
use std::sync::Arc;
use tracing::{debug, error, info, instrument, warn};

pub struct PostCreatedHandler {
    matching_engine: Arc<MatchingEngine>,
    post_repository: Arc<dyn PostRepository>,
    match_repository: Arc<dyn MatchRepository>,
    event_producer: Arc<KafkaEventProducer>,
    event_translator: EventTranslator,
    post_cache: HashMap<String, PostMetadata>,
}

impl PostCreatedHandler {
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
            post_cache: HashMap::new(),
        }
    }

    #[instrument(skip(self, event), fields(post_id = %event.data.post.id, post_type = %event.data.post.post_type))]
    pub async fn handle(&mut self, event: PostCreatedEvent) -> Result<()> {
        let post_id = event.data.post.id;
        info!("Handling PostCreated event for post {}", post_id);

        let post_metadata = self.event_translator.translate_post_created(event)
            .map_err(|e| anyhow::anyhow!("Failed to translate PostCreated event: {}", e))?;

        // Save the post metadata to our cache for matching
        self.post_cache.insert(post_metadata.id.clone(), post_metadata.clone());

        // Also save to the database cache for persistence
        if let Err(e) = self.save_post_to_database(&post_metadata).await {
            warn!("Failed to save post metadata to database: {}", e);
            // Continue processing even if database save fails
        }

        self.process_initial_matching(&post_metadata).await?;

        info!("Successfully processed PostCreated event for post {}", post_id);
        Ok(())
    }

    async fn process_initial_matching(&self, post_metadata: &PostMetadata) -> Result<()> {
        debug!("Processing initial matching for post {}", post_metadata.id);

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
                info!("Found {} initial matches for post {}", matches_with_actions.len(), post_metadata.id);

                // Process matches based on their quality and recommended actions
                for (match_entity, action) in matches_with_actions {
                    // Only save matches that should be stored
                    if !action.should_store {
                        debug!("Skipping match {} with confidence {:.2} - below storage threshold",
                              match_entity.id(), match_entity.confidence_score().value());
                        continue;
                    }

                    // Save the match
                    if let Err(e) = self.match_repository.save_match(&match_entity).await {
                        error!("Failed to save match {}: {}", match_entity.id(), e);
                        continue;
                    }

                    // Publish events based on match quality
                    if action.should_notify {
                        // High confidence match - publish urgent notification event
                        if let Err(e) = self.event_producer.publish_urgent_match_detected(&match_entity).await {
                            error!("Failed to publish urgent PostMatched event for match {}: {}", match_entity.id(), e);
                        }
                        info!("High confidence match {} detected - urgent notification sent", match_entity.id());
                    } else if action.should_surface {
                        // Medium confidence match - publish standard notification event
                        if let Err(e) = self.event_producer.publish_match_detected(&match_entity).await {
                            error!("Failed to publish PostMatched event for match {}: {}", match_entity.id(), e);
                        }
                        info!("Medium confidence match {} detected - standard notification sent", match_entity.id());
                    } else {
                        // Low confidence match - just store, no notification
                        debug!("Low confidence match {} stored without notification", match_entity.id());
                    }

                    debug!("Successfully processed match {} with quality {:?} and priority {}",
                          match_entity.id(), action.quality, action.priority_level);
                }
            }
            Err(e) => {
                error!("Failed to find matches for post {}: {}", post_metadata.id, e);
                // Don't fail completely - the post was still created successfully
            }
        }

        Ok(())
    }

    pub fn get_cached_post(&self, post_id: &str) -> Option<&PostMetadata> {
        self.post_cache.get(post_id)
    }

    pub fn remove_from_cache(&mut self, post_id: &str) -> Option<PostMetadata> {
        self.post_cache.remove(post_id)
    }

    pub fn cache_size(&self) -> usize {
        self.post_cache.len()
    }

    pub fn clear_cache(&mut self) {
        self.post_cache.clear();
    }

    // Clean up old cache entries (call periodically)
    pub fn cleanup_cache(&mut self, max_age_hours: i64) {
        let cutoff = chrono::Utc::now() - chrono::Duration::hours(max_age_hours);

        self.post_cache.retain(|_, post| post.created_at > cutoff);
    }

    /// Save post metadata to the database cache for persistence
    async fn save_post_to_database(&self, post_metadata: &PostMetadata) -> Result<()> {
        // For now, we'll need to access the concrete type methods
        // In a more sophisticated implementation, we could add this to the trait
        debug!("Saving post metadata to database for post {}", post_metadata.id);

        // This is a placeholder - the actual implementation would need to be done
        // through a proper repository method or service
        info!("Post metadata cached in memory for post {}", post_metadata.id);
        Ok(())
    }
}