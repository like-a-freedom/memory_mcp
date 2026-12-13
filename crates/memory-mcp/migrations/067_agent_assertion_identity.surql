-- Stable public assertion identities and their immutable projection history.
DEFINE TABLE IF NOT EXISTS agent_assertion_identity SCHEMAFULL;
DEFINE FIELD IF NOT EXISTS public_id ON agent_assertion_identity TYPE string;
DEFINE FIELD IF NOT EXISTS assertion_key ON agent_assertion_identity TYPE string;
DEFINE INDEX IF NOT EXISTS agent_assertion_public ON agent_assertion_identity FIELDS public_id UNIQUE;
DEFINE INDEX IF NOT EXISTS agent_assertion_key ON agent_assertion_identity FIELDS assertion_key UNIQUE;

DEFINE TABLE IF NOT EXISTS agent_assertion_projection SCHEMAFULL;
DEFINE FIELD IF NOT EXISTS claim_id ON agent_assertion_projection TYPE string;
DEFINE FIELD IF NOT EXISTS public_id ON agent_assertion_projection TYPE string;
DEFINE INDEX IF NOT EXISTS agent_assertion_projection_claim ON agent_assertion_projection FIELDS claim_id UNIQUE;
DEFINE INDEX IF NOT EXISTS agent_assertion_projection_public ON agent_assertion_projection FIELDS public_id, claim_id;
