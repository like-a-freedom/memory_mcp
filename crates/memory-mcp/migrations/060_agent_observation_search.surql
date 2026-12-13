-- Index source content independently of derived facts and observation time.
DEFINE INDEX IF NOT EXISTS episode_content_search ON TABLE episode FIELDS content FULLTEXT ANALYZER memory_fts;
