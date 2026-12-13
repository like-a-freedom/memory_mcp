-- Request keys are scoped to the current namespace and authenticated owner.
DEFINE TABLE IF NOT EXISTS agent_request SCHEMAFULL;
DEFINE FIELD IF NOT EXISTS request_id ON agent_request TYPE string;
DEFINE FIELD IF NOT EXISTS owner_id ON agent_request TYPE string;
DEFINE FIELD IF NOT EXISTS operation ON agent_request TYPE string;
DEFINE FIELD IF NOT EXISTS retry_key ON agent_request TYPE string;
DEFINE FIELD IF NOT EXISTS payload_digest ON agent_request TYPE string;
DEFINE INDEX IF NOT EXISTS agent_request_identity ON agent_request FIELDS request_id UNIQUE;
DEFINE INDEX IF NOT EXISTS agent_request_key ON agent_request FIELDS owner_id, operation, retry_key UNIQUE;
