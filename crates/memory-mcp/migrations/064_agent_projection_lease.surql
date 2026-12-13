-- Each projection lease receives an opaque owner token used to fence stale workers.
DEFINE FIELD IF NOT EXISTS lease_owner ON event_projection_job TYPE option<string>;
