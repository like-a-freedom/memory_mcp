//! CLI module — clap-based command surface shared between runtime modes
//! (serve / watch / reembed) and one-shot memory tool subcommands.

// Only the administrator commands use this, so it is compiled exactly when
// they are: the module reads the HTTP profile's mode constant and must not pull
// `crate::http` into a build that does not have `streamable-http`.
#[cfg(all(feature = "streamable-http", feature = "control-plane"))]
pub mod admin_config;
pub mod args;
pub mod commands;
pub mod runtime;

use std::future::Future;
use std::pin::Pin;

use clap::{Parser, Subcommand};

use crate::service::{MemoryError, MemoryService};

pub use runtime::{
    build_memory_service, log_session_duration, log_startup, run_reembed_mode, run_stdio_server,
};

/// `memory_mcp` command-line interface.
///
/// With no subcommand (or with `serve`), runs the stdio MCP server.
/// One-shot memory-operation subcommands print `ToolResponse<T>` as pretty JSON
/// to stdout. The lifecycle command uses its documented operation/result
/// envelope; operational modes and `init` have their own output contracts.
#[derive(Debug, Parser)]
#[command(
    name = "memory_mcp",
    version,
    about = "Memory MCP — long-term memory for AI agents (stdio MCP server or one-shot CLI)",
    long_about = None,
)]
pub struct Cli {
    /// Subcommand to run. If omitted, defaults to stdio MCP server mode.
    #[command(subcommand)]
    pub command: Option<Command>,
}

/// Available subcommands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Run the stdio MCP server (default when no subcommand is given).
    Serve,
    /// Rebuild all fact embeddings for the current embedding provider/model.
    Reembed(args::ReembedArgs),
    /// Inspect and run lifecycle maintenance operations.
    Lifecycle(args::LifecycleArgs),
    /// Print copy-paste configuration for an MCP host without changing files.
    Init(args::InitArgs),
    /// Store observations and report each result in input order. Reads JSON from stdin or --file.
    Remember(args::AgentArgs),
    /// Read evidence by query, hints, IDs or cursor. Reads JSON from stdin or --file.
    Recall(args::AgentArgs),
    /// Withdraw sources or claims by ID and reason, preserving history. Reads JSON from stdin or --file.
    Retract(args::AgentArgs),
    /// Store raw source material as an episode (source_type, source_id, content).
    /// Requires `--source-type`, `--source-id`, `--content`, `--t-ref` (ISO 8601).
    /// Output: ToolResponse with status, episode_id. Next step: `extract --episode-id <id>`.
    Ingest(args::IngestArgs),
    /// Import a local file or public URL explicitly as an operator action.
    /// Agent-facing MCP `content` fields remain literal and never initiate I/O.
    Import(args::OperatorImportArgs),
    /// Extract entities, facts, and relationships from an episode or inline content.
    /// Provide exactly one input: `--episode-id` (from ingest) or `--content` inline.
    /// Extract evidence is included by default within the bounded response limit;
    /// pass `--compact` to omit statement/quote pairs. Output: ToolResponse with
    /// lists of entities and facts. Next step: `resolve`
    /// to deduplicate aliases, or `assemble-context` to query stored facts.
    Extract(args::ExtractArgs),
    /// Resolve entity aliases to a canonical entity id (deduplication).
    /// Merges `--aliases` under `--canonical-name` for `--entity-type`.
    /// Output: ToolResponse with canonical_id. Run after extraction to clean up entities.
    Resolve(args::ResolveArgs),
    /// Invalidate a fact while preserving historical traceability.
    /// Requires `--fact-id`, `--reason`, `--t-invalid` (ISO 8601).
    /// Marks the fact as no longer valid without deleting it.
    Invalidate(args::InvalidateArgs),
    /// Explain context items with provenance-ready citations.
    /// Takes a JSON array from `assemble-context` output as `--context-items`.
    /// Output: ToolResponse with source snippets and provenance data.
    Explain(args::ExplainArgs),
    /// Assemble ranked, relevant context for a query.
    /// Searches stored facts matching `--query` in the process Active Namespace.
    /// Output: ToolResponse with ranked context_items. Next step: pipe items to `explain`.
    AssembleContext(args::AssembleContextArgs),
    /// Internal: capture a scope-free lifecycle event (hidden from --help).
    /// Consumed by hook scripts, not a public tool. Legacy scope/project event fields are rejected.
    #[command(hide = true)]
    LifecycleCapture(args::LifecycleCaptureArgs),
    /// Prepare or verify an offline primary upgrade on isolated copies.
    #[command(subcommand)]
    AgentUpgrade(args::AgentUpgrade),
    /// Run the explicit pre-start SurrealDB 4 maintenance for stdio storage.
    SurrealdbV4Maintenance(args::SurrealdbV4MaintenanceArgs),
    /// Administrator commands: create/recover, and the deployment's browser
    /// authentication methods.
    ///
    /// Runs before MemoryService/NER construction. Connects directly
    /// to the control registry.
    #[cfg(all(feature = "streamable-http", feature = "control-plane"))]
    Admin(args::AdminArgs),
    /// Internal: recall scope-free lifecycle context (hidden from --help).
    /// Consumed by hook scripts, not a public tool. Legacy scope/project event fields are rejected.
    #[command(hide = true)]
    LifecycleRecall(args::LifecycleRecallArgs),
}

