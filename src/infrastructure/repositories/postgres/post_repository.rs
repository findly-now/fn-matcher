use crate::domain::errors::RepositoryError;
use crate::domain::services::{PostRepository, PostMetadata, DetectedObject, BoundingBox};
use crate::domain::value_objects::Location;
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::{PgPool, Row};
use uuid::Uuid;

pub struct PostgresPostRepository {
    pool: PgPool,
}

impl PostgresPostRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl PostRepository for PostgresPostRepository {
    async fn get_active_lost_posts(&self) -> Result<Vec<PostMetadata>, RepositoryError> {
        self.get_posts_by_type("lost").await
    }

    async fn get_active_found_posts(&self) -> Result<Vec<PostMetadata>, RepositoryError> {
        self.get_posts_by_type("found").await
    }

    async fn get_posts_near_location(
        &self,
        latitude: f64,
        longitude: f64,
        radius_meters: f64,
    ) -> Result<Vec<PostMetadata>, RepositoryError> {
        // Use the optimized PostgreSQL function with direct result mapping
        let query = r#"
            SELECT
                id, title, description, post_type,
                latitude, longitude, distance_meters,
                created_at, tags, colors, objects, user_id
            FROM find_posts_near_location($1, $2, $3, NULL)
        "#;

        let rows = sqlx::query(query)
            .bind(latitude)
            .bind(longitude)
            .bind(radius_meters)
            .fetch_all(&self.pool)
            .await
            .map_err(RepositoryError::from)?;

        let mut posts = Vec::new();
        for row in rows {
            match self.row_to_post_metadata_from_function(row) {
                Ok(post) => posts.push(post),
                Err(e) => {
                    tracing::warn!("Failed to parse post from function result: {}", e);
                    continue;
                }
            }
        }

        Ok(posts)
    }

    async fn get_post_by_id(&self, id: &str) -> Result<Option<PostMetadata>, RepositoryError> {
        let post_id = Uuid::parse_str(id)
            .map_err(RepositoryError::from)?;

        let query = r#"
            SELECT
                id, title, description, post_type,
                ST_Y(location::geometry) as latitude,
                ST_X(location::geometry) as longitude,
                radius_meters, tags, colors, objects, scene,
                user_id, organization_id, created_at
            FROM post_metadata_cache
            WHERE id = $1 AND expires_at > NOW()
        "#;

        let row = sqlx::query(query)
            .bind(&post_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(RepositoryError::from)?;

        match row {
            Some(row) => Ok(Some(self.row_to_post_metadata(row)?)),
            None => Ok(None),
        }
    }

    async fn get_by_id(&self, id: Uuid) -> Result<Option<PostMetadata>, RepositoryError> {
        let id_str = id.to_string();
        self.get_post_by_id(&id_str).await
    }
}

impl PostgresPostRepository {
    async fn get_posts_by_type(&self, post_type: &str) -> Result<Vec<PostMetadata>, RepositoryError> {
        let query = r#"
            SELECT
                id, title, description, post_type,
                ST_Y(location::geometry) as latitude,
                ST_X(location::geometry) as longitude,
                radius_meters, tags, colors, objects, scene,
                user_id, organization_id, created_at
            FROM post_metadata_cache
            WHERE post_type = $1 AND expires_at > NOW()
            ORDER BY created_at DESC
        "#;

        let rows = sqlx::query(query)
            .bind(post_type)
            .fetch_all(&self.pool)
            .await
            .map_err(RepositoryError::from)?;

        let mut posts = Vec::new();
        for row in rows {
            match self.row_to_post_metadata(row) {
                Ok(post) => posts.push(post),
                Err(e) => {
                    tracing::warn!("Failed to parse post from row: {}", e);
                    continue;
                }
            }
        }

        Ok(posts)
    }

