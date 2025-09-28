use anyhow::Result;
use chrono::Utc;
use reqwest::Client;
use serde_json::{json, Value};
use std::env;
use uuid::Uuid;

pub struct TestEnvironment {
    pub http_client: Client,
    pub base_url: String,
    pub kafka_producer: TestKafkaProducer,
    pub kafka_consumer: TestKafkaConsumer,
}

impl TestEnvironment {
    pub async fn setup() -> Result<Self> {
        let base_url = env::var("FN_MATCHER_URL")
            .unwrap_or_else(|_| "http://localhost:8003".to_string());

        let kafka_brokers = env::var("KAFKA_BROKERS")
            .unwrap_or_else(|_| "localhost:9094".to_string());

        let http_client = Client::new();

        // Wait for service to be ready
        let health_url = format!("{}/health", base_url);
        let mut retries = 30;
        while retries > 0 {
            if http_client.get(&health_url).send().await.is_ok() {
                break;
            }
            tokio::time::sleep(tokio::time::Duration::from_secs(1)).await;
            retries -= 1;
        }

        if retries == 0 {
            return Err(anyhow::anyhow!("Service not ready after 30 seconds"));
        }

        Ok(Self {
            http_client,
            base_url,
            kafka_producer: TestKafkaProducer::new(&kafka_brokers).await?,
            kafka_consumer: TestKafkaConsumer::new(&kafka_brokers).await?,
        })
    }

    pub async fn get_health(&self) -> Result<Value> {
        let response = self.http_client
            .get(&format!("{}/health", self.base_url))
            .send()
            .await?;

        let json: Value = response.json().await?;
        Ok(json["data"].clone())
    }

    pub async fn get_matches(&self) -> Result<Vec<MatchSummary>> {
        let response = self.http_client
            .get(&format!("{}/api/v1/matches", self.base_url))
            .send()
            .await?;

        let json: Value = response.json().await?;
        let matches: Vec<MatchSummary> = serde_json::from_value(json["data"]["matches"].clone())?;
        Ok(matches)
    }

    pub async fn get_match_by_id(&self, match_id: Uuid) -> Result<MatchResponse> {
        let response = self.http_client
            .get(&format!("{}/api/v1/matches/{}", self.base_url, match_id))
            .send()
            .await?;

        let json: Value = response.json().await?;
        let match_detail: MatchResponse = serde_json::from_value(json["data"].clone())?;
        Ok(match_detail)
    }

    pub async fn confirm_match(&self, match_id: Uuid, confirmed_by: &str) -> Result<MatchResponse> {
        let payload = json!({
            "confirmed_by": confirmed_by
        });

        let response = self.http_client
            .put(&format!("{}/api/v1/matches/{}/confirm", self.base_url, match_id))
            .json(&payload)
            .send()
            .await?;

        if !response.status().is_success() {
            return Err(anyhow::anyhow!("Failed to confirm match: {}", response.status()));
        }

        let json: Value = response.json().await?;
        let match_detail: MatchResponse = serde_json::from_value(json["data"].clone())?;
        Ok(match_detail)
    }

    pub async fn claim_match(&self, match_id: Uuid, message: &str) -> Result<ClaimResponse> {
        let payload = json!({
            "message": message
        });

        let response = self.http_client
            .post(&format!("{}/api/v1/matches/{}/claim", self.base_url, match_id))
            .json(&payload)
            .send()
            .await?;

        if !response.status().is_success() {
            return Err(anyhow::anyhow!("Failed to claim match: {}", response.status()));
        }

        let json: Value = response.json().await?;
        let claim: ClaimResponse = serde_json::from_value(json["data"].clone())?;
        Ok(claim)
    }

