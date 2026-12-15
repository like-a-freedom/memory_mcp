# Upgrade the full-text analyzer on v3 stores

[Migration 075](../../crates/memory-mcp/migrations/075_cyrillic_stemming.surql)
runs once per memory database, including existing databases through 074.
It moves Russian stemming ahead of transliteration in `memory_fts`. Changing
only the analyzer would leave old documents indexed under the previous rules.
The same script rebuilds four indexes synchronously.

| Table | Field | Index |
|---|---|---|
| `episode` | `content` | `episode_content_search` |
| `fact` | `content` | `fact_content_search` |
| `fact` | `index_keys` | `fact_index_keys_search` |
| `community` | `summary` | `community_summary_search` |

The script leaves stored text, source IDs, timestamps, revisions, embeddings
and grants alone. It requires no re-embedding. Search results can change even
when the source records are identical. See the [search checks](../evals/CYRILLIC_SEARCH.md).

## Prepare

1. For a v2 store, follow the [offline upgrade](../../README.md#offline-agent-memory-upgrade)
   first. Keep each binary paired with its own data and guides. Finish or
   recover an interrupted [re-embedding job](../../README.md#the-reembed-maintenance-command)
   with the matching binary before upgrading. When the fact vector index
   is missing, recovery requires every migration in that binary's catalog
   to be complete.
2. Stop old readers, writers and workers, including automatic restarts. A
   catalog lock coordinates participating processes. An older reader could
   still see a partially rebuilt index. Take a consistent backup and verify a
   [restore on an isolated copy](RESTORE_DRILL.md). Include both the registry
   and tenant stores for HTTP.
3. Rehearse on a copy with representative data. Allow room for the backup
   and index construction. Measure **the complete script** on the largest
   database. `SURREALDB_V4_MAINTENANCE_TIMEOUT_SECS` defaults to 1800 seconds
   per script, including all four rebuilds. Increase it and the external
   startup deadline if needed. A shorter active request deadline can still
   end the wait.
4. For a remote v4 server, first coordinate the
   [v4 maintenance window](../../README.md#remote-servers-and-v4-index-maintenance).
   Set `SURREALDB_ALLOW_REMOTE_V4_INDEX_REBUILD=true` only after all datastore
   nodes run v4 and older writers have stopped. Keep that acknowledgement
   for maintenance and startup.

## Apply and verify

Run one new binary with the normal database configuration. The primary
storage startup and the HTTP ready-tenant upgrade use the versioned memory
catalog. HTTP tenant schema 47 is shared by v3.0 and v3.1. A tenant can
already report 47 and still need script 075. Check the memory catalog and
the actual search result. For a scheduled pre-start upgrade use the command
for your profile.

```bash
# Stdio primary
memory_mcp surrealdb-v4-maintenance --role primary

# HTTP registry and ready tenants
memory_mcp_http surrealdb-v4-maintenance
```

Wait for completion before admitting traffic or starting other replicas. An
active migration renews its 30-second reservation every 10 seconds during
blocking DDL. Other processes may refuse startup while maintenance is active.
If another runner finishes while a retry is waiting, the retry cannot
reopen the completed script. It reads the ledger again before proceeding.

On an isolated copy, record a source with text such as `Проверка датчиков K-6`
using the older binary. Save its ID. After upgrade, run `recall` for
`датчик K-6`, check the original text by ID and confirm that `датчик K-60`
does not return that source. Repeat after a restart. In production, verify
known records using existing read access. Startup checks the analyzer order
and all four field bindings. A row marked `applied` alone cannot establish
that the actual definitions match.

## Interrupted maintenance

Keep traffic closed. Inspect the reported phase, the first failure and the
server's index build state. A client timeout can leave the database working
on the request. The client submits the script once per attempt. It cannot
infer cancellation from a dropped connection or an expired lease.

Resolve the cause first. For an ambiguous v4 maintenance claim, stop every
previous submitter and verify that no server-side operation can still finish
or resume. **Only after both checks**, repeat the matching pre-start command
with `--recover-ambiguous --confirm-no-prior-submitter-can-resume`. The
analyzer overwrite and rebuilds can run again after an interrupted attempt.
For missing indexes or definition drift, investigate the damaged schema or
restore a verified copy. Never edit old scripts, remove ledger entries or
mark an index complete manually.

For rollback, stop the new processes and restore the whole coordinated
pre-upgrade backup into clean locations with the previous binary. Recheck
known records before reopening access. Writes accepted after the backup
will be absent from the restored copy.
