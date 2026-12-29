//! HTTP SaaS profile composition root. Loads `HttpConfig`
//! from environment, builds `HttpState`, runs the signal watcher,
//! and serves until shutdown.

use std::io::Write;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use memory_mcp::http::composition::HttpProductionComposition;
use memory_mcp::http::config::HttpConfig;
use memory_mcp::http::router;
use memory_mcp::http::runtime::{bootstrap, signal as signal_watcher};
use memory_mcp::http::server;
use memory_mcp::logging::StdoutLogger;

/// Record a failure that happens after logging is installed.
///
/// The subscriber is installed before configuration is read, so every failure
/// from that point — a config parse, a validation, a bind failure, a cleanup
/// failure — goes through the same sink, level and format as the rest of the
/// process, and joins the stream an operator already collects.
fn log_failure(op: &str, error: &dyn std::fmt::Display) {
    let mut event = std::collections::HashMap::from([
        ("op".to_string(), serde_json::Value::String(op.to_string())),
        (
            "error".to_string(),
            serde_json::Value::String(error.to_string()),
        ),
    ]);
    if op == "http.maintenance_failed" {
        // Static operator instructions survive redaction; backend details,
        // credentials and caller-controlled values remain in the error field.
        event.insert(
            "guidance".to_string(),
            serde_json::Value::String(
                concat!(
                    "Keep HTTP offline: partial conversion possible. Preserve the pre-upgrade backup. ",
                    "Check upgrade preconditions; resume with SURREAL_EXPERIMENTAL_UPGRADE_FROM_3X=true ",
                    "or restore the coordinated backup."
                )
                .to_string(),
            ),
        );
    }
    memory_mcp::logging::emit(event, memory_mcp::logging::LogLevel::Error);
}

/// Record glibc's allocator tunables and this process's `mallinfo2` summary.
///
/// glibc reads these variables once, at first allocation, so an operator who
/// inspects a *shell's* environment sees something different from what this
/// process is running with. Logging them beside the footprint numbers is what
/// makes "the heap never shrank" diagnosable. The trim threshold controls
/// when glibc attempts automatic trimming; its value does not determine
/// `mallinfo2.keepcost` directly.
fn log_glibc_tunables() {
    let mut event = std::collections::HashMap::from([(
        "op".to_string(),
        serde_json::Value::String("http.glibc_tunables".to_string()),
    )]);
    for (name, value) in memory_mcp::control::local_admin::heap::effective_glibc_tunables() {
        event.insert(name.to_string(), serde_json::Value::String(value));
    }
    memory_mcp::logging::emit(event, memory_mcp::logging::LogLevel::Debug);
}

#[derive(Debug, Parser)]
#[command(name = "memory_mcp_http", version)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Prepare and verify an offline HTTP upgrade without starting workers.
    AgentUpgrade {
        #[command(subcommand)]
        action: AgentUpgrade,
    },
    /// Run SurrealDB 4 maintenance without starting HTTP workers or a listener.
    SurrealdbV4Maintenance(MaintenanceArgs),
}

#[derive(Debug, Subcommand)]
enum AgentUpgrade {
    /// Back up stopped embedded stores, rehearse, convert and verify in a new directory.
    Prepare {
        #[arg(long)]
        destination: std::path::PathBuf,
    },
    /// Reconcile the registry and tenant databases on dedicated restored targets.
    Inspect,
    /// Rehearse tenant conversion on a fresh copy of the embedded stores.
    Rehearse(CopyArgs),
    /// Convert a fresh embedded copy, checkpointing each tenant.
    Convert(CopyArgs),
    /// Resume mapping from a matching source, report and conversion journal.
    Resume(CopyArgs),
    /// Compare all registry and tenant inventories against the protected inspection.
    Verify(ManifestArgs),
    /// Apply control migrations 060–063 to a new embedded copy and verify the grant transition.
    UpgradeGrants(CopyArgs),
    /// Check the authorized credential transition after migrations 060–063.
    VerifyGrants(ManifestArgs),
}

