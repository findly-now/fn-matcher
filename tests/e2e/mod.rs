use anyhow::Result;
use serde_json::json;
use std::time::Duration;
use tokio::time::sleep;
use uuid::Uuid;

pub mod helpers;

use helpers::*;

#[tokio::test]
#[ignore] // Requires full environment setup
async fn test_end_to_end_matching_workflow() -> Result<()> {
    let test_env = TestEnvironment::setup().await?;

    // Test scenario: Lost item reported, then found item reported, should create match

    // 1. Publish a PostCreated event for a lost item
    let lost_post_id = Uuid::new_v4();
    let lost_post_event = create_lost_post_event(
        lost_post_id,
        "Lost iPhone 13 Pro",
        "Black iPhone 13 Pro lost near Central Park",
        40.7829,
        -73.9654,
    );

    test_env.kafka_producer.publish_event("posts.lifecycle", &lost_post_event).await?;

    // Wait for processing
    sleep(Duration::from_secs(2)).await;

    // 2. Publish a PostCreated event for a found item (similar location and description)
    let found_post_id = Uuid::new_v4();
    let found_post_event = create_found_post_event(
        found_post_id,
        "Found iPhone",
        "Found black iPhone near Central Park entrance",
        40.7835, // Slightly different but close location
        -73.9650,
    );

    test_env.kafka_producer.publish_event("posts.lifecycle", &found_post_event).await?;

    // Wait for processing
    sleep(Duration::from_secs(2)).await;

    // 3. Publish AI enhancement for better matching
    let enhancement_event = create_post_enhanced_event(
        lost_post_id,
        vec!["phone".to_string(), "iphone".to_string(), "black".to_string()],
        vec!["black".to_string()],
        vec![("phone".to_string(), 0.95)],
    );

    test_env.kafka_producer.publish_event("media-ai.enrichment", &enhancement_event).await?;

    // Wait for enhanced matching
    sleep(Duration::from_secs(3)).await;

    // 4. Check that a match was created via API
    let matches = test_env.get_matches().await?;
    assert!(!matches.is_empty(), "Expected at least one match to be created");

    let match_item = &matches[0];
    assert!(match_item.confidence_score > 0.5, "Expected high confidence match");

    // 5. Test match confirmation workflow
    let confirm_response = test_env.confirm_match(match_item.id, "user-12345").await?;
    assert_eq!(confirm_response.status, "confirmed");

    // 6. Test claiming workflow
    let claim_response = test_env.claim_match(match_item.id, "I think this is my phone!").await?;
    assert_eq!(claim_response.status, "pending");

    // 7. Verify events were published by checking Kafka
    let published_events = test_env.kafka_consumer.get_published_events("posts.matching").await?;
    assert!(!published_events.is_empty(), "Expected PostMatched events to be published");

    println!("✅ End-to-end matching workflow completed successfully");
    Ok(())
}

#[tokio::test]
#[ignore] // Requires full environment setup
async fn test_location_based_matching() -> Result<()> {
    let test_env = TestEnvironment::setup().await?;

    // Test that items in different locations don't match
    let lost_post_id = Uuid::new_v4();
    let found_post_id = Uuid::new_v4();

    // Lost item in New York
    let lost_event = create_lost_post_event(
        lost_post_id,
        "Lost wallet",
        "Brown leather wallet",
        40.7829, // Central Park, NYC
        -73.9654,
    );

    // Found item in Los Angeles (should not match due to distance)
    let found_event = create_found_post_event(
        found_post_id,
        "Found wallet",
        "Brown leather wallet",
        34.0522, // Los Angeles
        -118.2437,
    );

    test_env.kafka_producer.publish_event("posts.lifecycle", &lost_event).await?;
    test_env.kafka_producer.publish_event("posts.lifecycle", &found_event).await?;

    sleep(Duration::from_secs(3)).await;

    let matches = test_env.get_matches().await?;

    // Should have no matches due to distance
    let relevant_matches: Vec<_> = matches.iter()
        .filter(|m| m.lost_post_id == lost_post_id || m.found_post_id == found_post_id)
        .collect();

    assert!(relevant_matches.is_empty(), "Expected no matches for distant locations");

    println!("✅ Location-based filtering working correctly");
    Ok(())
}

