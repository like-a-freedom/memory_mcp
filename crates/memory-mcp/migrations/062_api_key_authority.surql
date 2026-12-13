-- A shared per-account write fence serializes all key issuance paths. The
-- record is created on first issuance and contains no tenant memory data.
DEFINE TABLE IF NOT EXISTS api_key_authority SCHEMAFULL PERMISSIONS NONE;
DEFINE FIELD IF NOT EXISTS revision ON api_key_authority TYPE int;
