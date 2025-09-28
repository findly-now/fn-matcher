-- Enable UUID extension
CREATE EXTENSION IF NOT EXISTS "uuid-ossp";

-- Enable PostGIS extension for geospatial queries
CREATE EXTENSION IF NOT EXISTS postgis;

-- Custom enum types
CREATE TYPE match_status AS ENUM ('pending', 'confirmed', 'rejected', 'expired');
CREATE TYPE claim_status AS ENUM ('pending', 'approved', 'rejected', 'withdrawn');

-- Matches table
CREATE TABLE matches (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    lost_post_id UUID NOT NULL,
    found_post_id UUID NOT NULL,
    reporter_id VARCHAR(255) NOT NULL,
    finder_id VARCHAR(255) NOT NULL,
    confidence_score DECIMAL(3,2) NOT NULL CHECK (confidence_score >= 0.0 AND confidence_score <= 1.0),
    match_reasons JSONB NOT NULL DEFAULT '{}',
    status match_status NOT NULL DEFAULT 'pending',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    expires_at TIMESTAMPTZ NULL,

    -- Prevent duplicate matches
    UNIQUE(lost_post_id, found_post_id),

    -- Ensure different post IDs
    CHECK (lost_post_id != found_post_id)
);

-- Claims table
CREATE TABLE claims (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    match_id UUID NOT NULL REFERENCES matches(id) ON DELETE CASCADE,
    post_id UUID NOT NULL,
    claimer_id VARCHAR(255) NOT NULL,
    reporter_id VARCHAR(255) NOT NULL,
    claim_message TEXT NULL,
    status claim_status NOT NULL DEFAULT 'pending',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    resolved_at TIMESTAMPTZ NULL,

    -- Prevent duplicate claims
    UNIQUE(match_id, claimer_id)
);

