use crate::domain::services::PostMetadata;
use crate::domain::value_objects::Location;
use crate::infrastructure::kafka::events::{PostCreatedEvent, PostEnhancedEvent, PostData, PostEnhancedData};
use anyhow::Result;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum TranslationError {
    #[error("Invalid post data: {field}")]
    InvalidPostData { field: String },

    #[error("Missing required field: {field}")]
    MissingField { field: String },

    #[error("Invalid location coordinates: lat={lat}, lon={lon}")]
    InvalidLocation { lat: f64, lon: f64 },

    #[error("Invalid post type: {post_type}")]
    InvalidPostType { post_type: String },
}

pub struct EventTranslator;

impl EventTranslator {
    pub fn new() -> Self {
        Self
    }

    pub fn translate_post_created(&self, event: PostCreatedEvent) -> Result<PostMetadata, TranslationError> {
        self.validate_post_data(&event.data.post)?;

        let post_metadata = PostMetadata {
            id: event.data.post.id.to_string(),
            title: self.sanitize_text(&event.data.post.title)?,
            description: self.sanitize_text(&event.data.post.description)?,
            location: self.translate_location(&event.data.post)?,
            tags: Vec::new(),
            colors: Vec::new(),
            objects: Vec::new(),
            scene: None,
            created_at: event.data.post.created_at,
        };

        Ok(post_metadata)
    }

    pub fn apply_post_enhancement(&self, enhancement: &PostEnhancedEvent, metadata: &mut PostMetadata) -> Result<(), TranslationError> {
        if enhancement.data.post_id.to_string() != metadata.id {
            return Err(TranslationError::InvalidPostData {
                field: "post_id mismatch".to_string(),
            });
        }

        if enhancement.data.ai_confidence < 0.5 {
            return Ok(());
        }

        self.apply_enhanced_metadata(&enhancement.data, metadata)?;
        Ok(())
    }

    fn validate_post_data(&self, post: &PostData) -> Result<(), TranslationError> {
        if post.title.trim().is_empty() {
            return Err(TranslationError::MissingField { field: "title".to_string() });
        }

        if post.description.trim().is_empty() {
            return Err(TranslationError::MissingField { field: "description".to_string() });
        }

        if !matches!(post.post_type.as_str(), "lost" | "found") {
            return Err(TranslationError::InvalidPostType { post_type: post.post_type.clone() });
        }

        self.validate_coordinates(post.location.latitude, post.location.longitude)?;

        Ok(())
    }

    fn validate_coordinates(&self, lat: f64, lon: f64) -> Result<(), TranslationError> {
        if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
            return Err(TranslationError::InvalidLocation { lat, lon });
        }
        Ok(())
    }

    fn sanitize_text(&self, text: &str) -> Result<String, TranslationError> {
        let sanitized = text.trim().to_string();

        if sanitized.len() > 1000 {
            return Err(TranslationError::InvalidPostData {
                field: "text too long".to_string(),
            });
        }

        Ok(sanitized)
    }

    fn translate_location(&self, post: &PostData) -> Result<Location, TranslationError> {
        self.validate_coordinates(post.location.latitude, post.location.longitude)?;

        let radius = if post.radius_meters > 0.0 && post.radius_meters <= 50000.0 {
            Some(post.radius_meters)
        } else {
            Some(1000.0)
        };

        Ok(Location {
            latitude: post.location.latitude,
            longitude: post.location.longitude,
            radius_meters: radius,
        })
    }

    fn apply_enhanced_metadata(&self, enhancement: &PostEnhancedData, metadata: &mut PostMetadata) -> Result<(), TranslationError> {
        metadata.tags = enhancement.enhanced_metadata.tags.clone();
        metadata.colors = enhancement.enhanced_metadata.attributes.colors.clone();
        metadata.scene = enhancement.enhanced_metadata.attributes.scene.clone();

        metadata.objects = enhancement
            .enhanced_metadata
            .attributes
            .objects
            .iter()
            .filter(|obj| obj.confidence > 0.7)
            .map(|obj| crate::domain::services::DetectedObject {
                name: obj.name.clone(),
                confidence: obj.confidence,
                bounding_box: obj.bounding_box.as_ref().map(|bb| {
                    crate::domain::services::BoundingBox {
                        x: bb.x,
                        y: bb.y,
                        width: bb.width,
                        height: bb.height,
                    }
                }),
            })
            .collect();

        if let Some(location_inference) = &enhancement.enhanced_metadata.location_inference {
            if location_inference.confidence > 0.8 {
                self.validate_coordinates(location_inference.latitude, location_inference.longitude)?;
                metadata.location.latitude = location_inference.latitude;
                metadata.location.longitude = location_inference.longitude;
            }
        }

        Ok(())
    }
}

