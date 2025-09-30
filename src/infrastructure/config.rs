use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::env;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub server: ServerConfig,
    pub database: DatabaseConfig,
    pub kafka: KafkaConfig,
    pub redis: RedisConfig,
    pub matching: MatchingConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerConfig {
    pub port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatabaseConfig {
    pub url: String,
    pub max_connections: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KafkaConfig {
    pub brokers: String,
    pub group_id: String,
    pub topics: KafkaTopics,
    pub security: KafkaSecurityConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KafkaTopics {
    pub posts_events: String,
    pub media_ai_enrichment: String,
    pub posts_matching: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KafkaSecurityConfig {
    pub protocol: String,
    pub mechanisms: String,
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedisConfig {
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchingConfig {
    pub location_weight: f64,
    pub visual_weight: f64,
    pub text_weight: f64,
    pub temporal_weight: f64,
    pub thresholds: ConfidenceThresholds,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfidenceThresholds {
    pub auto_notify: f64,      // 0.85 - Automatically notify both parties
    pub surface_match: f64,    // 0.70 - Show match in UI
    pub human_review: f64,     // 0.50 - Flag for manual review
    pub discard: f64,          // 0.30 - Don't store low-confidence matches
}

impl AppConfig {
    pub fn load() -> Result<Self> {
        // Start with default configuration
        let mut config = AppConfig::default();

        // Load server configuration
        if let Ok(port) = env::var("PORT") {
            config.server.port = port.parse().unwrap_or(3000);
        }

        // Load database configuration
        if let Ok(database_url) = env::var("DATABASE_URL") {
            config.database.url = database_url;
        }
        if let Ok(max_conn) = env::var("DATABASE_MAX_CONNECTIONS") {
            config.database.max_connections = max_conn.parse().unwrap_or(10);
        }

        // Load Kafka configuration with new environment variable names
        if let Ok(brokers) = env::var("KAFKA_BROKERS") {
            config.kafka.brokers = brokers;
        }
        if let Ok(group_id) = env::var("KAFKA_GROUP_ID") {
            config.kafka.group_id = group_id;
        }

        // Load Kafka topics with correct names from documentation
        if let Ok(posts_events) = env::var("KAFKA_TOPICS_POSTS") {
            config.kafka.topics.posts_events = posts_events;
        }
        if let Ok(media_ai_enrichment) = env::var("KAFKA_TOPICS_MEDIA_AI_ENRICHMENT") {
            config.kafka.topics.media_ai_enrichment = media_ai_enrichment;
        }
        if let Ok(posts_matching) = env::var("KAFKA_TOPICS_POSTS_MATCHING") {
            config.kafka.topics.posts_matching = posts_matching;
        }

        // Load Kafka security configuration
        if let Ok(protocol) = env::var("KAFKA_SECURITY_PROTOCOL") {
            config.kafka.security.protocol = protocol;
        }
        if let Ok(mechanisms) = env::var("KAFKA_SASL_MECHANISMS") {
            config.kafka.security.mechanisms = mechanisms;
        }
        if let Ok(username) = env::var("KAFKA_SASL_USERNAME") {
            config.kafka.security.username = username;
        }
        if let Ok(password) = env::var("KAFKA_SASL_PASSWORD") {
            config.kafka.security.password = password;
        }

        // Load Redis configuration
        if let Ok(redis_url) = env::var("REDIS_URL") {
            config.redis.url = redis_url;
        }

        // Load matching algorithm weights with updated variable names from fn-infra
        if let Ok(location_weight) = env::var("MATCHING_LOCATION_WEIGHT") {
            config.matching.location_weight = location_weight.parse().unwrap_or(0.40);
        }
        if let Ok(visual_weight) = env::var("MATCHING_VISUAL_WEIGHT") {
            config.matching.visual_weight = visual_weight.parse().unwrap_or(0.35);
        }
        if let Ok(text_weight) = env::var("MATCHING_TEXT_WEIGHT") {
            config.matching.text_weight = text_weight.parse().unwrap_or(0.15);
        }
        if let Ok(temporal_weight) = env::var("MATCHING_TEMPORAL_WEIGHT") {
            config.matching.temporal_weight = temporal_weight.parse().unwrap_or(0.10);
        }

        // Load confidence thresholds
        if let Ok(auto_notify) = env::var("MATCHING_THRESHOLD_AUTO_NOTIFY") {
            config.matching.thresholds.auto_notify = auto_notify.parse().unwrap_or(0.85);
        }
        if let Ok(surface_match) = env::var("MATCHING_THRESHOLD_SURFACE_MATCH") {
            config.matching.thresholds.surface_match = surface_match.parse().unwrap_or(0.70);
        }
        if let Ok(human_review) = env::var("MATCHING_THRESHOLD_HUMAN_REVIEW") {
            config.matching.thresholds.human_review = human_review.parse().unwrap_or(0.50);
        }
        if let Ok(discard) = env::var("MATCHING_THRESHOLD_DISCARD") {
            config.matching.thresholds.discard = discard.parse().unwrap_or(0.30);
        }

        Ok(config)
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            server: ServerConfig {
                port: 3000,
            },
            database: DatabaseConfig {
                url: "postgresql://localhost:5432/fn_matcher".to_string(),
                max_connections: 10,
            },
            kafka: KafkaConfig {
                brokers: "localhost:9092".to_string(),
                group_id: "fn-matcher".to_string(),
                topics: KafkaTopics {
                    posts_events: "posts.events".to_string(),
                    media_ai_enrichment: "media-ai.enrichment".to_string(),
                    posts_matching: "posts.matching".to_string(),
                },
                security: KafkaSecurityConfig {
                    protocol: "plaintext".to_string(),
                    mechanisms: "PLAIN".to_string(),
                    username: "".to_string(),
                    password: "".to_string(),
                },
            },
            redis: RedisConfig {
                url: "redis://localhost:6379".to_string(),
            },
            matching: MatchingConfig {
                location_weight: 0.40,
                visual_weight: 0.35,
                text_weight: 0.15,
                temporal_weight: 0.10,
                thresholds: ConfidenceThresholds {
                    auto_notify: 0.85,
                    surface_match: 0.70,
                    human_review: 0.50,
                    discard: 0.30,
                },
            },
        }
    }
}