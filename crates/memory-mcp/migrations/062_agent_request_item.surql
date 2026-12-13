-- A receipt and its source must be committed in the same transaction.
DEFINE TABLE IF NOT EXISTS agent_request_item SCHEMAFULL;
DEFINE FIELD IF NOT EXISTS request_id ON agent_request_item TYPE string;
DEFINE FIELD IF NOT EXISTS item_index ON agent_request_item TYPE int;
DEFINE FIELD IF NOT EXISTS source_id ON agent_request_item TYPE string;
DEFINE INDEX IF NOT EXISTS agent_request_item_position ON agent_request_item FIELDS request_id, item_index UNIQUE;
