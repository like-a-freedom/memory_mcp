-- Optional on upgrade. Existing episodes keep their original representation
-- until the next write. Version the field with the memory_fts tokenization
-- rules so a future analyzer change cannot reuse incompatible lengths.
DEFINE FIELD IF NOT EXISTS fts_length_v1 ON TABLE episode TYPE option<int>
    VALUE array::len(search::analyze('memory_fts', content));