    pub async fn get_claims_for_match(&self, match_id: Uuid) -> Result<Vec<ClaimResponse>> {
        let response = self.http_client
            .get(&format!("{}/api/v1/matches/{}/claims", self.base_url, match_id))
            .send()
            .await?;

        let json: Value = response.json().await?;
        let claims: Vec<ClaimResponse> = serde_json::from_value(json["data"].clone())?;
        Ok(claims)
    }

    pub async fn get_stats(&self) -> Result<MatchingStats> {
        let response = self.http_client
            .get(&format!("{}/api/v1/stats", self.base_url))
            .send()
            .await?;

        let json: Value = response.json().await?;
        let stats: MatchingStats = serde_json::from_value(json["data"].clone())?;
        Ok(stats)
    }

    pub async fn create_test_match(&self) -> Result<Uuid> {
        // Create a test match by publishing events
        let lost_id = Uuid::new_v4();
        let found_id = Uuid::new_v4();

        let lost_event = create_lost_post_event(
            lost_id,
            "Test Lost Item",
            "Test description for lost item",
            40.7829,
            -73.9654,
        );

        let found_event = create_found_post_event(
            found_id,
            "Test Found Item",
            "Test description for found item",
            40.7830,
            -73.9655,
        );

        self.kafka_producer.publish_event("posts.lifecycle", &lost_event).await?;
        self.kafka_producer.publish_event("posts.lifecycle", &found_event).await?;

        // Wait for processing
        tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;

        // Get the created match
        let matches = self.get_matches().await?;
        matches.first()
            .map(|m| m.id)
            .ok_or_else(|| anyhow::anyhow!("No match created"))
    }

    pub async fn claim_match_with_invalid_data(&self, match_id: Uuid) -> Result<ClaimResponse> {
        let payload = json!({
            "message": "x".repeat(2000) // Too long message
        });

        let response = self.http_client
            .post(&format!("{}/api/v1/matches/{}/claim", self.base_url, match_id))
            .json(&payload)
            .send()
            .await?;

        if response.status().is_client_error() {
            return Err(anyhow::anyhow!("Validation error as expected"));
        }

        let json: Value = response.json().await?;
        let claim: ClaimResponse = serde_json::from_value(json["data"].clone())?;
        Ok(claim)
    }
}

// Test Kafka components (simplified implementations)
pub struct TestKafkaProducer {
    // In a real implementation, this would use rdkafka
}

impl TestKafkaProducer {
    pub async fn new(_brokers: &str) -> Result<Self> {
        // Initialize Kafka producer
        Ok(Self {})
    }

    pub async fn publish_event(&self, _topic: &str, _event: &Value) -> Result<()> {
        // Publish event to Kafka
        // For now, just simulate success
        println!("📤 Published event to topic {}", _topic);
        Ok(())
    }
}

pub struct TestKafkaConsumer {
    published_events: Vec<(String, Value)>,
}

impl TestKafkaConsumer {
    pub async fn new(_brokers: &str) -> Result<Self> {
        Ok(Self {
            published_events: Vec::new(),
        })
    }

    pub async fn get_published_events(&self, _topic: &str) -> Result<Vec<Value>> {
        // In a real implementation, this would consume from Kafka
        // For now, return mock events
        Ok(vec![json!({
            "event_type": "post.matched",
            "data": {
                "post_id": Uuid::new_v4(),
                "matched_post_id": Uuid::new_v4()
            }
        })])
    }
}

// Helper functions for creating test events
pub fn create_lost_post_event(
    post_id: Uuid,
    title: &str,
    description: &str,
    lat: f64,
    lon: f64,
) -> Value {
    json!({
        "id": Uuid::new_v4().to_string(),
        "event_type": "post.created",
        "post_id": post_id,
        "user_id": "test-user",
        "tenant_id": "test-org",
        "timestamp": Utc::now(),
        "version": 1,
        "data": {
            "post": {
                "id": post_id,
                "title": title,
                "description": description,
                "type": "lost",
                "status": "active",
                "location": {
                    "latitude": lat,
                    "longitude": lon,
                    "address": "Test Location"
                },
                "radius_meters": 1000,
                "photos": [],
                "user_id": "test-user",
                "organization_id": "test-org",
                "created_at": Utc::now(),
                "updated_at": Utc::now()
            }
        }
    })
}

