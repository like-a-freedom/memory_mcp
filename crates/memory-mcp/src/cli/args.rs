use std::path::PathBuf;

use clap::{Args, Subcommand};

#[derive(Debug, Args)]
pub struct AgentArgs {
    /// Read one JSON request from a file instead of stdin (maximum 8 MiB).
    #[arg(long)]
    pub file: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct IngestArgs {
    /// Source type identifier — one of "email", "chat", "doc", "note", "code", "web", "other"
    #[arg(long)]
    pub source_type: String,
    /// Unique identifier within the source type (e.g. message-id, file path, URL)
    #[arg(long)]
    pub source_id: String,
    /// Raw content to store as the episode body
    #[arg(
        long,
        required_unless_present = "content_stdin",
        conflicts_with = "content_stdin"
    )]
    pub content: Option<String>,
    /// Read the episode body as UTF-8 from standard input (up to 8 MiB)
    #[arg(long)]
    pub content_stdin: bool,
    /// Reference (valid) time in ISO 8601 — e.g. "2026-06-30T10:00:00Z"
    #[arg(long)]
    pub t_ref: String,

    /// Override ingestion timestamp in ISO 8601 (defaults to now)
    #[arg(long)]
    pub t_ingested: Option<String>,

    /// Policy tags for content governance (repeatable: --policy-tag tag1 --policy-tag tag2)
    #[arg(long = "policy-tag")]
    pub policy_tags: Vec<String>,
}

/// Explicit operator-authorized source import. These arguments are only
/// available through the local CLI; agent-facing MCP content stays literal.
#[derive(Debug, Clone, Args)]
pub struct OperatorImportArgs {
    #[command(subcommand)]
    pub operation: OperatorImportOperation,
}

#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum OperatorImportOperation {
    /// Capture one literal session summary from stdin without reading paths or URLs.
    Session {
        #[arg(long, default_value = "session_summary")]
        source_type: String,
        #[arg(long)]
        t_ref: String,
        #[arg(long = "policy-tag")]
        policy_tags: Vec<String>,
    },
    /// Read one file beneath an explicitly selected root directory.
    File {
        /// Absolute directory that bounds the import.
        #[arg(long)]
        root: PathBuf,
        /// File path relative to --root; absolute paths and parent traversal are refused.
        #[arg(long)]
        path: PathBuf,
        /// Source type label, such as "doc" or "email".
        #[arg(long)]
        source_type: String,
        /// Reference (valid) time in ISO 8601.
        #[arg(long)]
        t_ref: String,
        /// Policy tags for content governance.
        #[arg(long = "policy-tag")]
        policy_tags: Vec<String>,
    },
    /// Fetch one public HTTP(S) document with no redirects or credentials.
    Url {
        /// Public URL without userinfo or credential-like query parameters.
        #[arg(long)]
        url: String,
        /// Source type label, such as "web".
        #[arg(long)]
        source_type: String,
        /// Reference (valid) time in ISO 8601.
        #[arg(long)]
        t_ref: String,
        /// Policy tags for content governance.
        #[arg(long = "policy-tag")]
        policy_tags: Vec<String>,
    },
}

#[derive(Debug, Args)]
pub struct ExtractArgs {
    /// Episode ID from a prior ingest call (mutually exclusive with --content/--text)
    #[arg(long)]
    pub episode_id: Option<String>,
    /// Raw content to extract from inline (mutually exclusive with --episode-id)
    #[arg(long)]
    pub content: Option<String>,
    /// Plain text alternative to --content (same semantics, different alias)
    #[arg(long)]
    pub text: Option<String>,
    /// Source type when using inline content (required if --content/--text used)
    #[arg(long)]
    pub source_type: Option<String>,
    /// Source ID when using inline content (required if --content/--text used)
    #[arg(long)]
    pub source_id: Option<String>,
    /// Reference time in ISO 8601 for inline content (required if --content/--text used)
    #[arg(long)]
    pub t_ref: Option<String>,

    /// Zero-shot classification labels for entity type detection (repeatable)
    #[arg(long = "zero-shot-label")]
    pub zero_shot_labels: Option<Vec<String>>,

    /// Omit statement/quote pairs and keep the compact extraction response.
    #[arg(long)]
    pub compact: bool,
}

#[derive(Debug, Args)]
pub struct ResolveArgs {
    /// Entity type — e.g. "person", "organization", "project", "concept"
    #[arg(long)]
    pub entity_type: String,
    /// Canonical (preferred) name that aliases should resolve to
    #[arg(long)]
    pub canonical_name: String,
    /// Alias names to merge under the canonical entity (repeatable: --aliases Alias1 --aliases Alias2)
    #[arg(long)]
    pub aliases: Vec<String>,
}

