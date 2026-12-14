//! Index definitions audited for the SurrealDB 4 transition, by database role.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DatabaseRole {
    PrimaryMemory,
    #[cfg(any(test, feature = "streamable-http"))]
    HttpTenant,
    #[cfg(any(test, feature = "streamable-http"))]
    Registry,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ManagedIndex {
    pub(crate) name: &'static str,
    pub(crate) table: &'static str,
    pub(crate) definition: &'static str,
}

const MEMORY_INDEXES: &[ManagedIndex] = &[
    ManagedIndex {
        name: "edge_temporal_idx",
        table: "edge",
        definition: "DEFINE INDEX edge_temporal_idx ON edge COLUMNS in, out, t_valid, t_invalid",
    },
    ManagedIndex {
        name: "fact_t_valid",
        table: "fact",
        definition: "DEFINE INDEX fact_t_valid ON TABLE fact FIELDS t_valid",
    },
    ManagedIndex {
        name: "episode_t_ref",
        table: "episode",
        definition: "DEFINE INDEX episode_t_ref ON TABLE episode FIELDS t_ref",
    },
    ManagedIndex {
        name: "edge_t_valid",
        table: "edge",
        definition: "DEFINE INDEX edge_t_valid ON TABLE edge FIELDS t_valid",
    },
    ManagedIndex {
        name: "claim_relation_left_active_idx",
        table: "claim_relation",
        definition: "DEFINE INDEX claim_relation_left_active_idx ON claim_relation COLUMNS left_claim_id, t_invalid_ingested",
    },
    ManagedIndex {
        name: "claim_relation_right_active_idx",
        table: "claim_relation",
        definition: "DEFINE INDEX claim_relation_right_active_idx ON claim_relation COLUMNS right_claim_id, t_invalid_ingested",
    },
    ManagedIndex {
        name: "claim_job_lease_idx",
        table: "claim_job",
        definition: "DEFINE INDEX claim_job_lease_idx ON claim_job COLUMNS status, lease_expires_at, job_id",
    },
    ManagedIndex {
        name: "inbox_revision_state_lease",
        table: "inbox_revision",
        definition: "DEFINE INDEX inbox_revision_state_lease ON inbox_revision FIELDS state, lease_expires_at",
    },
    ManagedIndex {
        name: "entity_aliases",
        table: "entity",
        definition: "DEFINE INDEX entity_aliases ON TABLE entity FIELDS aliases.*",
    },
    ManagedIndex {
        name: "community_members",
        table: "community",
        definition: "DEFINE INDEX community_members ON TABLE community FIELDS member_entities.*",
    },
    ManagedIndex {
        name: "community_summary_search",
        table: "community",
        definition: "DEFINE INDEX community_summary_search ON TABLE community COLUMNS summary FULLTEXT ANALYZER memory_fts BM25(1.2,0.75)",
    },
    ManagedIndex {
        name: "fact_embedding_hnsw",
        table: "fact",
        definition: "DEFINE INDEX fact_embedding_hnsw ON TABLE fact FIELDS embedding HNSW DIMENSION __FACT_EMBEDDING_DIMENSION__ DIST EUCLIDEAN TYPE F32 EFC 150 M 12 M0 24 LM 0.40242960438184466f",
    },
];

#[cfg(test)]
const REGISTRY_AUDIT_INDEX: ManagedIndex = ManagedIndex {
    name: "idx_audit_event_account",
    table: "audit_event",
    definition: "DEFINE INDEX IF NOT EXISTS idx_audit_event_account ON audit_event FIELDS account_id, occurred_at",
};

pub(crate) fn managed_indexes_for_role(role: DatabaseRole) -> &'static [ManagedIndex] {
    match role {
        DatabaseRole::PrimaryMemory => MEMORY_INDEXES,
        #[cfg(any(test, feature = "streamable-http"))]
        DatabaseRole::HttpTenant => MEMORY_INDEXES,
        #[cfg(any(test, feature = "streamable-http"))]
        DatabaseRole::Registry => &[],
    }
}

#[cfg(test)]
pub(crate) fn registry_audit_index() -> ManagedIndex {
    REGISTRY_AUDIT_INDEX
}