-- Match rules configuration table
CREATE TABLE match_rules (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    rule_id VARCHAR(100) NOT NULL UNIQUE,
    name VARCHAR(255) NOT NULL,
    min_confidence_threshold DECIMAL(3,2) NOT NULL CHECK (min_confidence_threshold >= 0.0 AND min_confidence_threshold <= 1.0),
    max_distance_meters DECIMAL(10,2) NOT NULL CHECK (max_distance_meters > 0),
    max_age_hours INTEGER NOT NULL CHECK (max_age_hours > 0),
    enabled BOOLEAN NOT NULL DEFAULT true,
    weights JSONB NOT NULL DEFAULT '{"location_weight": 0.4, "visual_weight": 0.35, "text_weight": 0.15, "temporal_weight": 0.1}',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- Post metadata cache (for posts we've seen)
CREATE TABLE post_metadata_cache (
    id UUID PRIMARY KEY,
    title VARCHAR(500) NOT NULL,
    description TEXT NOT NULL,
    post_type VARCHAR(20) NOT NULL CHECK (post_type IN ('lost', 'found')),
    location GEOGRAPHY(POINT, 4326) NOT NULL,
    radius_meters DECIMAL(10,2) NOT NULL DEFAULT 1000.0,
    tags JSONB NOT NULL DEFAULT '[]',
    colors JSONB NOT NULL DEFAULT '[]',
    objects JSONB NOT NULL DEFAULT '[]',
    scene VARCHAR(100) NULL,
    user_id VARCHAR(255) NOT NULL,
    organization_id VARCHAR(255) NULL,
    enhanced BOOLEAN NOT NULL DEFAULT false,
    ai_confidence DECIMAL(3,2) NULL,
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    expires_at TIMESTAMPTZ NOT NULL DEFAULT (NOW() + INTERVAL '30 days') -- Cache for 30 days
);

-- Indexes for performance
-- Matches indexes
CREATE INDEX idx_matches_lost_post_id ON matches(lost_post_id);
CREATE INDEX idx_matches_found_post_id ON matches(found_post_id);
CREATE INDEX idx_matches_status ON matches(status);
CREATE INDEX idx_matches_created_at ON matches(created_at);
CREATE INDEX idx_matches_expires_at ON matches(expires_at) WHERE expires_at IS NOT NULL;
CREATE INDEX idx_matches_confidence_score ON matches(confidence_score);

-- Claims indexes
CREATE INDEX idx_claims_match_id ON claims(match_id);
CREATE INDEX idx_claims_post_id ON claims(post_id);
CREATE INDEX idx_claims_claimer_id ON claims(claimer_id);
CREATE INDEX idx_claims_status ON claims(status);
CREATE INDEX idx_claims_created_at ON claims(created_at);

-- Match rules indexes
CREATE INDEX idx_match_rules_enabled ON match_rules(enabled);
CREATE INDEX idx_match_rules_rule_id ON match_rules(rule_id);

-- Post metadata cache indexes
CREATE INDEX idx_post_metadata_cache_post_type ON post_metadata_cache(post_type);
CREATE INDEX idx_post_metadata_cache_location ON post_metadata_cache USING GIST(location);
CREATE INDEX idx_post_metadata_cache_enhanced ON post_metadata_cache(enhanced);
CREATE INDEX idx_post_metadata_cache_created_at ON post_metadata_cache(created_at);
CREATE INDEX idx_post_metadata_cache_expires_at ON post_metadata_cache(expires_at);
CREATE INDEX idx_post_metadata_cache_user_id ON post_metadata_cache(user_id);
CREATE INDEX idx_post_metadata_cache_tags ON post_metadata_cache USING GIN(tags);

-- Function to automatically update updated_at timestamps
CREATE OR REPLACE FUNCTION update_updated_at_column()
RETURNS TRIGGER AS $$
BEGIN
    NEW.updated_at = NOW();
    RETURN NEW;
END;
$$ language 'plpgsql';

-- Triggers for updated_at
CREATE TRIGGER update_matches_updated_at BEFORE UPDATE ON matches
    FOR EACH ROW EXECUTE FUNCTION update_updated_at_column();

CREATE TRIGGER update_claims_updated_at BEFORE UPDATE ON claims
    FOR EACH ROW EXECUTE FUNCTION update_updated_at_column();

CREATE TRIGGER update_match_rules_updated_at BEFORE UPDATE ON match_rules
    FOR EACH ROW EXECUTE FUNCTION update_updated_at_column();

CREATE TRIGGER update_post_metadata_cache_updated_at BEFORE UPDATE ON post_metadata_cache
    FOR EACH ROW EXECUTE FUNCTION update_updated_at_column();

-- Insert default matching rule
INSERT INTO match_rules (rule_id, name, min_confidence_threshold, max_distance_meters, max_age_hours, enabled)
VALUES ('default', 'Default Matching Rule', 0.5, 5000.0, 168, true);

-- Function to clean up expired cache entries
CREATE OR REPLACE FUNCTION cleanup_expired_cache()
RETURNS INTEGER AS $$
DECLARE
    deleted_count INTEGER;
BEGIN
    DELETE FROM post_metadata_cache WHERE expires_at < NOW();
    GET DIAGNOSTICS deleted_count = ROW_COUNT;
    RETURN deleted_count;
END;
$$ LANGUAGE plpgsql;

-- Function to find posts within radius using PostGIS
CREATE OR REPLACE FUNCTION find_posts_near_location(
    target_lat DECIMAL,
    target_lon DECIMAL,
    radius_meters DECIMAL,
    post_type_filter VARCHAR DEFAULT NULL
)
RETURNS TABLE (
    id UUID,
    title VARCHAR,
    description TEXT,
    post_type VARCHAR,
    latitude DECIMAL,
    longitude DECIMAL,
    distance_meters DECIMAL,
    created_at TIMESTAMPTZ
) AS $$
BEGIN
    RETURN QUERY
    SELECT
        pmc.id,
        pmc.title,
        pmc.description,
        pmc.post_type,
        ST_Y(pmc.location::geometry) as latitude,
        ST_X(pmc.location::geometry) as longitude,
        ST_Distance(pmc.location::geography, ST_SetSRID(ST_MakePoint(target_lon, target_lat), 4326)::geography) as distance_meters,
        pmc.created_at
    FROM post_metadata_cache pmc
    WHERE
        ST_DWithin(
            pmc.location::geography,
            ST_SetSRID(ST_MakePoint(target_lon, target_lat), 4326)::geography,
            radius_meters
        )
        AND (post_type_filter IS NULL OR pmc.post_type = post_type_filter)
        AND pmc.expires_at > NOW()
    ORDER BY distance_meters ASC;
END;
$$ LANGUAGE plpgsql;