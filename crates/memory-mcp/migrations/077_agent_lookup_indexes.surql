-- Recall walks dependencies one key at a time. Keep the compound indexes
-- for full-key lookups and uniqueness. Each leading key can have many rows.
DEFINE INDEX IF NOT EXISTS agent_source_dependency_source ON agent_source_dependency FIELDS source_id;
DEFINE INDEX IF NOT EXISTS agent_claim_withdrawal_episode ON agent_claim_withdrawal FIELDS source_episode_id;
DEFINE INDEX IF NOT EXISTS agent_assertion_projection_by_public_id ON agent_assertion_projection FIELDS public_id;
