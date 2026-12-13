-- A source can require enrichment without originating from a lifecycle event.
-- Widen the existing field without rewriting lifecycle jobs.
DEFINE FIELD OVERWRITE event_id ON event_projection_job TYPE option<string>;
DEFINE FIELD IF NOT EXISTS processing_version ON event_projection_job TYPE option<int>;
DEFINE INDEX IF NOT EXISTS event_projection_job_source_version ON event_projection_job FIELDS episode_id, processing_version UNIQUE;
