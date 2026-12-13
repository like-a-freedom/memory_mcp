-- Public identities are scoped by the active SurrealDB namespace.
DEFINE TABLE IF NOT EXISTS agent_source_identity SCHEMAFULL;
DEFINE FIELD IF NOT EXISTS public_id ON agent_source_identity TYPE string;
DEFINE FIELD IF NOT EXISTS episode_id ON agent_source_identity TYPE string;
DEFINE INDEX IF NOT EXISTS agent_source_public ON agent_source_identity FIELDS public_id UNIQUE;
DEFINE INDEX IF NOT EXISTS agent_source_episode ON agent_source_identity FIELDS episode_id UNIQUE;
