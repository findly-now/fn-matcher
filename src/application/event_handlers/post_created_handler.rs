use crate::application::anti_corruption::EventTranslator;
use crate::domain::services::{MatchingEngine, PostRepository, MatchRepository, PostMetadata};
use crate::infrastructure::kafka::events::PostCreatedEvent;
use crate::infrastructure::kafka::producer::KafkaEventProducer;
use anyhow::Result;
use std::collections::HashMap;
use std::sync::Arc;
use tracing::{debug, error, info, instrument};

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
        info!("Handling PostCreated event for post {}", event.data.post.id);

        let post_metadata = self.event_translator.translate_post_created(event)
            .map_err(|e| anyhow::anyhow!("Failed to translate PostCreated event: {}", e))?;

        self.post_cache.insert(post_metadata.id.clone(), post_metadata.clone());

        self.process_initial_matching(&post_metadata).await?;

        info!("Successfully processed PostCreated event for post {}", event.data.post.id);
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
            Ok(matches) => {
                info!("Found {} initial matches for post {}", matches.len(), post_metadata.id);

                // Save matches and publish events
                for mut match_entity in matches {
                    // Save the match
                    if let Err(e) = self.match_repository.save_match(&match_entity).await {
                        error!("Failed to save match {}: {}", match_entity.id(), e);
                        continue;
                    }

                    // Publish PostMatched event
                    if let Err(e) = self.event_producer.publish_match_detected(&match_entity).await {
                        error!("Failed to publish PostMatched event for match {}: {}", match_entity.id(), e);
                        // Don't fail the entire operation if event publishing fails
                    }

                    debug!("Successfully processed match {}", match_entity.id());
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
}