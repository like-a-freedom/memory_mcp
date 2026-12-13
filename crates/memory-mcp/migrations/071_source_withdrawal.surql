-- Existing sources remain active until explicitly withdrawn.
DEFINE FIELD IF NOT EXISTS withdrawal_revision ON agent_source_identity TYPE option<int>;
DEFINE FIELD IF NOT EXISTS withdrawal_reason ON agent_source_identity TYPE option<string>;
DEFINE FIELD IF NOT EXISTS withdrawal_attempt ON agent_source_identity TYPE option<string>;
DEFINE FIELD IF NOT EXISTS withdrawn_at ON agent_source_identity TYPE option<datetime>;
