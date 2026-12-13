// All non-empty subsets of the three separately approvable operations.
macro_rules! grant_cases {
    ($case:ident) => {
        $case!(candidate_grants_read, &["memory:read"], &["recall"]);
        $case!(candidate_grants_write, &["memory:write"], &["remember"]);
        $case!(candidate_grants_retract, &["memory:retract"], &["retract"]);
        $case!(
            candidate_grants_read_write,
            &["memory:read", "memory:write"],
            &["recall", "remember"]
        );
        $case!(
            candidate_grants_read_retract,
            &["memory:read", "memory:retract"],
            &["recall", "retract"]
        );
        $case!(
            candidate_grants_write_retract,
            &["memory:write", "memory:retract"],
            &["remember", "retract"]
        );
        $case!(
            candidate_grants_full,
            &["memory:read", "memory:write", "memory:retract"],
            &["recall", "remember", "retract"]
        );
    };
}
pub(crate) use grant_cases;