    fn row_to_post_metadata(&self, row: sqlx::postgres::PgRow) -> Result<PostMetadata, RepositoryError> {
        let id: Uuid = row.try_get("id")
            .map_err(RepositoryError::from)?;

        let title: String = row.try_get("title")
            .map_err(RepositoryError::from)?;

        let description: String = row.try_get("description")
            .map_err(RepositoryError::from)?;

        let latitude: f64 = row.try_get("latitude")
            .map_err(RepositoryError::from)?;

        let longitude: f64 = row.try_get("longitude")
            .map_err(RepositoryError::from)?;

        let radius_meters: f64 = row.try_get("radius_meters")
            .map_err(RepositoryError::from)?;

        let tags_json: serde_json::Value = row.try_get("tags")
            .map_err(RepositoryError::from)?;

        let tags: Vec<String> = serde_json::from_value(tags_json)
            .map_err(|e| RepositoryError::SerializationError { message: e.to_string() })?;

        let colors_json: serde_json::Value = row.try_get("colors")
            .map_err(RepositoryError::from)?;

        let colors: Vec<String> = serde_json::from_value(colors_json)
            .map_err(|e| RepositoryError::SerializationError { message: e.to_string() })?;

        let objects_json: serde_json::Value = row.try_get("objects")
            .map_err(RepositoryError::from)?;

        let objects: Vec<DetectedObject> = serde_json::from_value(objects_json)
            .map_err(|e| RepositoryError::SerializationError { message: e.to_string() })?;

        let scene: Option<String> = row.try_get("scene")
            .map_err(RepositoryError::from)?;

        let created_at: DateTime<Utc> = row.try_get("created_at")
            .map_err(RepositoryError::from)?;

        let post_metadata = PostMetadata {
            id: id.to_string(),
            title,
            description,
            location: Location {
                latitude,
                longitude,
                radius_meters: Some(radius_meters),
            },
            tags,
            colors,
            objects,
            scene,
            created_at,
        };

        Ok(post_metadata)
    }

    pub async fn save_post_metadata(&self, post: &PostMetadata) -> Result<(), RepositoryError> {
        let post_id = Uuid::parse_str(&post.id)
            .map_err(RepositoryError::from)?;

        // Improved post type detection
        let combined_text = format!("{} {}", post.title, post.description).to_lowercase();
        let post_type = if combined_text.contains("lost") || combined_text.contains("missing") || combined_text.contains("misplaced") {
            "lost"
        } else if combined_text.contains("found") || combined_text.contains("discovered") {
            "found"
        } else {
            // Default based on common patterns
            if combined_text.contains("looking for") || combined_text.contains("searching") {
                "lost"
            } else {
                "found" // Default to found for ambiguous cases
            }
        };

        let tags_json = serde_json::to_value(&post.tags)
            .map_err(|e| RepositoryError::SerializationError { message: e.to_string() })?;

        let colors_json = serde_json::to_value(&post.colors)
            .map_err(|e| RepositoryError::SerializationError { message: e.to_string() })?;

        let objects_json = serde_json::to_value(&post.objects)
            .map_err(|e| RepositoryError::SerializationError { message: e.to_string() })?;

        let query = r#"
            INSERT INTO post_metadata_cache (
                id, title, description, post_type, location, radius_meters,
                tags, colors, objects, scene, user_id, organization_id,
                enhanced, created_at
            )
            VALUES (
                $1, $2, $3, $4, ST_SetSRID(ST_MakePoint($5, $6), 4326), $7,
                $8, $9, $10, $11, $12, $13, $14, $15
            )
            ON CONFLICT (id)
            DO UPDATE SET
                title = EXCLUDED.title,
                description = EXCLUDED.description,
                location = EXCLUDED.location,
                radius_meters = EXCLUDED.radius_meters,
                tags = EXCLUDED.tags,
                colors = EXCLUDED.colors,
                objects = EXCLUDED.objects,
                scene = EXCLUDED.scene,
                enhanced = EXCLUDED.enhanced,
                updated_at = NOW()
        "#;

        let user_id = format!("user-{}", &post.id[..8]);
        let organization_id: Option<String> = None;
        let enhanced = !post.tags.is_empty() || !post.objects.is_empty();

        sqlx::query(query)
            .bind(&post_id)
            .bind(&post.title)
            .bind(&post.description)
            .bind(post_type)
            .bind(post.location.longitude)
            .bind(post.location.latitude)
            .bind(post.location.radius_meters.unwrap_or(1000.0))
            .bind(&tags_json)
            .bind(&colors_json)
            .bind(&objects_json)
            .bind(&post.scene)
            .bind(&user_id)
            .bind(&organization_id)
            .bind(enhanced)
            .bind(&post.created_at)
            .execute(&self.pool)
            .await
            .map_err(RepositoryError::from)?;

        Ok(())
    }

