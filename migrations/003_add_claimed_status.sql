-- Add 'claimed' status to match_status enum
-- This migration adds the claimed status required for the match lifecycle

-- Add the new enum value to match_status
ALTER TYPE match_status ADD VALUE 'claimed';

-- Add comment to document the complete lifecycle
COMMENT ON TYPE match_status IS 'Match lifecycle states: pending (initial), confirmed (both parties agreed), rejected (declined), claimed (item retrieved), expired (7 days timeout)';