#[derive(Debug, Args)]
struct CopyArgs {
    #[arg(long)]
    manifest: std::path::PathBuf,
    #[arg(long)]
    destination: std::path::PathBuf,
}

#[derive(Debug, Args)]
struct ManifestArgs {
    #[arg(long)]
    manifest: std::path::PathBuf,
}

#[derive(Debug, Args)]
struct MaintenanceArgs {
    /// Recover an interrupted maintenance attempt after confirming prior submitters stopped.
    #[arg(long, requires = "confirm_no_prior_submitter_can_resume")]
    recover_ambiguous: bool,
    /// Confirm no earlier maintenance process or server-side rebuild can resume.
    #[arg(long, requires = "recover_ambiguous")]
    confirm_no_prior_submitter_can_resume: bool,
}

async fn run_upgrade(action: AgentUpgrade) -> Result<(), memory_mcp::MemoryError> {
    use memory_mcp::logging::upgrade;
    type Http = HttpProductionComposition;
    let label = match &action {
        AgentUpgrade::Prepare { .. } => "prepare",
        AgentUpgrade::Rehearse(_) => "rehearse",
        AgentUpgrade::Convert(_) => "convert",
        AgentUpgrade::Resume(_) => "resume",
        AgentUpgrade::Inspect => "inspect",
        AgentUpgrade::Verify(_) => "verify",
        AgentUpgrade::UpgradeGrants(_) => "upgrade-grants",
        AgentUpgrade::VerifyGrants(_) => "verify-grants",
    };
    upgrade::run(label, async {
        let cfg = HttpConfig::from_env()?;
        upgrade::phase("validate_config");
        cfg.validate()?;
        upgrade::phase(label);
        let response = match action {
            AgentUpgrade::Prepare { destination } => {
                Http::prepare_agent_storage(&cfg, &destination).await
            }
            AgentUpgrade::Rehearse(args) | AgentUpgrade::Convert(args) => {
                Http::convert_agent_storage(&cfg, &args.manifest, &args.destination, false).await
            }
            AgentUpgrade::Resume(args) => {
                Http::convert_agent_storage(&cfg, &args.manifest, &args.destination, true).await
            }
            AgentUpgrade::Inspect => Http::inspect_agent_storage(&cfg).await,
            AgentUpgrade::Verify(args) => {
                Http::verify_agent_storage(&cfg, &args.manifest, false).await
            }
            AgentUpgrade::UpgradeGrants(args) => {
                Http::upgrade_agent_grants(&cfg, &args.manifest, &args.destination).await
            }
            AgentUpgrade::VerifyGrants(args) => {
                Http::verify_agent_storage(&cfg, &args.manifest, true).await
            }
        }?;
        upgrade::phase("report");
        let mut stdout = std::io::stdout().lock();
        let failed = |_| memory_mcp::MemoryError::Storage("upgrade report delivery failed".into());
        serde_json::to_writer_pretty(&mut stdout, &response)
            .map_err(|_| memory_mcp::MemoryError::Storage("invalid upgrade report".into()))?;
        writeln!(stdout)
            .and_then(|_| stdout.flush())
            .map_err(failed)
    })
    .await
}

