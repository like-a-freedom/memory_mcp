-- No implicit upgrade. A missing decision is never an authorization.
DEFINE FIELD IF NOT EXISTS allow_retract ON api_key_authority TYPE option<bool>;

-- Synchronous with the policy change. A later opt-in cannot revive old keys.
DEFINE EVENT IF NOT EXISTS revoke_withdrawal_keys ON TABLE api_key_authority
    WHEN $before.allow_retract = true AND $after.allow_retract != true
    THEN {
        LET $owner = record::id($before.id);
        UPDATE api_key SET status = 'revoked', version += 1
            WHERE account_id = $owner AND status = 'active' AND grants CONTAINS 'memory:retract';
    };
