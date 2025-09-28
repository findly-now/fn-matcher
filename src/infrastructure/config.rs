use anyhow::Result;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub server: ServerConfig,
    pub database: DatabaseConfig,
    pub kafka: KafkaConfig,
    pub redis: RedisConfig,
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
    pub posts_lifecycle: String,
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

impl AppConfig {
    pub fn load() -> Result<Self> {
        // Load from environment variables
        let config = envy::from_env::<AppConfig>()
            .or_else(|_| {
                // Fallback to default configuration for development
                Ok(AppConfig::default())
            })?;

        Ok(config)
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            server: ServerConfig {
                port: 8003,
            },
            database: DatabaseConfig {
                url: "postgresql://localhost:5432/fn_matcher".to_string(),
                max_connections: 10,
            },
            kafka: KafkaConfig {
                brokers: "localhost:9092".to_string(),
                group_id: "fn-matcher".to_string(),
                topics: KafkaTopics {
                    posts_lifecycle: "posts.lifecycle".to_string(),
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
        }
    }
}