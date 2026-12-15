-- On SurrealDB 4 the ASCII filter also transliterates Cyrillic. Stem Russian
-- while its letters are still available. Keep ASCII folding before English.
DEFINE ANALYZER OVERWRITE memory_fts
    TOKENIZERS class
    FILTERS lowercase, snowball(russian), ascii, snowball(english);

-- Changing the query analyzer cannot rewrite existing postings. Rebuild all
-- four consumers synchronously, including both fact fields. Each statement
-- can be repeated after an interrupted upgrade.
REBUILD INDEX episode_content_search ON TABLE episode;
REBUILD INDEX fact_content_search ON TABLE fact;
REBUILD INDEX fact_index_keys_search ON TABLE fact;
REBUILD INDEX community_summary_search ON TABLE community;
