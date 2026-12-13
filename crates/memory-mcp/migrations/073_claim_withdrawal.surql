DEFINE TABLE IF NOT EXISTS agent_claim_withdrawal SCHEMAFULL;
DEFINE FIELD IF NOT EXISTS source_episode_id ON agent_claim_withdrawal TYPE string;
DEFINE FIELD IF NOT EXISTS subject_key ON agent_claim_withdrawal TYPE string;
DEFINE FIELD IF NOT EXISTS comparison_key_hash ON agent_claim_withdrawal TYPE string;
DEFINE FIELD IF NOT EXISTS reason ON agent_claim_withdrawal TYPE string;
DEFINE FIELD IF NOT EXISTS revision ON agent_claim_withdrawal TYPE int;
DEFINE FIELD IF NOT EXISTS withdrawn_at ON agent_claim_withdrawal TYPE datetime;
DEFINE FIELD IF NOT EXISTS attempt ON agent_claim_withdrawal TYPE string;
DEFINE INDEX IF NOT EXISTS agent_claim_withdrawal_slot ON agent_claim_withdrawal FIELDS source_episode_id, subject_key, comparison_key_hash;
