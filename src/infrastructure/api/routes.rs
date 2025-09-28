use crate::infrastructure::api::handlers::*;
use axum::{
    routing::{get, post, put},
    Router,
};

pub fn create_routes() -> Router<AppState> {
    Router::new()
        // Health check
        .route("/health", get(health_check))

        // Match endpoints
        .route("/matches", get(get_matches))
        .route("/matches/:match_id", get(get_match_by_id))
        .route("/matches/:match_id/confirm", put(confirm_match))
        .route("/matches/:match_id/reject", put(reject_match))

        // Claim endpoints
        .route("/matches/:match_id/claim", post(claim_match))
        .route("/matches/:match_id/claims", get(get_claims_for_match))

        // Statistics
        .route("/stats", get(get_matching_stats))
}

pub fn create_api_routes() -> Router<AppState> {
    Router::new()
        .nest("/api/v1", create_routes())
        .route("/", get(health_check)) // Root health check
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::StatusCode;
    use axum_test::TestServer;
    use crate::infrastructure::repositories::postgres::{PostgresMatchRepository, PostgresPostRepository};
    use sqlx::PgPool;
    use std::sync::Arc;

    async fn create_test_app(pool: PgPool) -> TestServer {
        let match_repository = PostgresMatchRepository::new(pool.clone());
        let post_repository = PostgresPostRepository::new(pool);

        let state = Arc::new(MatcherAppState {
            match_repository,
            post_repository,
        });

        let app = create_api_routes().with_state(state);
        TestServer::new(app).unwrap()
    }

    #[tokio::test]
    #[ignore] // Requires database connection
    async fn test_health_check() {
        // This test would require a proper database setup
        // Placeholder for actual test implementation
        assert!(true);
    }

    #[tokio::test]
    #[ignore] // Requires database connection
    async fn test_get_matches() {
        // This test would require a proper database setup
        // Placeholder for actual test implementation
        assert!(true);
    }

    #[tokio::test]
    #[ignore] // Requires database connection
    async fn test_get_match_by_id() {
        // This test would require a proper database setup
        // Placeholder for actual test implementation
        assert!(true);
    }

    #[tokio::test]
    #[ignore] // Requires database connection
    async fn test_confirm_match() {
        // This test would require a proper database setup
        // Placeholder for actual test implementation
        assert!(true);
    }

    #[tokio::test]
    #[ignore] // Requires database connection
    async fn test_reject_match() {
        // This test would require a proper database setup
        // Placeholder for actual test implementation
        assert!(true);
    }

    #[tokio::test]
    #[ignore] // Requires database connection
    async fn test_claim_match() {
        // This test would require a proper database setup
        // Placeholder for actual test implementation
        assert!(true);
    }

    #[tokio::test]
    #[ignore] // Requires database connection
    async fn test_get_stats() {
        // This test would require a proper database setup
        // Placeholder for actual test implementation
        assert!(true);
    }
}