/// Erased one-shot runner: executes a CLI tool subcommand against a built
/// service. Each runner captures its own clap `*Args` at construction time,
/// so dispatch can build the service once and run any one-shot subcommand
/// through a single code path.
// Clippy: the nested boxed-future type is inherent to erasing heterogeneous
// async runners; unwrapping it into a struct adds noise without clarity.
#[allow(clippy::type_complexity)]
pub type OneShotRunner = Box<
    dyn for<'a> FnOnce(
            &'a MemoryService,
        )
            -> Pin<Box<dyn Future<Output = Result<(), MemoryError>> + Send + 'a>>
        + Send,
>;

impl Command {
    /// Stable log label for the startup log. Single source of truth for
    /// mode names — `runner.rs` derives its startup log from here.
    pub fn mode_label(&self) -> &'static str {
        match self {
            Command::Serve => "serve",
            Command::Reembed(_) => "reembed",
            Command::Lifecycle(_) => "cli.lifecycle",
            Command::Init(_) => "cli.init",
            Command::Remember(_) => "cli.remember",
            Command::Recall(_) => "cli.recall",
            Command::Retract(_) => "cli.retract",
            Command::Ingest(_) => "cli.ingest",
            Command::Import(_) => "cli.import",
            Command::Extract(_) => "cli.extract",
            Command::Resolve(_) => "cli.resolve",
            Command::Invalidate(_) => "cli.invalidate",
            Command::Explain(_) => "cli.explain",
            Command::AssembleContext(_) => "cli.assemble_context",
            Command::LifecycleCapture(_) => "cli.lifecycle_capture",
            Command::LifecycleRecall(_) => "cli.lifecycle_recall",
            Command::AgentUpgrade(_) => "cli.agent_upgrade",
            Command::SurrealdbV4Maintenance(_) => "cli.surrealdb_v4_maintenance",
            #[cfg(all(feature = "streamable-http", feature = "control-plane"))]
            Command::Admin(_) => "cli.admin",
        }
    }

    /// Returns the erased one-shot runner for one-shot tool subcommands.
    ///
    /// Each runner captures its clap `*Args`, so `runner.rs` can build the
    /// service once and dispatch every one-shot subcommand through a single
    /// code path. The service modes (serve / watch / reembed / init) return
    /// `None` and are dispatched before this is reached.
    pub fn into_one_shot(self) -> Option<OneShotRunner> {
        macro_rules! one_shot {
            ($runner:ident, $args:expr) => {
                Some(Box::new(move |service| {
                    Box::pin(commands::$runner(service, $args))
                }))
            };
        }

        match self {
            Command::Serve
            | Command::Reembed(_)
            | Command::Init(_)
            | Command::AgentUpgrade(_)
            | Command::SurrealdbV4Maintenance(_) => None,
            Command::Lifecycle(args) => one_shot!(run_lifecycle, args),
            Command::Remember(args) => one_shot!(run_remember, args),
            Command::Recall(args) => one_shot!(run_recall, args),
            Command::Retract(args) => one_shot!(run_retract, args),
            Command::Ingest(args) => one_shot!(run_ingest, args),
            Command::Import(args) => one_shot!(run_import, args),
            Command::Extract(args) => one_shot!(run_extract, args),
            Command::Resolve(args) => one_shot!(run_resolve, args),
            Command::Invalidate(args) => one_shot!(run_invalidate, args),
            Command::Explain(args) => one_shot!(run_explain, args),
            Command::AssembleContext(args) => one_shot!(run_assemble_context, args),
            Command::LifecycleCapture(args) => one_shot!(run_lifecycle_capture, args),
            Command::LifecycleRecall(args) => one_shot!(run_lifecycle_recall, args),
            #[cfg(all(feature = "streamable-http", feature = "control-plane"))]
            Command::Admin(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_includes_evidence_by_default_and_accepts_compact_mode() {
        let default =
            Cli::try_parse_from(["memory_mcp", "extract", "--episode-id", "episode:test"])
                .expect("default evidence extraction parses");
        let Some(Command::Extract(default_args)) = default.command else {
            panic!("expected extract command");
        };
        assert!(!default_args.compact);

        let compact = Cli::try_parse_from([
            "memory_mcp",
            "extract",
            "--episode-id",
            "episode:test",
            "--compact",
        ])
        .expect("compact evidence extraction parses");
        let Some(Command::Extract(compact_args)) = compact.command else {
            panic!("expected extract command");
        };
        assert!(compact_args.compact);
    }

    #[test]
    fn lifecycle_subcommand_parses_typed_operation() {
        let cli = Cli::try_parse_from(["memory_mcp", "lifecycle", "recompute-decay", "--dry-run"])
            .expect("lifecycle command should parse");

        let Some(Command::Lifecycle(args)) = cli.command else {
            panic!("expected lifecycle command");
        };
        std::assert_matches!(
            args.operation,
            args::LifecycleOperation::RecomputeDecay {
                dry_run: true,
                confirmed: false
            }
        );
    }

    #[test]
    fn archive_candidates_parser_preserves_target_and_dry_run_arguments() {
        let cli = Cli::try_parse_from([
            "memory_mcp",
            "lifecycle",
            "archive-candidates",
            "episode:test",
            "--dry-run",
        ])
        .expect("archive-candidates command should parse");
        let Some(Command::Lifecycle(parsed)) = cli.command else {
            panic!("expected lifecycle command");
        };

        assert_eq!(
            parsed.operation,
            args::LifecycleOperation::ArchiveCandidates {
                target_ids: vec!["episode:test".to_string()],
                dry_run: true,
                confirmed: false,
            }
        );
    }

    #[test]
    fn restore_archived_parser_preserves_confirmation_argument() {
        let cli = Cli::try_parse_from([
            "memory_mcp",
            "lifecycle",
            "restore-archived",
            "episode:test",
            "--confirmed",
        ])
        .expect("restore-archived command should parse");
        let Some(Command::Lifecycle(parsed)) = cli.command else {
            panic!("expected lifecycle command");
        };

        assert_eq!(
            parsed.operation,
            args::LifecycleOperation::RestoreArchived {
                target_ids: vec!["episode:test".to_string()],
                confirmed: true,
            }
        );
    }

    #[test]
    fn rebuild_communities_parser_preserves_dry_run_arguments() {
        let cli = Cli::try_parse_from([
            "memory_mcp",
            "lifecycle",
            "rebuild-communities",
            "--dry-run",
        ])
        .expect("rebuild-communities command should parse");
        let Some(Command::Lifecycle(parsed)) = cli.command else {
            panic!("expected lifecycle command");
        };

        assert_eq!(
            parsed.operation,
            args::LifecycleOperation::RebuildCommunities {
                dry_run: true,
                confirmed: false,
            }
        );
    }

    #[test]
    fn surrealdb_v4_maintenance_requires_the_primary_role() {
        let cli = Cli::try_parse_from([
            "memory_mcp",
            "surrealdb-v4-maintenance",
            "--role",
            "primary",
        ])
        .expect("maintenance command should parse");
        let Some(Command::SurrealdbV4Maintenance(args)) = cli.command else {
            panic!("expected SurrealDB maintenance command");
        };
        assert_eq!(args.role, "primary");
        assert!(!args.recover_ambiguous);
        assert!(!args.confirm_no_prior_submitter_can_resume);
    }

    #[test]
    fn surrealdb_v4_maintenance_requires_both_recovery_confirmations() {
        assert!(
            Cli::try_parse_from([
                "memory_mcp",
                "surrealdb-v4-maintenance",
                "--role",
                "primary",
                "--recover-ambiguous",
            ])
            .is_err()
        );
        assert!(
            Cli::try_parse_from([
                "memory_mcp",
                "surrealdb-v4-maintenance",
                "--role",
                "primary",
                "--confirm-no-prior-submitter-can-resume",
            ])
            .is_err()
        );
    }

    #[test]
    fn lifecycle_command_is_one_shot_and_has_stable_mode_label() {
        let cli = Cli::try_parse_from(["memory_mcp", "lifecycle", "dashboard"])
            .expect("lifecycle command should parse");
        let command = cli.command.expect("command");

        assert_eq!(command.mode_label(), "cli.lifecycle");
        assert!(command.into_one_shot().is_some());
    }
}
