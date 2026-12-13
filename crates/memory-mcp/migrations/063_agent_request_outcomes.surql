-- Preserve existing successful receipts while permitting terminal item rejections.
DEFINE FIELD OVERWRITE source_id ON agent_request_item TYPE option<string>;
DEFINE FIELD IF NOT EXISTS rejection_code ON agent_request_item TYPE option<string>;
DEFINE FIELD IF NOT EXISTS rejection_message ON agent_request_item TYPE option<string>;
DEFINE FIELD IF NOT EXISTS rejection_field ON agent_request_item TYPE option<string>;