    pub async fn cleanup_expired_posts(&self) -> Result<usize, RepositoryError> {
        let result = sqlx::query("SELECT cleanup_expired_cache()")
            .fetch_one(&self.pool)
            .await
            .map_err(RepositoryError::from)?;

        let deleted_count: i32 = result.try_get(0)
            .map_err(RepositoryError::from)?;

        Ok(deleted_count as usize)
    }

    pub async fn get_cache_stats(&self) -> Result<CacheStats, RepositoryError> {
        let query = r#"
            SELECT
                COUNT(*) as total_posts,
                COUNT(CASE WHEN post_type = 'lost' THEN 1 END) as lost_posts,
                COUNT(CASE WHEN post_type = 'found' THEN 1 END) as found_posts,
                COUNT(CASE WHEN enhanced = true THEN 1 END) as enhanced_posts,
                COUNT(CASE WHEN expires_at < NOW() THEN 1 END) as expired_posts
            FROM post_metadata_cache
        "#;

        let row = sqlx::query(query)
            .fetch_one(&self.pool)
            .await
            .map_err(RepositoryError::from)?;

        let stats = CacheStats {
            total_posts: row.try_get("total_posts").unwrap_or(0),
            lost_posts: row.try_get("lost_posts").unwrap_or(0),
            found_posts: row.try_get("found_posts").unwrap_or(0),
            enhanced_posts: row.try_get("enhanced_posts").unwrap_or(0),
            expired_posts: row.try_get("expired_posts").unwrap_or(0),
        };

        Ok(stats)
    }

    /// Specialized method for finding potential matches using the database function
    pub async fn find_potential_matches(
        &self,
        latitude: f64,
        longitude: f64,
        radius_meters: f64,
        opposite_post_type: &str,
        search_text: Option<&str>,
        max_results: Option<i32>,
        min_text_similarity: Option<f64>,
    ) -> Result<Vec<PostMetadata>, RepositoryError> {
        let query = r#"
            SELECT
                id, title, description, post_type,
                latitude, longitude, distance_meters,
                text_similarity, location_score,
                created_at, tags, colors, objects, user_id
            FROM find_potential_matches($1, $2, $3, $4, $5, $6, $7)
        "#;

        let rows = sqlx::query(query)
            .bind(latitude)
            .bind(longitude)
            .bind(radius_meters)
            .bind(opposite_post_type)
            .bind(search_text.unwrap_or(""))
            .bind(max_results.unwrap_or(100))
            .bind(min_text_similarity.unwrap_or(0.1))
            .fetch_all(&self.pool)
            .await
            .map_err(RepositoryError::from)?;

        let mut posts = Vec::new();
        for row in rows {
            match self.row_to_post_metadata_from_function(row) {
                Ok(post) => posts.push(post),
                Err(e) => {
                    tracing::warn!("Failed to parse post from function result: {}", e);
                    continue;
                }
            }
        }

        Ok(posts)
    }

