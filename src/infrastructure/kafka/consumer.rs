use crate::infrastructure::config::KafkaConfig;
use crate::infrastructure::kafka::events::{PostCreatedEvent, PostEnhancedEvent};
use anyhow::{Context, Result};
use rdkafka::consumer::{Consumer, StreamConsumer};
use rdkafka::message::Message;
use rdkafka::{ClientConfig, TopicPartitionList};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::mpsc;
use tracing::{debug, error, info, warn};

pub type EventSender = mpsc::UnboundedSender<ConsumerEvent>;
pub type EventReceiver = mpsc::UnboundedReceiver<ConsumerEvent>;

#[derive(Debug, Clone)]
pub enum ConsumerEvent {
    PostCreated(PostCreatedEvent),
    PostEnhanced(PostEnhancedEvent),
}

pub struct KafkaConsumerManager {
    config: KafkaConfig,
    event_sender: EventSender,
    consumers: HashMap<String, Arc<StreamConsumer>>,
}

impl KafkaConsumerManager {
    pub fn new(config: KafkaConfig) -> (Self, EventReceiver) {
        let (event_sender, event_receiver) = mpsc::unbounded_channel();

        (
            Self {
                config,
                event_sender,
                consumers: HashMap::new(),
            },
            event_receiver,
        )
    }

    pub async fn start(&mut self) -> Result<()> {
        info!("Starting Kafka consumer manager");

        // Start consumer for posts lifecycle events
        self.start_posts_lifecycle_consumer().await?;

        // Start consumer for media AI enrichment events
        self.start_media_ai_consumer().await?;

        info!("All Kafka consumers started successfully");
        Ok(())
    }

    async fn start_posts_lifecycle_consumer(&mut self) -> Result<()> {
        let consumer = self.create_consumer("posts-lifecycle-consumer").await?;

        let mut tpl = TopicPartitionList::new();
        tpl.add_partition(&self.config.topics.posts_lifecycle, 0);

        consumer
            .subscribe(&[&self.config.topics.posts_lifecycle])
            .context("Failed to subscribe to posts lifecycle topic")?;

        let consumer_arc = Arc::new(consumer);
        self.consumers
            .insert("posts-lifecycle".to_string(), consumer_arc.clone());

        let event_sender = self.event_sender.clone();
        tokio::spawn(async move {
            Self::consume_posts_lifecycle_events(consumer_arc, event_sender).await;
        });

        info!("Started posts lifecycle consumer");
        Ok(())
    }

    async fn start_media_ai_consumer(&mut self) -> Result<()> {
        let consumer = self.create_consumer("media-ai-consumer").await?;

        consumer
            .subscribe(&[&self.config.topics.media_ai_enrichment])
            .context("Failed to subscribe to media AI enrichment topic")?;

        let consumer_arc = Arc::new(consumer);
        self.consumers
            .insert("media-ai".to_string(), consumer_arc.clone());

        let event_sender = self.event_sender.clone();
        tokio::spawn(async move {
            Self::consume_media_ai_events(consumer_arc, event_sender).await;
        });

        info!("Started media AI consumer");
        Ok(())
    }

    async fn create_consumer(&self, group_id_suffix: &str) -> Result<StreamConsumer> {
        let group_id = format!("{}-{}", self.config.group_id, group_id_suffix);

        let mut config = ClientConfig::new();
        config
            .set("group.id", &group_id)
            .set("bootstrap.servers", &self.config.brokers)
            .set("enable.partition.eof", "false")
            .set("session.timeout.ms", "6000")
            .set("enable.auto.commit", "true")
            .set("auto.offset.reset", "earliest");

        // Add security configuration if not plaintext
        if self.config.security.protocol != "plaintext" {
            config
                .set("security.protocol", &self.config.security.protocol)
                .set("sasl.mechanisms", &self.config.security.mechanisms)
                .set("sasl.username", &self.config.security.username)
                .set("sasl.password", &self.config.security.password);
        }

        let consumer: StreamConsumer = config
            .create()
            .context("Failed to create Kafka consumer")?;

        Ok(consumer)
    }

