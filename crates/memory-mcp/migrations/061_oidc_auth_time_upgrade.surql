-- A legacy session's auth_time was the cookie creation time, not an OIDC
-- authentication proof. Keep the session usable but require authentication
-- again for sensitive actions. Stop old servers before applying this upgrade.
-- The marker and reset commit together, so replay cannot reset new sessions.
DEFINE TABLE IF NOT EXISTS oidc_auth_time_upgrade SCHEMAFULL PERMISSIONS NONE;
DEFINE FIELD IF NOT EXISTS completed_at ON oidc_auth_time_upgrade TYPE datetime;

BEGIN TRANSACTION;
LET $completed = SELECT VALUE id FROM oidc_auth_time_upgrade:legacy;
IF array::len($completed) = 0 {
    UPDATE control_plane_session SET auth_time = d'1970-01-01T00:00:00Z';
    CREATE oidc_auth_time_upgrade:legacy SET completed_at = time::now();
};
COMMIT TRANSACTION;
