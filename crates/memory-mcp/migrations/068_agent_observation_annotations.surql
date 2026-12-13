-- Agent declarations only. Do not populate verified lineage or claim validity.
DEFINE FIELD IF NOT EXISTS agent_interpretation ON episode TYPE option<string>;
DEFINE FIELD IF NOT EXISTS declared_origin ON episode TYPE option<string>;
DEFINE FIELD IF NOT EXISTS external_source_ref ON episode TYPE option<string>;
DEFINE FIELD IF NOT EXISTS valid_from_hint ON episode TYPE option<datetime>;