    /// Helper method for parsing rows from PostgreSQL function results
    fn row_to_post_metadata_from_function(&self, row: sqlx::postgres::PgRow) -> Result<PostMetadata, RepositoryError> {
        let id: Uuid = row.try_get("id")
            .map_err(RepositoryError::from)?;

        let title: String = row.try_get("title")
            .map_err(RepositoryError::from)?;

        let description: String = row.try_get("description")
            .map_err(RepositoryError::from)?;

        let latitude: f64 = row.try_get("latitude")
            .map_err(RepositoryError::from)?;

        let longitude: f64 = row.try_get("longitude")
            .map_err(RepositoryError::from)?;

        let created_at: DateTime<Utc> = row.try_get("created_at")
            .map_err(RepositoryError::from)?;

        // Try to get the enhanced data, but use defaults if not available
        let tags_json: Option<serde_json::Value> = row.try_get("tags").ok();
        let tags: Vec<String> = tags_json
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();

        let colors_json: Option<serde_json::Value> = row.try_get("colors").ok();
        let colors: Vec<String> = colors_json
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();

        let objects_json: Option<serde_json::Value> = row.try_get("objects").ok();
        let objects: Vec<DetectedObject> = objects_json
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();

        let post_metadata = PostMetadata {
            id: id.to_string(),
            title,
            description,
            location: Location {
                latitude,
                longitude,
                radius_meters: Some(1000.0), // Default radius
            },
            tags,
            colors,
            objects,
            scene: None, // Not included in function results for performance
            created_at,
        };

        Ok(post_metadata)
    }

    /// Calculate text similarity between two posts using database function
    pub async fn calculate_text_similarity(
        &self,
        text1: &str,
        text2: &str,
    ) -> Result<f64, RepositoryError> {
        let query = "SELECT calculate_text_similarity($1, $2) as similarity";

        let row = sqlx::query(query)
            .bind(text1)
            .bind(text2)
            .fetch_one(&self.pool)
            .await
            .map_err(RepositoryError::from)?;

        let similarity: f64 = row.try_get("similarity")
            .map_err(RepositoryError::from)?;

        Ok(similarity)
    }

    /// Get posts that match specific text using full-text search
    pub async fn search_posts_by_text(
        &self,
        search_text: &str,
        post_type: Option<&str>,
        limit: Option<i32>,
    ) -> Result<Vec<PostMetadata>, RepositoryError> {
        let base_query = r#"
            SELECT
                id, title, description, post_type,
                ST_Y(location::geometry) as latitude,
                ST_X(location::geometry) as longitude,
                radius_meters, tags, colors, objects, scene,
                user_id, organization_id, created_at,
                ts_rank(combined_search, plainto_tsquery('english', $1)) as rank
            FROM post_metadata_cache
            WHERE combined_search @@ plainto_tsquery('english', $1)
              AND expires_at > NOW()
        "#;

        let query = if post_type.is_some() {
            format!("{} AND post_type = $2 ORDER BY rank DESC, created_at DESC LIMIT $3", base_query)
        } else {
            format!("{} ORDER BY rank DESC, created_at DESC LIMIT $2", base_query)
        };

        let rows = if let Some(ptype) = post_type {
            sqlx::query(&query)
                .bind(search_text)
                .bind(ptype)
                .bind(limit.unwrap_or(50))
                .fetch_all(&self.pool)
                .await
                .map_err(RepositoryError::from)?
        } else {
            sqlx::query(&query)
                .bind(search_text)
                .bind(limit.unwrap_or(50))
                .fetch_all(&self.pool)
                .await
                .map_err(RepositoryError::from)?
        };

        let mut posts = Vec::new();
        for row in rows {
            match self.row_to_post_metadata(row) {
                Ok(post) => posts.push(post),
                Err(e) => {
                    tracing::warn!("Failed to parse post from search result: {}", e);
                    continue;
                }
            }
        }

        Ok(posts)
    }
}

#[derive(Debug, Clone)]
pub struct CacheStats {
    pub total_posts: i64,
    pub lost_posts: i64,
    pub found_posts: i64,
    pub enhanced_posts: i64,
    pub expired_posts: i64,
}