#[derive(Debug, Args)]
pub struct InvalidateArgs {
    /// Fact ID to invalidate (from extract or assemble-context output)
    #[arg(long)]
    pub fact_id: String,
    /// Human-readable reason for invalidation (stored in audit trail)
    #[arg(long)]
    pub reason: String,
    /// Invalidation time in ISO 8601 — e.g. "2026-06-30T00:00:00Z"
    #[arg(long)]
    pub t_invalid: String,
}

#[derive(Debug, Args, Default)]
pub struct ExplainArgs {
    /// JSON array of selections from `assemble-context`. Copy the returned IDs.
    /// Example: '[{"source_episode":"episode:abc","fact_id":"fact:def"}]'
    #[arg(long)]
    pub context_items: String,
    /// Select one context item by its zero-based index.
    #[arg(long)]
    pub item_offset: Option<usize>,
    /// Zero-based Unicode scalar offset into the selected source.
    #[arg(long)]
    pub source_offset: Option<usize>,
    /// Maximum Unicode scalars for an explicit source read (at most 8000, requires --source-offset).
    #[arg(long)]
    pub source_limit_scalars: Option<usize>,
    /// Zero-based provenance continuation offset.
    #[arg(long)]
    pub provenance_offset: Option<usize>,
}

#[derive(Debug, Args)]
pub struct AssembleContextArgs {
    /// Natural language query — facts will be ranked by relevance to this text
    #[arg(long)]
    pub query: String,

    /// Filter by fact type (repeatable: --fact-type commitment --fact-type preference)
    #[arg(long = "fact-type")]
    pub fact_types: Vec<String>,
    /// Point-in-time query in ISO 8601 — only facts valid at this time (default: now)
    #[arg(long, default_value = "")]
    pub as_of: String,
    /// World-valid time, independent from when the server learned the fact
    #[arg(long)]
    pub valid_at: Option<String>,
    /// Knowledge timestamp resolved to the last committed revision at or before it
    #[arg(long)]
    pub known_at: Option<String>,
    /// Exact server-owned knowledge revision (mutually exclusive with --known-at)
    #[arg(long)]
    pub known_revision: Option<i64>,
    /// Maximum number of context items to return (default: 5)
    #[arg(long, default_value_t = 5)]
    pub budget: i32,
    /// View mode — "current" (default), "all", or "diff"
    #[arg(long = "view-mode")]
    pub view_mode: Option<String>,
    /// Temporal window start in ISO 8601
    #[arg(long)]
    pub window_start: Option<String>,
    /// Temporal window end in ISO 8601
    #[arg(long)]
    pub window_end: Option<String>,
}

/// Arguments for the `reembed` maintenance command.
#[derive(Debug, Clone, Args)]
pub struct ReembedArgs {
    /// Maximum number of failed facts before aborting.
    ///
    /// Default: 10% of total (minimum 10). Use 0 for fail-fast behavior.
    #[arg(long)]
    pub max_failures: Option<usize>,

    /// Retry only facts that failed in a previous reembed run.
    #[arg(long)]
    pub retry_failed: bool,
}

#[derive(Debug, Clone, Args)]
pub struct LifecycleArgs {
    #[command(subcommand)]
    pub operation: LifecycleOperation,
}

#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum LifecycleOperation {
    /// Show active-fact, archival-candidate, and community counts.
    Dashboard,
    /// Archive explicit episode IDs after confirmation.
    ArchiveCandidates {
        /// Episode IDs to archive.
        #[arg(required = true)]
        target_ids: Vec<String>,
        /// Validate and report targets without changing storage.
        #[arg(long)]
        dry_run: bool,
        /// Required for a mutating archive operation.
        #[arg(long)]
        confirmed: bool,
    },
    /// Restore explicit archived episode IDs after confirmation.
    RestoreArchived {
        /// Episode IDs to restore.
        #[arg(required = true)]
        target_ids: Vec<String>,
        /// Required because restoration changes storage.
        #[arg(long)]
        confirmed: bool,
    },
    /// Run confidence-decay maintenance using configured lifecycle policy.
    RecomputeDecay {
        /// Report without invalidating facts.
        #[arg(long)]
        dry_run: bool,
        /// Required for a mutating decay pass.
        #[arg(long)]
        confirmed: bool,
    },
    /// Rebuild derived communities from active graph edges.
    RebuildCommunities {
        /// Report without rebuilding communities.
        #[arg(long)]
        dry_run: bool,
        /// Required for a mutating rebuild.
        #[arg(long)]
        confirmed: bool,
    },
}

