use crate::infrastructure::config::KafkaConfig;
use crate::infrastructure::kafka::events::{PostClaimedEvent, PostMatchedEvent, MatchExpiredEvent};
use anyhow::{Context, Result};
use chrono::Utc;
use rdkafka::producer::{FutureProducer, FutureRecord, Producer};
use rdkafka::ClientConfig;
use std::time::Duration;
use tracing::{debug, error, info};
use uuid::Uuid;

pub struct KafkaEventProducer {
    producer: FutureProducer,
    config: KafkaConfig,
}

impl KafkaEventProducer {
    pub async fn new(config: KafkaConfig) -> Result<Self> {
        let mut client_config = ClientConfig::new();
        client_config
            .set("bootstrap.servers", &config.brokers)
            .set("message.timeout.ms", "5000");

        // Add security configuration if not plaintext
        if config.security.protocol != "plaintext" {
            client_config
                .set("security.protocol", &config.security.protocol)
                .set("sasl.mechanisms", &config.security.mechanisms)
                .set("sasl.username", &config.security.username)
                .set("sasl.password", &config.security.password);
        }

        let producer: FutureProducer = client_config
            .create()
            .context("Failed to create Kafka producer")?;

        info!("Kafka event producer created successfully");

        Ok(Self { producer, config })
    }

    pub async fn publish_post_matched(
        &self,
        lost_post_id: Uuid,
        found_post_id: Uuid,
        reporter_id: String,
        matcher_id: String,
        confidence_score: f64,
        match_reason: String,
    ) -> Result<()> {
        let event = PostMatchedEvent {
            id: Uuid::new_v4().to_string(),
            event_type: "post.matched".to_string(),
            timestamp: Utc::now(),
            version: 1,
            data: crate::infrastructure::kafka::events::PostMatchedData {
                post_id: lost_post_id,
                matched_post_id: found_post_id,
                reporter_id,
                matcher_id,
                confidence_score,
                match_reason,
            },
        };

        self.publish_event(&self.config.topics.posts_matching, &event)
            .await
            .context("Failed to publish PostMatched event")?;

        info!(
            "Published PostMatched event for posts {} and {}",
            lost_post_id, found_post_id
        );

        Ok(())
    }

    pub async fn publish_post_claimed(
        &self,
        post_id: Uuid,
        reporter_id: String,
        claimer_id: String,
        claim_message: Option<String>,
    ) -> Result<()> {
        let event = PostClaimedEvent {
            id: Uuid::new_v4().to_string(),
            event_type: "post.claimed".to_string(),
            timestamp: Utc::now(),
            version: 1,
            data: crate::infrastructure::kafka::events::PostClaimedData {
                post_id,
                reporter_id,
                claimer_id,
                claim_message,
            },
        };

        self.publish_event(&self.config.topics.posts_matching, &event)
            .await
            .context("Failed to publish PostClaimed event")?;

        info!("Published PostClaimed event for post {}", post_id);

        Ok(())
    }

    pub async fn publish_match_expired(
        &self,
        match_id: Uuid,
        post_id: Uuid,
        matched_post_id: Uuid,
        reporter_id: String,
        matcher_id: String,
        expiration_reason: String,
    ) -> Result<()> {
        let event = MatchExpiredEvent {
            id: Uuid::new_v4().to_string(),
            event_type: "match.expired".to_string(),
            timestamp: Utc::now(),
            version: 1,
            data: crate::infrastructure::kafka::events::MatchExpiredData {
                match_id,
                post_id,
                matched_post_id,
                reporter_id,
                matcher_id,
                expiration_reason,
            },
        };

        self.publish_event(&self.config.topics.posts_matching, &event)
            .await
            .context("Failed to publish MatchExpired event")?;

        info!("Published MatchExpired event for match {}", match_id);

        Ok(())
    }

    async fn publish_event<T: serde::Serialize>(&self, topic: &str, event: &T) -> Result<()> {
        let payload = serde_json::to_string(event)
            .context("Failed to serialize event to JSON")?;

        debug!("Publishing event to topic {}: {}", topic, payload);

        let key = Uuid::new_v4().to_string();
        let record = FutureRecord::to(topic)
            .payload(&payload)
            .key(&key); // Use random UUID as key for even distribution

        match self.producer.send(record, Duration::from_secs(5)).await {
            Ok((partition, offset)) => {
                debug!(
                    "Event successfully published to topic {} partition {} offset {}",
                    topic, partition, offset
                );
                Ok(())
            }
            Err((kafka_error, _)) => {
                error!("Failed to publish event to topic {}: {}", topic, kafka_error);
                Err(anyhow::anyhow!(
                    "Failed to publish event to Kafka: {}",
                    kafka_error
                ))
            }
        }
    }

