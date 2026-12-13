DEFINE TABLE IF NOT EXISTS agent_source_dependency SCHEMAFULL;
DEFINE FIELD IF NOT EXISTS source_id ON agent_source_dependency TYPE string;
DEFINE FIELD IF NOT EXISTS target_source_id ON agent_source_dependency TYPE string;
DEFINE INDEX IF NOT EXISTS agent_source_dependency_pair ON agent_source_dependency FIELDS source_id, target_source_id UNIQUE;
DEFINE INDEX IF NOT EXISTS agent_source_dependency_target ON agent_source_dependency FIELDS target_source_id, source_id;