#[derive(Debug, Clone, Args)]
pub struct InitArgs {
    /// Host configuration target: vscode, claude-desktop, codex, zed, or env.
    #[arg(long, value_name = "TARGET", default_value = "vscode")]
    pub target: String,
}

/// Internal lifecycle-capture args — consumed by hook scripts, not a public tool.
///
/// Hidden from `--help` via `#[command(hide = true)]` on the subcommand variant.
#[derive(Debug, Args)]
pub struct LifecycleCaptureArgs {
    /// JSON-encoded scope-free `NormalizedHostEvent` (event kind, task fingerprint, policy tags, and bounded content).
    #[arg(long)]
    pub event: String,
    /// JSON-encoded `InvocationContext` (origin, session_id, etc.)
    #[arg(long)]
    pub context: String,
}

#[derive(Debug, Args)]
pub struct AdminArgs {
    #[command(subcommand)]
    pub operation: AdminOperation,
}

#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum AdminOperation {
    /// Create a new administrator (CLI path).
    Create {
        /// Canonical username (ASCII lowercase a-z0-9._-, 3-64 chars).
        #[arg(long)]
        username: String,
    },
    /// Recover an administrator by issuing a reset code.
    Recover {
        /// Canonical username to recover.
        #[arg(long)]
        username: String,
    },
    /// Change the deployment's browser authentication methods (ADR-0057).
    ///
    /// Turning a method off is the deployment's only "switch". Startup
    /// reconciliation adds methods and refuses to drop one, so this is the only
    /// path to "SSO only".
    AuthMethods(AuthMethodsArgs),
}

#[derive(Debug, Clone, PartialEq, Eq, Args)]
pub struct AuthMethodsArgs {
    #[command(subcommand)]
    pub operation: AuthMethodsOperation,
}

#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum AuthMethodsOperation {
    /// Remove one method from the durable policy, then restart with the
    /// method left out of `MEMORY_MCP_HTTP_AUTH_METHODS`.
    ///
    /// Refuses a method the configuration still enables, because the next start
    /// would add it straight back, and refuses to remove the local method while
    /// no operator identity is configured (ADR-0057).
    Remove {
        /// The method to remove: `local` or `oidc`.
        #[arg(long)]
        method: String,
    },
}

/// Internal lifecycle-recall args — consumed by hook scripts, not a public tool.
///
/// Hidden from `--help` via `#[command(hide = true)]` on the subcommand variant.
#[derive(Debug, Args)]
pub struct LifecycleRecallArgs {
    /// JSON-encoded scope-free `NormalizedHostEvent` (event kind, task fingerprint, policy tags, and bounded content).
    #[arg(long)]
    pub event: String,
    /// JSON-encoded `InvocationContext` (origin, session_id, etc.)
    #[arg(long)]
    pub context: String,
}

#[derive(Debug, Args)]
pub struct SurrealdbV4MaintenanceArgs {
    /// Database role to maintain. The stdio binary supports `primary`.
    #[arg(long, value_parser = ["primary"])]
    pub role: String,
    /// Recover an interrupted maintenance attempt after confirming prior submitters stopped.
    #[arg(long, requires = "confirm_no_prior_submitter_can_resume")]
    pub recover_ambiguous: bool,
    /// Confirm that no earlier maintenance process or server-side rebuild can resume.
    #[arg(long, requires = "recover_ambiguous")]
    pub confirm_no_prior_submitter_can_resume: bool,
}

#[derive(Debug, Subcommand)]
pub enum AgentUpgrade {
    /// Back up the stopped store, rehearse, convert and verify in a new directory.
    Prepare(UpgradeBinding),
    /// Copy an offline SurrealKV store and inspect its ledger without applying migrations.
    Inspect(UpgradeBinding),
    /// Rehearse schema migration and identity mapping twice on a new offline copy.
    Rehearse(UpgradeBinding),
    /// Convert a fresh isolated copy matching an offline inspection.
    Convert {
        #[command(flatten)]
        binding: UpgradeBinding,
        #[arg(long)]
        manifest: PathBuf,
    },
    /// Continue an interrupted conversion against its original inspection.
    Resume {
        #[command(flatten)]
        binding: UpgradeBinding,
        #[arg(long)]
        manifest: PathBuf,
    },
    /// Compare a working copy against the original offline inspection report.
    Verify {
        #[command(flatten)]
        binding: UpgradeBinding,
        #[arg(long)]
        manifest: PathBuf,
    },
}

#[derive(Debug, Args)]
pub struct UpgradeBinding {
    #[arg(long)]
    pub source: PathBuf,
    #[arg(long)]
    pub destination: PathBuf,
    #[arg(long)]
    pub namespace: String,
    #[arg(long)]
    pub database: String,
}
