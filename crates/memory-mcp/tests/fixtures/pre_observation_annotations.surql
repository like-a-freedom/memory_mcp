REMOVE FIELD agent_interpretation ON episode;
REMOVE FIELD declared_origin ON episode;
REMOVE FIELD external_source_ref ON episode;
REMOVE FIELD valid_from_hint ON episode;
DELETE script_migration:⟨068_agent_observation_annotations_surql⟩;
