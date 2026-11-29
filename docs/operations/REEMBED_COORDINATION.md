# Reembedding and catalog coordination

Catalog maintenance and fact reembedding use a single durable database lock.
The lock has no automatic expiry: after a timeout or disconnected client,
SurrealDB may still be executing a submitted index operation. An ordinary
retry refuses to steal the lock.

After an interrupted or failed catalog operation, including a failed first
catalog on a fresh database, stop all submitters sharing the database and
verify that no server-side index build or earlier submitter can resume. Only
then may an operator run the existing pre-start maintenance command with both
`--recover-ambiguous` and `--confirm-no-prior-submitter-can-resume`. Remote v4
maintenance also requires `SURREALDB_ALLOW_REMOTE_V4_INDEX_REBUILD=true`.
All database-sharing processes must run the version that observes this lock;
older processes do not participate in the protocol.

If reembedding stopped after removing the HNSW index, explicit recovery clears
the abandoned lock but catalog maintenance still reports the missing index.
Run `memory_mcp reembed` to resume: the CLI admits a missing HNSW only when the
embedding state is `failed` or `rebuilding`, all migrations are complete, the
rest of the schema passes verification, and the v4 preflight permits recovery.
It does not steal a lock. A stopped process can leave one behind, so perform
the explicit recovery above first when necessary. The command recreates the
index and records `ready` only after a successful pass. Verify all vector
signatures and dimensions, the index and an actual semantic query before
reopening semantic search or enabling backfill.

The CLI can also recover a SaaS tenant database with a completed tenant catalog;
configure its connection and active namespace for that tenant. The catalog
readiness gate prevents the HTTP task scheduler from binding a tenant while its
embedding index is absent, so use the CLI recovery path for that state. An
incomplete catalog claim still requires the explicit maintenance procedure above.
