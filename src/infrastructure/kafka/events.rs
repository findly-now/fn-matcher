use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BaseEvent {
    pub id: String,
    pub event_type: String,
    pub timestamp: DateTime<Utc>,
    pub version: u32,
}

// Post lifecycle events
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostCreatedEvent {
    pub id: String,
    pub event_type: String,
    pub post_id: Uuid,
    pub user_id: String,
    pub tenant_id: String,
    pub timestamp: DateTime<Utc>,
    pub version: u32,
    pub data: PostCreatedData,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostCreatedData {
    pub post: PostData,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostData {
    pub id: Uuid,
    pub title: String,
    pub description: String,
    #[serde(rename = "type")]
    pub post_type: String, // "lost" or "found"
    pub status: String,
    pub location: LocationData,
    pub radius_meters: f64,
    pub photos: Vec<PhotoData>,
    pub user_id: String,
    pub organization_id: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocationData {
    pub latitude: f64,
    pub longitude: f64,
    pub address: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhotoData {
    pub id: String,
    pub original_url: String,
    pub thumbnail_url: String,
}

// Post enhanced events from fn-media-ai
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostEnhancedEvent {
    pub id: String,
    pub event_type: String,
    pub timestamp: DateTime<Utc>,
    pub version: u32,
    pub data: PostEnhancedData,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostEnhancedData {
    pub post_id: Uuid,
    pub enhanced_metadata: EnhancedMetadata,
    pub ai_confidence: f64,
    pub model_versions: ModelVersions,
    pub processing_time_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnhancedMetadata {
    pub enhanced_description: Option<String>,
    pub tags: Vec<String>,
    pub attributes: Attributes,
    pub location_inference: Option<LocationInference>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Attributes {
    pub objects: Vec<DetectedObjectData>,
    pub colors: Vec<String>,
    pub scene: Option<String>,
    pub text_content: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedObjectData {
    pub name: String,
    pub confidence: f64,
    pub bounding_box: Option<BoundingBoxData>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoundingBoxData {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocationInference {
    pub latitude: f64,
    pub longitude: f64,
    pub source: String,
    pub confidence: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelVersions {
    pub object_detection: Option<String>,
    pub scene_classification: Option<String>,
    pub location_inference: Option<String>,
}

// Outgoing events to be published
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostMatchedEvent {
    pub id: String,
    pub event_type: String,
    pub timestamp: DateTime<Utc>,
    pub version: u32,
    pub data: PostMatchedData,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostMatchedData {
    pub post_id: Uuid,
    pub matched_post_id: Uuid,
    pub reporter_id: String,
    pub matcher_id: String,
    pub confidence_score: f64,
    pub match_reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostClaimedEvent {
    pub id: String,
    pub event_type: String,
    pub timestamp: DateTime<Utc>,
    pub version: u32,
    pub data: PostClaimedData,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostClaimedData {
    pub post_id: Uuid,
    pub reporter_id: String,
    pub claimer_id: String,
    pub claim_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchExpiredEvent {
    pub id: String,
    pub event_type: String,
    pub timestamp: DateTime<Utc>,
    pub version: u32,
    pub data: MatchExpiredData,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchExpiredData {
    pub match_id: Uuid,
    pub post_id: Uuid,
    pub matched_post_id: Uuid,
    pub reporter_id: String,
    pub matcher_id: String,
    pub expiration_reason: String,
}

