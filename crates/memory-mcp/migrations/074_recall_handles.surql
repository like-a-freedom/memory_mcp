-- HTTP tenant namespace only. The client holds the random decryption key.
DEFINE TABLE IF NOT EXISTS recall_handle SCHEMAFULL;
DEFINE FIELD IF NOT EXISTS actor ON recall_handle TYPE string;
DEFINE FIELD IF NOT EXISTS issuer ON recall_handle TYPE string;
DEFINE FIELD IF NOT EXISTS touched ON recall_handle TYPE datetime;
DEFINE FIELD IF NOT EXISTS expires ON recall_handle TYPE datetime;
DEFINE FIELD IF NOT EXISTS sealed ON recall_handle TYPE string;
DEFINE INDEX IF NOT EXISTS recall_handle_actor ON recall_handle FIELDS actor, expires;
DEFINE INDEX IF NOT EXISTS recall_handle_expiry ON recall_handle FIELDS expires;
DEFINE INDEX IF NOT EXISTS recall_handle_issuer ON recall_handle FIELDS issuer;
-- Serialize competing admissions without a table-wide read lock.
DEFINE TABLE IF NOT EXISTS recall_admission SCHEMAFULL;
DEFINE FIELD IF NOT EXISTS sequence ON recall_admission TYPE int;