impl Default for EventTranslator {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use uuid::Uuid;
    use crate::infrastructure::kafka::events::{LocationData, PostData};

    fn create_valid_post_data() -> PostData {
        PostData {
            id: Uuid::new_v4(),
            title: "Lost iPhone".to_string(),
            description: "Black iPhone 13 Pro".to_string(),
            post_type: "lost".to_string(),
            status: "active".to_string(),
            location: LocationData {
                latitude: 40.7829,
                longitude: -73.9654,
                address: Some("Central Park".to_string()),
            },
            radius_meters: 1000.0,
            photos: Vec::new(),
            user_id: "user-123".to_string(),
            organization_id: Some("org-456".to_string()),
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    #[test]
    fn test_translate_valid_post_created() {
        let translator = EventTranslator::new();
        let post_data = create_valid_post_data();

        let event = PostCreatedEvent {
            id: "event-123".to_string(),
            event_type: "post.created".to_string(),
            post_id: post_data.id,
            user_id: "user-123".to_string(),
            tenant_id: "tenant-123".to_string(),
            timestamp: Utc::now(),
            version: 1,
            data: crate::infrastructure::kafka::events::PostCreatedData {
                post: post_data.clone(),
            },
        };

        let result = translator.translate_post_created(event);
        assert!(result.is_ok());

        let metadata = result.unwrap();
        assert_eq!(metadata.title, post_data.title);
        assert_eq!(metadata.description, post_data.description);
        assert_eq!(metadata.location.latitude, post_data.location.latitude);
        assert_eq!(metadata.location.longitude, post_data.location.longitude);
    }

    #[test]
    fn test_reject_invalid_coordinates() {
        let translator = EventTranslator::new();
        let mut post_data = create_valid_post_data();
        post_data.location.latitude = 95.0; // Invalid latitude

        let event = PostCreatedEvent {
            id: "event-123".to_string(),
            event_type: "post.created".to_string(),
            post_id: post_data.id,
            user_id: "user-123".to_string(),
            tenant_id: "tenant-123".to_string(),
            timestamp: Utc::now(),
            version: 1,
            data: crate::infrastructure::kafka::events::PostCreatedData {
                post: post_data,
            },
        };

        let result = translator.translate_post_created(event);
        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), TranslationError::InvalidLocation { .. }));
    }

    #[test]
    fn test_reject_empty_title() {
        let translator = EventTranslator::new();
        let mut post_data = create_valid_post_data();
        post_data.title = "   ".to_string(); // Empty title

        let event = PostCreatedEvent {
            id: "event-123".to_string(),
            event_type: "post.created".to_string(),
            post_id: post_data.id,
            user_id: "user-123".to_string(),
            tenant_id: "tenant-123".to_string(),
            timestamp: Utc::now(),
            version: 1,
            data: crate::infrastructure::kafka::events::PostCreatedData {
                post: post_data,
            },
        };

        let result = translator.translate_post_created(event);
        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), TranslationError::MissingField { .. }));
    }

    #[test]
    fn test_reject_invalid_post_type() {
        let translator = EventTranslator::new();
        let mut post_data = create_valid_post_data();
        post_data.post_type = "invalid".to_string();

        let event = PostCreatedEvent {
            id: "event-123".to_string(),
            event_type: "post.created".to_string(),
            post_id: post_data.id,
            user_id: "user-123".to_string(),
            tenant_id: "tenant-123".to_string(),
            timestamp: Utc::now(),
            version: 1,
            data: crate::infrastructure::kafka::events::PostCreatedData {
                post: post_data,
            },
        };

        let result = translator.translate_post_created(event);
        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), TranslationError::InvalidPostType { .. }));
    }
}