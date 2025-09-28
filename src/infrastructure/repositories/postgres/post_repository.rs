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
        let query = r#"
            SELECT * FROM find_posts_near_location($1, $2, $3, NULL)
        "#;

        let rows = sqlx::query(query)
            .bind(latitude)
            .bind(longitude)
            .bind(radius_meters)
            .fetch_all(&self.pool)
            .await
            .map_err(RepositoryError::from)?;Failed to fetch posts near location: {}", e))?;

        let mut posts = Vec::new();
        for row in rows {
            if let Ok(post_id) = row.try_get::<Uuid, _>("id") {
                if let Ok(Some(post)) = self.get_post_by_id(&post_id.to_string()).await {
                    posts.push(post);
                }
            }
        }

        Ok(posts)
    }

    async fn get_post_by_id(&self, id: &str) -> Result<Option<PostMetadata>, RepositoryError> {
        let post_id = Uuid::parse_str(id)
            .map_err(RepositoryError::from)?;Invalid post ID format: {}", e))?;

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
            .map_err(RepositoryError::from)?;Failed to fetch post by ID: {}", e))?;

        match row {
            Some(row) => Ok(Some(self.row_to_post_metadata(row)?)),
            None => Ok(None),
        }
    }
}

impl PostgresPostRepository {
    async fn get_posts_by_type(&self, post_type: &str) -> Result<Vec<PostMetadata>, String> {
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
            .map_err(RepositoryError::from)?;Failed to fetch {} posts: {}", post_type, e))?;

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

    fn row_to_post_metadata(&self, row: sqlx::postgres::PgRow) -> Result<PostMetadata, String> {
        let id: Uuid = row.try_get("id")
            .map_err(RepositoryError::from)?;Failed to get id: {}", e))?;

        let title: String = row.try_get("title")
            .map_err(RepositoryError::from)?;Failed to get title: {}", e))?;

        let description: String = row.try_get("description")
            .map_err(RepositoryError::from)?;Failed to get description: {}", e))?;

        let latitude: f64 = row.try_get("latitude")
            .map_err(RepositoryError::from)?;Failed to get latitude: {}", e))?;

        let longitude: f64 = row.try_get("longitude")
            .map_err(RepositoryError::from)?;Failed to get longitude: {}", e))?;

        let radius_meters: f64 = row.try_get("radius_meters")
            .map_err(RepositoryError::from)?;Failed to get radius_meters: {}", e))?;

        let tags_json: serde_json::Value = row.try_get("tags")
            .map_err(RepositoryError::from)?;Failed to get tags: {}", e))?;

        let tags: Vec<String> = serde_json::from_value(tags_json)
            .map_err(RepositoryError::from)?;Failed to parse tags: {}", e))?;

        let colors_json: serde_json::Value = row.try_get("colors")
            .map_err(RepositoryError::from)?;Failed to get colors: {}", e))?;

        let colors: Vec<String> = serde_json::from_value(colors_json)
            .map_err(RepositoryError::from)?;Failed to parse colors: {}", e))?;

        let objects_json: serde_json::Value = row.try_get("objects")
            .map_err(RepositoryError::from)?;Failed to get objects: {}", e))?;

        let objects: Vec<DetectedObject> = serde_json::from_value(objects_json)
            .map_err(RepositoryError::from)?;Failed to parse objects: {}", e))?;

        let scene: Option<String> = row.try_get("scene")
            .map_err(RepositoryError::from)?;Failed to get scene: {}", e))?;

        let created_at: DateTime<Utc> = row.try_get("created_at")
            .map_err(RepositoryError::from)?;Failed to get created_at: {}", e))?;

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

    pub async fn save_post_metadata(&self, post: &PostMetadata) -> Result<(), String> {
        let post_id = Uuid::parse_str(&post.id)
            .map_err(RepositoryError::from)?;Invalid post ID format: {}", e))?;

        let post_type = if post.title.to_lowercase().contains("lost") ||
                          post.description.to_lowercase().contains("lost") {
            "lost"
        } else {
            "found"
        };

        let tags_json = serde_json::to_value(&post.tags)
            .map_err(RepositoryError::from)?;Failed to serialize tags: {}", e))?;

        let colors_json = serde_json::to_value(&post.colors)
            .map_err(RepositoryError::from)?;Failed to serialize colors: {}", e))?;

        let objects_json = serde_json::to_value(&post.objects)
            .map_err(RepositoryError::from)?;Failed to serialize objects: {}", e))?;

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
            .map_err(RepositoryError::from)?;Failed to save post metadata: {}", e))?;

        Ok(())
    }

    pub async fn cleanup_expired_posts(&self) -> Result<usize, String> {
        let result = sqlx::query("SELECT cleanup_expired_cache()")
            .fetch_one(&self.pool)
            .await
            .map_err(RepositoryError::from)?;Failed to cleanup expired posts: {}", e))?;

        let deleted_count: i32 = result.try_get(0)
            .map_err(RepositoryError::from)?;Failed to get cleanup result: {}", e))?;

        Ok(deleted_count as usize)
    }

    pub async fn get_cache_stats(&self) -> Result<CacheStats, String> {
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
            .map_err(RepositoryError::from)?;Failed to get cache stats: {}", e))?;

        let stats = CacheStats {
            total_posts: row.try_get("total_posts").unwrap_or(0),
            lost_posts: row.try_get("lost_posts").unwrap_or(0),
            found_posts: row.try_get("found_posts").unwrap_or(0),
            enhanced_posts: row.try_get("enhanced_posts").unwrap_or(0),
            expired_posts: row.try_get("expired_posts").unwrap_or(0),
        };

        Ok(stats)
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