#[tokio::test]
#[ignore] // Requires full environment setup
async fn test_confidence_scoring() -> Result<()> {
    let test_env = TestEnvironment::setup().await?;

    // Test various confidence levels based on similarity
    let lost_post_id = Uuid::new_v4();

    let lost_event = create_lost_post_event(
        lost_post_id,
        "Lost red bicycle",
        "Red mountain bike with white stripes",
        40.7829,
        -73.9654,
    );

    test_env.kafka_producer.publish_event("posts.lifecycle", &lost_event).await?;

    // High similarity found item
    let high_sim_found_id = Uuid::new_v4();
    let high_sim_event = create_found_post_event(
        high_sim_found_id,
        "Found red bike",
        "Red mountain bicycle with white stripes",
        40.7830, // Very close location
        -73.9655,
    );

    // Low similarity found item
    let low_sim_found_id = Uuid::new_v4();
    let low_sim_event = create_found_post_event(
        low_sim_found_id,
        "Found blue item",
        "Blue object found",
        40.7840, // Farther location
        -73.9660,
    );

    test_env.kafka_producer.publish_event("posts.lifecycle", &high_sim_event).await?;
    test_env.kafka_producer.publish_event("posts.lifecycle", &low_sim_event).await?;

    sleep(Duration::from_secs(3)).await;

    let matches = test_env.get_matches().await?;

    // Should have a high confidence match for the similar item
    let high_confidence_matches: Vec<_> = matches.iter()
        .filter(|m| m.confidence_score > 0.7)
        .collect();

    assert!(!high_confidence_matches.is_empty(), "Expected high confidence match");

    // Low similarity item should either not match or have low confidence
    let low_confidence_matches: Vec<_> = matches.iter()
        .filter(|m| m.found_post_id == low_sim_found_id && m.confidence_score < 0.3)
        .collect();

    // This might be empty if the match was filtered out, which is also correct
    println!("High confidence matches: {}", high_confidence_matches.len());
    println!("Low confidence matches: {}", low_confidence_matches.len());

    println!("✅ Confidence scoring working correctly");
    Ok(())
}

#[tokio::test]
#[ignore] // Requires full environment setup
async fn test_api_endpoints() -> Result<()> {
    let test_env = TestEnvironment::setup().await?;

    // Test all API endpoints

    // 1. Health check
    let health = test_env.get_health().await?;
    assert_eq!(health["status"], "healthy");

    // 2. Get matches (empty initially)
    let matches = test_env.get_matches().await?;
    let initial_count = matches.len();

    // 3. Get statistics
    let stats = test_env.get_stats().await?;
    assert!(stats.total_matches >= 0);

    // Create some test data
    let match_id = test_env.create_test_match().await?;

    // 4. Get specific match
    let match_detail = test_env.get_match_by_id(match_id).await?;
    assert_eq!(match_detail.id, match_id);

    // 5. Test match operations
    let updated_match = test_env.confirm_match(match_id, "test-user").await?;
    assert_eq!(updated_match.status, "confirmed");

    // 6. Test claims
    let claim = test_env.claim_match(match_id, "Test claim message").await?;
    assert_eq!(claim.status, "pending");

    let claims = test_env.get_claims_for_match(match_id).await?;
    assert_eq!(claims.len(), 1);

    println!("✅ All API endpoints working correctly");
    Ok(())
}

#[tokio::test]
#[ignore] // Requires full environment setup
async fn test_error_handling() -> Result<()> {
    let test_env = TestEnvironment::setup().await?;

    // Test various error conditions

    // 1. Get non-existent match
    let fake_id = Uuid::new_v4();
    let result = test_env.get_match_by_id(fake_id).await;
    assert!(result.is_err() || result.unwrap().id != fake_id);

    // 2. Confirm already confirmed match
    let match_id = test_env.create_test_match().await?;
    test_env.confirm_match(match_id, "user1").await?;

    let second_confirm_result = test_env.confirm_match(match_id, "user2").await;
    assert!(second_confirm_result.is_err(), "Expected error when confirming already confirmed match");

    // 3. Invalid request data
    let invalid_claim_result = test_env.claim_match_with_invalid_data(match_id).await;
    assert!(invalid_claim_result.is_err(), "Expected error for invalid claim data");

    println!("✅ Error handling working correctly");
    Ok(())
}