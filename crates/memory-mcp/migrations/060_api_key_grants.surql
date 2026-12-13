-- Existing active keys retain their previous read/write entitlement only.
-- The marker and backfill commit together: a replay must never grant rights
-- to a key subsequently created with missing grants. All old servers must be
-- stopped while this control migration runs.
DEFINE FIELD IF NOT EXISTS grants ON api_key TYPE option<array<string>>;
DEFINE TABLE IF NOT EXISTS api_key_grant_upgrade SCHEMAFULL PERMISSIONS NONE;
DEFINE FIELD IF NOT EXISTS completed_at ON api_key_grant_upgrade TYPE datetime;

BEGIN TRANSACTION;
LET $completed = SELECT VALUE id FROM api_key_grant_upgrade:legacy;
IF array::len($completed) = 0 {
    UPDATE api_key SET grants = ['memory:read', 'memory:write']
        WHERE grants IS NONE AND status = 'active'
          AND (expires_at IS NONE OR expires_at > time::now());
    CREATE api_key_grant_upgrade:legacy SET completed_at = time::now();
};
COMMIT TRANSACTION;