    async fn consume_posts_lifecycle_events(
        consumer: Arc<StreamConsumer>,
        event_sender: EventSender,
    ) {
        info!("Starting to consume posts lifecycle events");

        loop {
            match consumer.recv().await {
                Ok(message) => {
                    if let Some(payload) = message.payload() {
                        match Self::parse_posts_lifecycle_event(payload) {
                            Ok(event) => {
                                if let Err(e) = event_sender.send(event) {
                                    error!("Failed to send event to handler: {}", e);
                                    break;
                                }
                            }
                            Err(e) => {
                                warn!("Failed to parse posts lifecycle event: {}", e);
                                continue;
                            }
                        }
                    }

                    // Commit the message
                    if let Err(e) = consumer.commit_message(&message, rdkafka::consumer::CommitMode::Async) {
                        error!("Failed to commit message: {}", e);
                    }
                }
                Err(e) => {
                    error!("Error receiving message: {}", e);
                    tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
                }
            }
        }

        warn!("Posts lifecycle consumer loop ended");
    }

    async fn consume_media_ai_events(consumer: Arc<StreamConsumer>, event_sender: EventSender) {
        info!("Starting to consume media AI events");

        loop {
            match consumer.recv().await {
                Ok(message) => {
                    if let Some(payload) = message.payload() {
                        match Self::parse_media_ai_event(payload) {
                            Ok(event) => {
                                if let Err(e) = event_sender.send(event) {
                                    error!("Failed to send event to handler: {}", e);
                                    break;
                                }
                            }
                            Err(e) => {
                                warn!("Failed to parse media AI event: {}", e);
                                continue;
                            }
                        }
                    }

                    // Commit the message
                    if let Err(e) = consumer.commit_message(&message, rdkafka::consumer::CommitMode::Async) {
                        error!("Failed to commit message: {}", e);
                    }
                }
                Err(e) => {
                    error!("Error receiving message: {}", e);
                    tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
                }
            }
        }

        warn!("Media AI consumer loop ended");
    }

    fn parse_posts_lifecycle_event(payload: &[u8]) -> Result<ConsumerEvent> {
        let json_str = std::str::from_utf8(payload)?;
        debug!("Parsing posts lifecycle event: {}", json_str);

        // Parse as generic JSON first to check event type
        let json_value: serde_json::Value = serde_json::from_str(json_str)?;

        match json_value
            .get("event_type")
            .and_then(|v| v.as_str())
            .unwrap_or("")
        {
            "post.created" => {
                let event: PostCreatedEvent = serde_json::from_str(json_str)?;
                Ok(ConsumerEvent::PostCreated(event))
            }
            event_type => {
                debug!("Ignoring posts lifecycle event type: {}", event_type);
                Err(anyhow::anyhow!("Unsupported event type: {}", event_type))
            }
        }
    }

    fn parse_media_ai_event(payload: &[u8]) -> Result<ConsumerEvent> {
        let json_str = std::str::from_utf8(payload)?;
        debug!("Parsing media AI event: {}", json_str);

        // Parse as generic JSON first to check event type
        let json_value: serde_json::Value = serde_json::from_str(json_str)?;

        match json_value
            .get("event_type")
            .and_then(|v| v.as_str())
            .unwrap_or("")
        {
            "post.enhanced" => {
                let event: PostEnhancedEvent = serde_json::from_str(json_str)?;
                Ok(ConsumerEvent::PostEnhanced(event))
            }
            event_type => {
                debug!("Ignoring media AI event type: {}", event_type);
                Err(anyhow::anyhow!("Unsupported event type: {}", event_type))
            }
        }
    }

    pub async fn stop(&mut self) -> Result<()> {
        info!("Stopping Kafka consumer manager");

        for (name, consumer) in &self.consumers {
            info!("Stopping consumer: {}", name);
            // StreamConsumer doesn't have an explicit stop method
            // The consumer will stop when dropped
        }

        self.consumers.clear();
        info!("All Kafka consumers stopped");
        Ok(())
    }

    pub fn is_running(&self) -> bool {
        !self.consumers.is_empty()
    }

    pub fn get_consumer_count(&self) -> usize {
        self.consumers.len()
    }
}