-- Add full-text search columns and indexes for better text matching
-- This migration adds PostgreSQL Full-Text Search capabilities

-- Add tsvector columns for full-text search
ALTER TABLE post_metadata_cache
ADD COLUMN title_search tsvector,
ADD COLUMN description_search tsvector,
ADD COLUMN combined_search tsvector;

-- Update existing records to populate search vectors
UPDATE post_metadata_cache SET
    title_search = to_tsvector('english', title),
    description_search = to_tsvector('english', description),
    combined_search = to_tsvector('english', title || ' ' || description);

-- Create function to automatically update search vectors
CREATE OR REPLACE FUNCTION update_post_search_vectors()
RETURNS TRIGGER AS $$
BEGIN
    NEW.title_search = to_tsvector('english', NEW.title);
    NEW.description_search = to_tsvector('english', NEW.description);
    NEW.combined_search = to_tsvector('english', NEW.title || ' ' || NEW.description);
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

-- Create trigger to automatically update search vectors
CREATE TRIGGER update_post_search_vectors_trigger
    BEFORE INSERT OR UPDATE ON post_metadata_cache
    FOR EACH ROW EXECUTE FUNCTION update_post_search_vectors();

-- Create GIN indexes for full-text search performance
CREATE INDEX idx_post_metadata_cache_title_search ON post_metadata_cache USING GIN(title_search);
CREATE INDEX idx_post_metadata_cache_description_search ON post_metadata_cache USING GIN(description_search);
CREATE INDEX idx_post_metadata_cache_combined_search ON post_metadata_cache USING GIN(combined_search);

-- Add trigram extension for fuzzy text matching
CREATE EXTENSION IF NOT EXISTS pg_trgm;

-- Create trigram indexes for fuzzy matching
CREATE INDEX idx_post_metadata_cache_title_trgm ON post_metadata_cache USING GIN(title gin_trgm_ops);
CREATE INDEX idx_post_metadata_cache_description_trgm ON post_metadata_cache USING GIN(description gin_trgm_ops);

-- Function for advanced text similarity scoring
CREATE OR REPLACE FUNCTION calculate_text_similarity(
    text1 TEXT,
    text2 TEXT
)
RETURNS DECIMAL AS $$
DECLARE
    fts_similarity DECIMAL := 0.0;
    trigram_similarity DECIMAL := 0.0;
    weighted_score DECIMAL := 0.0;
BEGIN
    -- Calculate full-text search similarity using ts_rank
    WITH fts_calc AS (
        SELECT ts_rank(to_tsvector('english', text1), plainto_tsquery('english', text2)) as rank
    )
    SELECT rank INTO fts_similarity FROM fts_calc;

    -- Calculate trigram similarity
    SELECT similarity(text1, text2) INTO trigram_similarity;

    -- Combine scores with weights: 70% FTS, 30% trigram
    weighted_score := (fts_similarity * 0.7) + (trigram_similarity * 0.3);

    RETURN LEAST(weighted_score, 1.0); -- Cap at 1.0
END;
$$ LANGUAGE plpgsql;

-- Function for optimized spatial matching with multiple factors
CREATE OR REPLACE FUNCTION find_potential_matches(
    target_lat DECIMAL,
    target_lon DECIMAL,
    search_radius_meters DECIMAL,
    opposite_post_type VARCHAR,
    search_text TEXT DEFAULT '',
    max_results INTEGER DEFAULT 100,
    min_text_similarity DECIMAL DEFAULT 0.1
)
RETURNS TABLE (
    id UUID,
    title VARCHAR,
    description TEXT,
    post_type VARCHAR,
    latitude DECIMAL,
    longitude DECIMAL,
    distance_meters DECIMAL,
    text_similarity DECIMAL,
    location_score DECIMAL,
    created_at TIMESTAMPTZ,
    tags JSONB,
    colors JSONB,
    objects JSONB,
    user_id VARCHAR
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
        ST_Distance(
            pmc.location::geography,
            ST_SetSRID(ST_MakePoint(target_lon, target_lat), 4326)::geography
        ) as distance_meters,
        CASE
            WHEN search_text = '' THEN 0.0
            ELSE calculate_text_similarity(pmc.title || ' ' || pmc.description, search_text)
        END as text_similarity,
        -- Location score with exponential decay (perfect at 0m, 50% at 500m, 10% at 1km)
        EXP(-ST_Distance(
            pmc.location::geography,
            ST_SetSRID(ST_MakePoint(target_lon, target_lat), 4326)::geography
        ) / 500.0) as location_score,
        pmc.created_at,
        pmc.tags,
        pmc.colors,
        pmc.objects,
        pmc.user_id
    FROM post_metadata_cache pmc
    WHERE
        pmc.post_type = opposite_post_type
        AND pmc.expires_at > NOW()
        AND ST_DWithin(
            pmc.location::geography,
            ST_SetSRID(ST_MakePoint(target_lon, target_lat), 4326)::geography,
            search_radius_meters
        )
        AND (
            search_text = ''
            OR calculate_text_similarity(pmc.title || ' ' || pmc.description, search_text) >= min_text_similarity
        )
    ORDER BY
        location_score DESC,
        text_similarity DESC,
        pmc.created_at DESC
    LIMIT max_results;
END;
$$ LANGUAGE plpgsql;

-- Add comments for documentation
COMMENT ON FUNCTION find_potential_matches IS 'Optimized function to find potential matches using spatial proximity and text similarity with configurable thresholds';
COMMENT ON FUNCTION calculate_text_similarity IS 'Advanced text similarity combining full-text search and trigram matching for better accuracy';
COMMENT ON TABLE post_metadata_cache IS 'Cache of post metadata from events for fast matching operations with spatial and text search capabilities';