async fn run_maintenance(command: Command) -> ExitCode {
    let args = match command {
        Command::AgentUpgrade { action } => {
            return match run_upgrade(action).await {
                Ok(()) => ExitCode::SUCCESS,
                Err(_) => ExitCode::from(2),
            };
        }
        Command::SurrealdbV4Maintenance(args) => args,
    };
    let failure = "http.maintenance_failed";
    let cfg = match HttpConfig::from_env() {
        Ok(config) => config,
        Err(err) => {
            log_failure(failure, &err);
            return ExitCode::from(2);
        }
    };
    if let Err(err) = cfg.validate() {
        log_failure(failure, &err);
        return ExitCode::from(2);
    }
    let report=HttpProductionComposition::run_surrealdb_v4_maintenance(
            &cfg,args.recover_ambiguous,args.confirm_no_prior_submitter_can_resume
        ).await.map(|(ready_tenants,tenant_databases)| serde_json::json!({
            "status":"completed","role":"http","ready_tenants":ready_tenants,"tenant_databases":tenant_databases,
        }));
    match report {
        Ok(response) => {
            let mut stdout = std::io::stdout().lock();
            if let Err(error) = serde_json::to_writer_pretty(&mut stdout, &response) {
                log_failure(failure, &error);
                return ExitCode::FAILURE;
            }
            if let Err(error) = writeln!(stdout) {
                log_failure(failure, &error);
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            log_failure(failure, &err);
            ExitCode::from(2)
        }
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let logger = StdoutLogger::from_env();
    // Install the file sink before anything logs or reads configuration, so
    // `MEMORY_LOG_FILE` means the same here as in the stdio profile. It used
    // to be installed only by the stdio runner, and this binary silently kept
    // writing to stderr no matter what the variable said.
    memory_mcp::logging::install_log_file_from_env();
    // Build the process-wide `tracing` subscriber before anything logs, so the
    // sink and the format/colour environment are read once, up front.
    memory_mcp::logging::install();
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => error.exit(),
    };
    if let Some(command) = cli.command {
        return run_maintenance(command).await;
    }

    let cfg = match HttpConfig::from_env() {
        Ok(c) => c,
        Err(err) => {
            log_failure("http.serve_failed", &err);
            return ExitCode::from(2);
        }
    };
    if let Err(err) = cfg.validate() {
        log_failure("http.serve_failed", &err);
        return ExitCode::from(2);
    }
    if let Err(msg) = bootstrap::validate_no_listener_env() {
        log_failure("http.serve_failed", &msg);
        return ExitCode::from(2);
    }
    let mut runtime = match bootstrap::build_state(&cfg, &logger).await {
        Ok(r) => r,
        Err((code, msg)) => {
            log_failure("http.serve_failed", &msg);
            return code;
        }
    };
    let state = runtime.state.clone();

    #[cfg(feature = "test-fixtures")]
    if let Err(err) = memory_mcp::http::test_bootstrap::apply_test_bootstrap(&state).await {
        log_failure("http.serve_failed", &err);
        return ExitCode::from(2);
    }

    #[cfg(feature = "test-fixtures")]
    if let Err(err) = memory_mcp::http::test_bootstrap::apply_test_seed_reserved(&state).await {
        log_failure("http.serve_failed", &err);
        return ExitCode::from(2);
    }

    #[cfg(all(feature = "test-fixtures", feature = "control-plane"))]
    if let Err(err) = memory_mcp::http::test_bootstrap::apply_test_seed_session(&state).await {
        log_failure("http.serve_failed", &err);
        return ExitCode::from(2);
    }

    signal_watcher::spawn(state.shutdown.clone(), state.admission.clone());

    // The backfill job walks tenants, so a deployment with no embedding
    // policy has nothing for it to do. It is not registered at all in that
    // case rather than registered-and-gated: a job that cannot act is a line in
    // the job list an operator has to reason about, and a lexical-only
    // deployment should not have one.
    let backfill_policy = runtime.deployment_policy.clone();

    let scheduler_hooks = match memory_mcp::bootstrap::provisioning_scheduler_hooks(
        runtime.tenant_migrations.clone(),
        runtime.fault_injector.clone(),
    )
    .map(|hooks| {
        let task_options =
            memory_mcp::http::runtime::storage::RuntimeOptions::from_http_config(&cfg)
                .with_cache_limits(runtime.deployment_policy.cache_limits)
                .with_fault_injector(runtime.fault_injector.clone());
        // The app-session pass walks the durable session table, which only
        // exists under `mcp-apps` (`runtime/storage.rs` wires the durable
        // `AppSessionStore` behind the same feature). Registering the job
        // without the store would have it sweep a table nothing writes, so the
        // two are gated by one feature.
        #[cfg(feature = "mcp-apps")]
        let hooks =
            hooks.with_additional_job(memory_mcp::http::app_sessions::scheduler::scheduler_job());
        let hooks = hooks
            // The task job carries the deployment policy, because a `reembed`
            // row can only force-enable a provider if the provider is
            // reachable from here. `None` for a lexical-only deployment, whose
            // reembed rows then fail loudly rather than running degraded.
            .with_additional_job(
                memory_mcp::http::tasks::scheduler::scheduler_job_with_policy(
                    task_options.clone(),
                    Some(backfill_policy.clone()),
                ),
            )
            .with_additional_job(memory_mcp::http::tasks::scheduler::retention_scheduler_job(
                task_options,
            ))
            .with_additional_job(memory_mcp::http::subscriptions::scheduler::scheduler_job())
            .with_additional_job(memory_mcp::http::registry::plan::scheduler_job())
            .with_additional_job(
                memory_mcp::http::runtime::pool::Pool::eviction_scheduler_job(state.pool.clone()),
            )
            .with_additional_job(
                memory_mcp::http::registry::provisioning::reconciliation_scheduler_job(),
            );
        // The throttle table only exists under `control-plane`; the
        // maintenance pass is registered with the same feature so a
        // data-plane-only HTTP build does not carry it.
        #[cfg(feature = "control-plane")]
        let hooks = hooks.with_additional_job(
            memory_mcp::http::registry::surreal_store::rate_bucket_cleanup_scheduler_job(),
        );
        let hooks = match backfill_policy.embedding.is_some() {
            true => hooks.with_additional_job(
                memory_mcp::http::embedding::backfill_scheduler::backfill_scheduler_job(
                    backfill_policy.clone(),
                ),
            ),
            false => hooks,
        };
        // `LIFECYCLE_ENABLED` gets the same treatment as the embedding gate:
        // not registered at all when off, rather than registered-and-gated, so
        // a deployment that opted out carries no lifecycle job to reason about.
        if backfill_policy.lifecycle.enabled {
            memory_mcp::http::lifecycle::lifecycle_scheduler_jobs(backfill_policy)
                .into_iter()
                .fold(hooks, |hooks, job| hooks.with_additional_job(job))
        } else {
            hooks
        }
    })
    .and_then(|hooks| hooks.with_maintenance_parallelism(cfg.maintenance_parallelism))
    {
        Ok(hooks) => hooks,
        Err(err) => {
            log_failure("http.serve_failed", &err);
            return ExitCode::from(2);
        }
    };
    let scheduler = memory_mcp::http::leases::scheduler::start(
        state.registry.clone(),
        scheduler_hooks.with_shutdown_grace(cfg.shutdown_grace),
        state.shutdown.token(),
    );

    let router = match router::build_router(state.clone(), Some(runtime.fault_injector.clone())) {
        Ok(router) => router,
        Err(err) => {
            log_failure("http.serve_failed", &err);
            return ExitCode::from(2);
        }
    };
    bootstrap::log_memory_marker(&logger, "router_built");
    bootstrap::emit_startup_log(&logger, &cfg);
    log_glibc_tunables();
    let background_cleanup_grace = cfg.shutdown_grace;
    let serve_result = match server::startup::bind_and_report(cfg.bind, std::io::stdout()).await {
        Ok(listener) => {
            server::serve(listener, router, state.shutdown.token(), cfg.shutdown_grace).await
        }
        Err(error) => Err(error),
    };
    state.admission.close();
    state.shutdown.begin();
    scheduler.join().await;
    let background_cleanup = runtime
        .join_background_tasks(tokio::time::Instant::now() + background_cleanup_grace)
        .await;

    match serve_result {
        Err(err) => {
            log_failure("http.serve_failed", &err);
            if let Err(cleanup_error) = background_cleanup {
                log_failure("http.serve_failed", &cleanup_error);
            }
            ExitCode::FAILURE
        }
        Ok(()) => match background_cleanup {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                log_failure("http.serve_failed", &err);
                ExitCode::FAILURE
            }
        },
    }
}
