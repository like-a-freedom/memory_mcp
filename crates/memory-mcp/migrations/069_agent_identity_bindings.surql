-- Assertions belong to their immutable source, never to the global entity row.
DEFINE FIELD IF NOT EXISTS identity_name ON episode TYPE option<string>;
DEFINE FIELD IF NOT EXISTS identity_aliases ON episode TYPE option<array<string>>;
DEFINE FIELD IF NOT EXISTS identity_keys ON episode TYPE option<array<string>>;
DEFINE INDEX IF NOT EXISTS episode_identity_lookup ON episode FIELDS identity_keys.*;