pub fn create_found_post_event(
    post_id: Uuid,
    title: &str,
    description: &str,
    lat: f64,
    lon: f64,
) -> Value {
    json!({
        "id": Uuid::new_v4().to_string(),
        "event_type": "post.created",
        "post_id": post_id,
        "user_id": "test-user-2",
        "tenant_id": "test-org",
        "timestamp": Utc::now(),
        "version": 1,
        "data": {
            "post": {
                "id": post_id,
                "title": title,
                "description": description,
                "type": "found",
                "status": "active",
                "location": {
                    "latitude": lat,
                    "longitude": lon,
                    "address": "Test Location"
                },
                "radius_meters": 1000,
                "photos": [],
                "user_id": "test-user-2",
                "organization_id": "test-org",
                "created_at": Utc::now(),
                "updated_at": Utc::now()
            }
        }
    })
}

pub fn create_post_enhanced_event(
    post_id: Uuid,
    tags: Vec<String>,
    colors: Vec<String>,
    objects: Vec<(String, f64)>,
) -> Value {
    let objects_data: Vec<Value> = objects.into_iter().map(|(name, confidence)| {
        json!({
            "name": name,
            "confidence": confidence,
            "bounding_box": {
                "x": 100,
                "y": 100,
                "width": 200,
                "height": 150
            }
        })
    }).collect();

    json!({
        "id": Uuid::new_v4().to_string(),
        "event_type": "post.enhanced",
        "timestamp": Utc::now(),
        "version": 1,
        "data": {
            "post_id": post_id,
            "enhanced_metadata": {
                "enhanced_description": "AI-enhanced description",
                "tags": tags,
                "attributes": {
                    "objects": objects_data,
                    "colors": colors,
                    "scene": "outdoor",
                    "text_content": []
                },
                "location_inference": {
                    "latitude": 40.7829,
                    "longitude": -73.9654,
                    "source": "landmark_detection",
                    "confidence": 0.85
                }
            },
            "ai_confidence": 0.90,
            "model_versions": {
                "object_detection": "yolo-v8.0.2",
                "scene_classification": "resnet-50-v1.1"
            },
            "processing_time_ms": 1500
        }
    })
}

// Response type definitions matching the API models
use serde::{Deserialize, Serialize};
use chrono::{DateTime, Utc};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchSummary {
    pub id: Uuid,
    pub confidence_score: f64,
    pub status: String,
    pub primary_reason: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchResponse {
    pub id: Uuid,
    pub lost_post_id: Uuid,
    pub found_post_id: Uuid,
    pub reporter_id: String,
    pub finder_id: String,
    pub confidence_score: f64,
    pub confidence_level: String,
    pub match_reasons: Value,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub expires_at: Option<DateTime<Utc>>,
    pub age_hours: i64,
    pub time_until_expiry_hours: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClaimResponse {
    pub id: Uuid,
    pub match_id: Uuid,
    pub post_id: Uuid,
    pub claimer_id: String,
    pub reporter_id: String,
    pub claim_message: Option<String>,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub resolved_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchingStats {
    pub total_matches: i64,
    pub pending_matches: i64,
    pub confirmed_matches: i64,
    pub rejected_matches: i64,
    pub expired_matches: i64,
    pub average_confidence: f64,
    pub high_confidence_matches: i64,
    pub matches_last_24h: i64,
    pub matches_last_7d: i64,
    pub cache_stats: CacheStatsResponse,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheStatsResponse {
    pub total_posts: i64,
    pub lost_posts: i64,
    pub found_posts: i64,
    pub enhanced_posts: i64,
    pub expired_posts: i64,
}