    pub async fn flush(&self) -> Result<()> {
        self.producer
            .flush(Duration::from_secs(10))
            .context("Failed to flush Kafka producer")?;

        debug!("Kafka producer flushed successfully");
        Ok(())
    }
}

// Convenience methods for publishing from domain entities
impl KafkaEventProducer {
    pub async fn publish_match_detected(
        &self,
        match_entity: &crate::domain::entities::Match,
    ) -> Result<()> {
        self.publish_post_matched(
            match_entity.lost_post_id(),
            match_entity.found_post_id(),
            match_entity.reporter_id().to_string(),
            match_entity.finder_id().to_string(),
            match_entity.confidence_score().value(),
            match_entity.match_reasons().to_string(),
        )
        .await
    }

    pub async fn publish_urgent_match_detected(
        &self,
        match_entity: &crate::domain::entities::Match,
    ) -> Result<()> {
        // Create an urgent version of the match event with high priority metadata
        let mut event = PostMatchedEvent {
            id: Uuid::new_v4().to_string(),
            event_type: "post.matched.urgent".to_string(), // Different event type for urgent matches
            timestamp: Utc::now(),
            version: 1,
            data: crate::infrastructure::kafka::events::PostMatchedData {
                post_id: match_entity.lost_post_id(),
                matched_post_id: match_entity.found_post_id(),
                reporter_id: match_entity.reporter_id().to_string(),
                matcher_id: match_entity.finder_id().to_string(),
                confidence_score: match_entity.confidence_score().value(),
                match_reason: format!("URGENT: {}", match_entity.match_reasons().to_string()),
            },
        };

        self.publish_event(&self.config.topics.posts_matching, &event)
            .await
            .context("Failed to publish urgent PostMatched event")?;

        info!(
            "Published URGENT PostMatched event for posts {} and {} with confidence {:.2}",
            match_entity.lost_post_id(),
            match_entity.found_post_id(),
            match_entity.confidence_score().value()
        );

        Ok(())
    }

    pub async fn publish_claim_submitted(
        &self,
        claim: &crate::domain::entities::Claim,
    ) -> Result<()> {
        self.publish_post_claimed(
            claim.post_id(),
            claim.reporter_id().to_string(),
            claim.claimer_id().to_string(),
            claim.claim_message().map(|s| s.to_string()),
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::config::{KafkaConfig, KafkaSecurityConfig, KafkaTopics};

    fn create_test_config() -> KafkaConfig {
        KafkaConfig {
            brokers: "localhost:9092".to_string(),
            group_id: "test-group".to_string(),
            topics: KafkaTopics {
                posts_events: "test.posts.events".to_string(),
                media_ai_enrichment: "test.media-ai.enrichment".to_string(),
                posts_matching: "test.posts.matching".to_string(),
            },
            security: KafkaSecurityConfig {
                protocol: "plaintext".to_string(),
                mechanisms: "PLAIN".to_string(),
                username: "".to_string(),
                password: "".to_string(),
            },
        }
    }

    #[tokio::test]
    #[ignore] // Requires running Kafka instance
    async fn test_publish_post_matched() {
        let config = create_test_config();
        let producer = KafkaEventProducer::new(config).await.unwrap();

        let result = producer
            .publish_post_matched(
                Uuid::new_v4(),
                Uuid::new_v4(),
                "user-123".to_string(),
                "user-456".to_string(),
                0.85,
                "Location proximity, visual similarity".to_string(),
            )
            .await;

        assert!(result.is_ok());
    }

    #[tokio::test]
    #[ignore] // Requires running Kafka instance
    async fn test_publish_post_claimed() {
        let config = create_test_config();
        let producer = KafkaEventProducer::new(config).await.unwrap();

        let result = producer
            .publish_post_claimed(
                Uuid::new_v4(),
                "user-123".to_string(),
                "user-789".to_string(),
                Some("I think this is mine!".to_string()),
            )
            .await;

        assert!(result.is_ok());
    }
}