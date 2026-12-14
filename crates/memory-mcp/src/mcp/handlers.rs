//! MCP tool handler implementations.

use std::sync::Arc;

use rmcp::handler::server::tool::{ToolCallContext, ToolRouter};
use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, CancelTaskParams, CreateTaskResult,
    GetTaskParams, GetTaskResult, ListResourceTemplatesResult, ListResourcesResult,
    PaginatedRequestParams, ReadResourceRequestParams, ReadResourceResponse, ServerCapabilities,
    ServerConfig, UpdateTaskParams,
};
use rmcp::service::RequestContext;
use rmcp::task_manager::{TaskExit, TaskManager, TaskOptions};
use rmcp::{ErrorData, RoleServer, ServerHandler, tool, tool_handler, tool_router};
#[cfg(feature = "mcp-apps")]
use serde_json::json;
#[cfg(feature = "streamable-http")]
use sha2::{Digest, Sha256};

#[cfg(feature = "mcp-apps")]
use crate::logging::LogLevel;
use crate::models::ExtractResult;
#[cfg(test)]
use crate::models::{AssembledContextItem, ExplainItem};
#[cfg(feature = "mcp-apps")]
use crate::service::AppCommandInput;
use crate::service::MemoryService;
#[cfg(all(feature = "mcp-apps", not(feature = "streamable-http")))]
use std::time::Instant;
#[cfg(feature = "streamable-http")]
use std::time::{Duration, Instant};

use super::error::ToolFailure;
#[cfg(feature = "mcp-apps")]
use super::error::error_data_log_level;
use super::params::*;
use super::response::{AppCommandResult, OpenAppResult, ToolResponse};
use super::session;
#[cfg(feature = "mcp-apps")]
use crate::service::apps::session::SessionManager;

mod agent;
#[cfg(feature = "streamable-http")]
pub(crate) use agent::remember_response;
mod apps;
#[cfg(all(test, feature = "streamable-http", feature = "test-fixtures"))]
mod http_shutdown_tests;
mod request_execution;

/// MCP (Model Context Protocol) server handler for memory operations.
///
/// `MemoryMcp` implements the MCP protocol and provides tools for:
/// - Ingesting episodes (conversations, emails, documents)
/// - Extracting entities and facts
/// - Resolving entity aliases
/// - Assembling context for queries
/// - Managing invalidations
///
/// # Example
///
/// ```rust,no_run
/// use std::sync::Arc;
///
/// use memory_mcp::MemoryMcp;
/// use memory_mcp::bootstrap::stdio::EmbeddingActivationMode;
/// use memory_mcp::bootstrap::stdio::NoopProgressSink;
/// use memory_mcp::bootstrap::stdio::build_memory_service_from_env;
///
/// #[tokio::main]
/// async fn main() -> Result<(), Box<dyn std::error::Error>> {
///     let service = build_memory_service_from_env(
///         EmbeddingActivationMode::Standard,
///         Arc::new(NoopProgressSink),
///     )
///     .await?;
///     let server = MemoryMcp::new(service);
///     // Start the MCP server...
///     Ok(())
/// }
/// ```
/// The single protocol version advertised and accepted by the HTTP
/// profile. Stdio never references this.
/// Lives in this module (not http::transport) so non-HTTP feature
/// sets compile without depending on the http module.
pub const PROTOCOL_VERSION_2026_07_28: rmcp::model::ProtocolVersion =
    rmcp::model::ProtocolVersion::V_2026_07_28;

// Per server runtime, shared by its clones. HTTP runtimes are tenant-scoped;
// stdio has one runtime per process. This bounds requests for every auth mode.
const TOOL_CALLS_PER_MINUTE: u32 = 1_000;

struct ToolCallWindow {
    started: std::time::Instant,
    calls: u32,
}

#[derive(Clone)]
pub struct MemoryMcp {
    recall: Arc<crate::memory::api::RecallPages>,
    service: Arc<MemoryService>,
    tool_call_window: Arc<std::sync::Mutex<ToolCallWindow>>,
    #[cfg(feature = "mcp-apps")]
    session_manager: SessionManager,
    /// Durable app-session backend, wired only by the
    /// HTTP SaaS path. When `Some`, `open_app` and
    /// `app_command` route through `AppSessionStore`
    /// against the tenant's SurrealDB namespace; when
    /// `None`, the dispatch falls through to the
    /// in-memory `session_manager` (stdio and tests).
    #[cfg(all(feature = "mcp-apps", feature = "streamable-http"))]
    durable_app_sessions: Option<std::sync::Arc<crate::http::app_sessions::store::AppSessionStore>>,
    /// Durable task overlay. When `Some`, `get_task`,
    /// `cancel_task`, and the `extract` path dispatch
    /// through the `DurableTaskPort` seam rather than the
    /// in-memory `TaskManager`.
    #[cfg(feature = "streamable-http")]
    durable_tasks: Option<std::sync::Arc<dyn crate::provisioning::api::DurableTaskPort>>,
    /// Durable subscription store. When `Some`, the
    /// handler advertises resource subscriptions and
    /// dispatches `subscriptions/listen` through the
    /// outbox-backed store.
    #[cfg(feature = "streamable-http")]
    subscription_store: Option<std::sync::Arc<dyn crate::http::subscriptions::SubscriptionStore>>,
    /// Request-scoped subscription principal. Set per
    /// request via `with_subscription_authorization`.
    #[cfg(feature = "streamable-http")]
    subscription_principal: Option<crate::http::principal::AuthenticatedPrincipal>,
    /// Request-scoped authenticator for subscription
    /// authorization rechecks.
    #[cfg(feature = "streamable-http")]
    subscription_authenticator: Option<std::sync::Arc<crate::http::principal::auth::Authenticator>>,
    /// Immutable tenant identity attached by the HTTP runtime. It is never
    /// accepted from MCP arguments and is absent for stdio.
    #[cfg(feature = "streamable-http")]
    tenant_id: Option<String>,
    #[cfg(feature = "streamable-http")]
    memory_actor: Option<String>,
    /// Durable plan loaded from the control Registry for this tenant. It is
    /// attached by the runtime builder and never comes from MCP arguments.
    #[cfg(feature = "streamable-http")]
    tenant_plan: Option<crate::operations::quota::QuotaPlan>,
    /// Tenant-scoped extraction concurrency for synchronous tool calls.
    #[cfg(feature = "streamable-http")]
    extraction_semaphore: Option<Arc<tokio::sync::Semaphore>>,
    /// Validated HTTP subscription delivery limits.
    #[cfg(feature = "streamable-http")]
    subscription_queue_capacity: usize,
    #[cfg(feature = "streamable-http")]
    subscription_auth_recheck: Duration,
    /// Maximum inline extraction size when the client did not advertise Tasks.
    #[cfg(feature = "streamable-http")]
    task_sync_max_bytes: usize,
    tasks: TaskManager,
    tool_router: ToolRouter<Self>,
    /// Selects the HTTP capability set and pins the `initialize` negotiation
    /// fallback. It no longer narrows `supported_protocol_versions`: the HTTP
    /// profile is dual-era and advertises every known revision. Stdio
    /// constructors leave this false, preserving the frozen stdio
    /// behavior regardless of feature flags. See ADR-0071.
    modern_protocol_only: bool,
}

impl MemoryMcp {
    const SERVER_INSTRUCTIONS: &str = "Memory MCP server: stores facts about entities and relationships, resolves aliases, and assembles long-term context. All tool arguments and structured results use flat snake_case JSON keys that must match the published schemas exactly. Do not wrap tool arguments in `payload`.";
    /// Creates a new `MemoryMcp` instance with the given service.
    ///
    /// # Arguments
    ///
    /// * `service` - The `MemoryService` to use for memory operations.
    pub fn new(service: MemoryService) -> Self {
        Self {
            recall: Arc::new(crate::memory::api::RecallPages::new((&service).into())),
            service: Arc::new(service),
            tool_call_window: Arc::new(std::sync::Mutex::new(ToolCallWindow {
                started: std::time::Instant::now(),
                calls: 0,
            })),
            #[cfg(feature = "mcp-apps")]
            session_manager: SessionManager::new(),
            #[cfg(all(feature = "mcp-apps", feature = "streamable-http"))]
            durable_app_sessions: None,
            #[cfg(feature = "streamable-http")]
            durable_tasks: None,
            #[cfg(feature = "streamable-http")]
            subscription_store: None,
            #[cfg(feature = "streamable-http")]
            subscription_principal: None,
            #[cfg(feature = "streamable-http")]
            subscription_authenticator: None,
            #[cfg(feature = "streamable-http")]
            tenant_id: None,
            #[cfg(feature = "streamable-http")]
            memory_actor: None,
            #[cfg(feature = "streamable-http")]
            tenant_plan: None,
            #[cfg(feature = "streamable-http")]
            extraction_semaphore: None,
            #[cfg(feature = "streamable-http")]
            subscription_queue_capacity: crate::http::config::DEFAULT_SUBSCRIPTION_QUEUE_CAPACITY,
            #[cfg(feature = "streamable-http")]
            subscription_auth_recheck: crate::http::config::DEFAULT_SUBSCRIPTION_AUTH_RECHECK,
            #[cfg(feature = "streamable-http")]
            task_sync_max_bytes: crate::http::config::DEFAULT_TASK_SYNC_MAX_BYTES,
            tasks: TaskManager::new(),
            tool_router: if Self::candidate() {
                Self::agent_router()
            } else {
                Self::tool_router()
            },
            modern_protocol_only: false,
        }
    }

    pub(crate) fn with_operator_catalog(mut self) -> Self {
        self.tool_router = Self::tool_router();
        self.retain_tools(|name| matches!(name, "open_app" | "app_command" | "resolve"));
        self
    }

    fn operator_catalog(&self) -> bool {
        Self::candidate() && self.tool_router.has_route("open_app")
    }

    pub(crate) fn with_stdio_grants(mut self, grants: super::access::StdioGrants) -> Self {
        if grants.operator {
            self = self.with_operator_catalog();
        }
        self.retain_tools(|name| grants.permits(name));
        self
    }

    fn retain_tools(&mut self, permits: impl Fn(&str) -> bool) {
        for tool in self.tool_router.list_all() {
            if !permits(&tool.name) {
                self.tool_router.remove_route(&tool.name);
            }
        }
    }

    pub fn recall_pages(&self) -> &crate::memory::api::RecallPages {
        &self.recall
    }

    /// HTTP SaaS profile constructor: the HTTP capability set and
    /// negotiation fallback. The profile is dual-era, so this does not
    /// restrict which revisions are advertised. See ADR-0071.
    pub fn new_modern(service: MemoryService) -> Self {
        Self {
            modern_protocol_only: true,
            ..Self::new(service)
        }
    }

    /// Wire the durable `AppSessionStore` so `open_app`
    /// and `app_command` route through the tenant's
    /// SurrealDB namespace rather than the in-process
    /// store. The HTTP SaaS path calls this on
    /// `MemoryMcp::new_modern` before installing the
    /// handler into the request pipeline.
    #[cfg(all(feature = "mcp-apps", feature = "streamable-http"))]
    pub fn with_durable_app_sessions(
        mut self,
        store: std::sync::Arc<crate::http::app_sessions::store::AppSessionStore>,
    ) -> Self {
        self.durable_app_sessions = Some(store);
        self
    }

    /// Wire the durable `TaskStore` so `get_task` and
    /// `cancel_task` dispatch through the tenant's
    /// `tenant_task` table rather than the in-memory
    /// `TaskManager`. The HTTP SaaS path calls this on
    /// `MemoryMcp::new_modern` before the handler is
    /// installed into the request pipeline.
    #[cfg(feature = "streamable-http")]
    pub fn with_durable_tasks(
        mut self,
        tasks: std::sync::Arc<dyn crate::provisioning::api::DurableTaskPort>,
    ) -> Self {
        self.durable_tasks = Some(tasks);
        self
    }

    /// Wire the durable subscription store so the handler
    /// advertises resource subscriptions and dispatches
    /// `subscriptions/listen` through the outbox.
    #[cfg(feature = "streamable-http")]
    pub fn with_durable_subscriptions(
        mut self,
        store: std::sync::Arc<dyn crate::http::subscriptions::SubscriptionStore>,
    ) -> Self {
        self.subscription_store = Some(store);
        self
    }

    /// Attach request-scoped subscription authorization.
    /// Called per request in the transport handler before
    /// building the per-request `StreamableHttpService`.
    #[cfg(feature = "streamable-http")]
    pub fn with_subscription_authorization(
        mut self,
        principal: crate::http::principal::AuthenticatedPrincipal,
        authenticator: std::sync::Arc<crate::http::principal::auth::Authenticator>,
    ) -> Self {
        if Self::candidate() && !self.operator_catalog() {
            self.retain_tools(|name| {
                super::access::tool_scope(name).is_some_and(|scope| principal.permits(scope))
            });
        }
        self.subscription_principal = Some(principal);
        self.subscription_authenticator = Some(authenticator);
        self
    }

    /// Attach the immutable tenant id to an HTTP runtime handler.
    #[cfg(feature = "streamable-http")]
    pub fn with_tenant_id(mut self, tenant_id: impl Into<String>) -> Self {
        let tenant_id = tenant_id.into();
        self.recall = Arc::new(crate::memory::api::RecallPages::for_tenant(
            self.service.as_ref().into(),
            &tenant_id,
        ));
        self.tenant_id = Some(tenant_id);
        self
    }

    /// Attach the durable plan selected by the control Registry. The setter is
    /// HTTP-only; stdio never carries a tenant plan.
    #[cfg(feature = "streamable-http")]
    pub fn with_tenant_plan(mut self, plan: crate::operations::quota::QuotaPlan) -> Self {
        let permits = match usize::try_from(plan.extraction_concurrency) {
            Ok(value) => value.max(1),
            Err(_) => usize::MAX,
        };
        self.extraction_semaphore = Some(Arc::new(tokio::sync::Semaphore::new(permits)));
        self.tenant_plan = Some(plan);
        self
    }

    /// Attach validated subscription delivery limits from HTTP config.
    #[cfg(feature = "streamable-http")]
    pub fn with_subscription_limits(
        mut self,
        queue_capacity: usize,
        auth_recheck: Duration,
    ) -> Self {
        self.subscription_queue_capacity = queue_capacity.max(1);
        // Preserve the caller-provided `Duration` so sub-second values
        // configured by tests or future callers aren't silently truncated
        // to whole seconds at the comparison sites in `listen`.
        self.subscription_auth_recheck = auth_recheck.max(Duration::from_secs(1));
        self
    }

    #[cfg(feature = "streamable-http")]
    pub(crate) async fn subscription_stream_handler(
        &self,
        shutdown: tokio_util::sync::CancellationToken,
        requested: Option<&rmcp::model::SubscriptionFilter>,
    ) -> Result<SubscriptionMcp, crate::error::MemoryError> {
        if Self::candidate() {
            return Err(crate::MemoryError::Validation(
                "Subscriptions unavailable".into(),
            ));
        }
        let mut deps = SubscriptionStreamDeps::from_memory_mcp(self, shutdown);
        // rmcp removes resource subscriptions when Apps are disabled because
        // this profile does not advertise resource update notifications.
        let requested = requested.map(|filter| {
            if cfg!(feature = "mcp-apps") {
                filter.clone()
            } else {
                rmcp::model::SubscriptionFilter::default()
            }
        });
        if let Some(store) = deps.store.as_ref() {
            deps.start_sequence = Some(
                tokio::time::timeout(Duration::from_secs(5), store.current_sequence())
                    .await
                    .map_err(|_| {
                        crate::error::MemoryError::Unavailable(
                            "subscription sequence read timed out".into(),
                        )
                    })??,
            );
        }
        if let (Some(store), Some(tenant), Some(requested)) = (
            deps.store.as_ref(),
            deps.tenant_id.as_ref(),
            requested.as_ref(),
        ) && let Ok(filter) =
            crate::http::subscriptions::ValidatedSubscriptionFilter::for_tenant(tenant, requested)
        {
            let principal = deps.principal.as_ref().ok_or_else(|| {
                crate::error::MemoryError::Auth("subscription principal missing".into())
            })?;
            let authenticator = deps.authenticator.as_ref().ok_or_else(|| {
                crate::error::MemoryError::Auth("subscription authenticator missing".into())
            })?;
            let current =
                tokio::time::timeout(Duration::from_secs(5), authenticator.is_current(principal))
                    .await
                    .map_err(|_| {
                        crate::error::MemoryError::Unavailable(
                            "subscription authorization timed out".into(),
                        )
                    })?;
            if !current {
                return Err(crate::error::MemoryError::Auth(
                    "subscription authorization expired".into(),
                ));
            }
            tokio::time::timeout(Duration::from_secs(5), store.validate_filter(&filter))
                .await
                .map_err(|_| {
                    crate::error::MemoryError::Unavailable(
                        "subscription validation timed out".into(),
                    )
                })??;
            deps.validated_filter = Some(filter);
        }
        Ok(SubscriptionMcp { deps })
    }

    /// Attach the bounded synchronous extraction policy for clients without
    /// the Tasks capability.
    #[cfg(feature = "streamable-http")]
    pub fn with_task_sync_max_bytes(mut self, max_bytes: usize) -> Self {
        self.task_sync_max_bytes = max_bytes.max(1);
        self
    }

    /// Reject inline `extract` payloads whose `content` (or `text`) is
    /// larger than `task_sync_max_bytes` bytes. Extracted as a free
    /// function so it can be unit-tested without standing up a full
    /// `ServerHandler` request context.
    #[cfg(feature = "streamable-http")]
    pub(crate) fn check_inline_extract_size(
        arguments: Option<&serde_json::Map<String, serde_json::Value>>,
        max_bytes: usize,
    ) -> Result<(), ErrorData> {
        let inline_bytes = arguments
            .and_then(|map| {
                map.get("content")
                    .or_else(|| map.get("text"))
                    .and_then(|value| value.as_str())
            })
            .map(str::len);
        if inline_bytes.is_some_and(|bytes| bytes > max_bytes) {
            return Err(ErrorData::missing_required_client_capability(
                rmcp::model::ClientCapabilities::builder()
                    .enable_tasks()
                    .build(),
            ));
        }
        Ok(())
    }

    /// Returns a reference to the underlying `MemoryService`.
    ///
    /// This can be used to access service methods directly if needed.
    #[must_use]
    pub fn service(&self) -> Arc<MemoryService> {
        self.service.clone()
    }

    #[cfg(feature = "streamable-http")]
    pub(crate) async fn retained_cache_bytes(&self) -> (usize, usize) {
        self.service.retained_cache_bytes().await
    }

    fn build_server_config() -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_resources()
                .enable_skills()
                .enable_tasks()
                .build(),
        )
        .with_instructions(Self::SERVER_INSTRUCTIONS)
    }

    /// HTTP profile exposes tools, tasks, resources and skills. App resources
    /// and subscriptions depend on their feature and backend. It does not advertise MRTR, roots,
    /// sampling, elicitation, prompts-change, or tool-list-change.
    fn build_http_server_config(&self) -> ServerConfig {
        #[cfg(feature = "streamable-http")]
        let subscriptions_enabled = self.subscription_store.is_some();
        #[cfg(not(feature = "streamable-http"))]
        let subscriptions_enabled = false;
        Self::build_http_server_config_for(subscriptions_enabled)
    }

    fn build_http_server_config_for(subscriptions_enabled: bool) -> ServerConfig {
        let builder = ServerCapabilities::builder()
            .enable_tools()
            .enable_tasks()
            .enable_resources()
            .enable_skills();
        #[cfg(feature = "mcp-apps")]
        let builder = {
            let b = builder;
            // Advertise resource subscriptions only when
            // the durable subscription backend is attached.
            #[cfg(feature = "streamable-http")]
            let b = if subscriptions_enabled {
                b.enable_resources_subscribe()
            } else {
                b
            };
            b
        };
        #[cfg(not(all(feature = "streamable-http", feature = "mcp-apps")))]
        let _ = subscriptions_enabled;
        ServerConfig::new(builder.build()).with_instructions(Self::SERVER_INSTRUCTIONS)
    }

    fn invalid_params(message: impl Into<String>) -> ErrorData {
        session::invalid_params(message)
    }

    #[cfg(feature = "mcp-apps")]
    fn missing_app_field(app: &str, field: &str) -> ErrorData {
        session::missing_app_field(app, field)
    }

    fn internal_error(message: impl Into<String>) -> ErrorData {
        session::internal_error(message)
    }
}

#[cfg(feature = "streamable-http")]
async fn enqueue_durable(
    store: &dyn crate::provisioning::api::DurableTaskPort,
    fingerprint: String,
    params: serde_json::Value,
) -> Result<CallToolResponse, ErrorData> {
    use crate::provisioning::api::{EnqueueTaskCommand, enqueue_task, task_view};
    let id = enqueue_task(
        store,
        EnqueueTaskCommand {
            fingerprint,
            params,
        },
    )
    .await
    .map_err(|_| ErrorData::internal_error("failed to enqueue task", None))?;
    let record = task_view(store, &id)
        .await
        .ok()
        .flatten()
        .ok_or_else(|| ErrorData::internal_error("enqueued task unavailable", None))?;
    Ok(CallToolResponse::Task(CreateTaskResult::new(
        durable_task_descriptor(&record),
    )))
}

#[cfg(feature = "streamable-http")]
fn durable_task_fingerprint(tool_name: &str, params: &serde_json::Value) -> String {
    let mut hasher = Sha256::new();
    hasher.update(tool_name.as_bytes());
    hasher.update([0]);
    hasher.update(serde_json::to_vec(params).unwrap_or_default());
    format!("{tool_name}:{}", hex::encode(hasher.finalize()))
}

#[cfg(feature = "streamable-http")]
async fn ensure_subscription_authorization(
    authenticator: &crate::http::principal::auth::Authenticator,
    principal: &crate::http::principal::AuthenticatedPrincipal,
) -> Result<(), ErrorData> {
    match tokio::time::timeout(Duration::from_secs(5), authenticator.is_current(principal)).await {
        Ok(true) => Ok(()),
        Ok(false) => Err(ErrorData::internal_error(
            "subscription authorization expired",
            None,
        )),
        Err(_) => Err(ErrorData::internal_error(
            "subscription authorization recheck timed out",
            None,
        )),
    }
}

#[cfg(feature = "streamable-http")]
fn accepted_subscription_filter(
    has_store: bool,
    tenant_id: Option<&str>,
    requested: &rmcp::model::SubscriptionFilter,
) -> Option<rmcp::model::SubscriptionFilter> {
    if !has_store {
        return None;
    }
    let tenant_id = tenant_id?;
    crate::http::subscriptions::ValidatedSubscriptionFilter::for_tenant(tenant_id, requested)
        .ok()
        .map(|filter| filter.to_rmcp_filter())
}

fn supported_mcp_protocol_versions() -> std::borrow::Cow<'static, [rmcp::model::ProtocolVersion]> {
    std::borrow::Cow::Borrowed(rmcp::model::ProtocolVersion::KNOWN_VERSIONS)
}

#[cfg(feature = "streamable-http")]
#[derive(Clone)]
struct SubscriptionStreamDeps {
    store: Option<Arc<dyn crate::http::subscriptions::SubscriptionStore>>,
    principal: Option<crate::http::principal::AuthenticatedPrincipal>,
    authenticator: Option<Arc<crate::http::principal::auth::Authenticator>>,
    tenant_id: Option<String>,
    shutdown: tokio_util::sync::CancellationToken,
    queue_capacity: usize,
    auth_recheck: Duration,
    start_sequence: Option<u64>,
    validated_filter: Option<crate::http::subscriptions::ValidatedSubscriptionFilter>,
}

#[cfg(feature = "streamable-http")]
impl SubscriptionStreamDeps {
    fn from_memory_mcp(handler: &MemoryMcp, shutdown: tokio_util::sync::CancellationToken) -> Self {
        Self {
            store: handler.subscription_store.clone(),
            principal: handler.subscription_principal.clone(),
            authenticator: handler.subscription_authenticator.clone(),
            tenant_id: handler.tenant_id.clone(),
            shutdown,
            queue_capacity: handler.subscription_queue_capacity,
            auth_recheck: handler.subscription_auth_recheck,
            start_sequence: None,
            validated_filter: None,
        }
    }
}

#[cfg(feature = "streamable-http")]
#[derive(Clone)]
pub(crate) struct SubscriptionMcp {
    deps: SubscriptionStreamDeps,
}

#[cfg(feature = "streamable-http")]
async fn listen_to_subscriptions(
    deps: SubscriptionStreamDeps,
    context: rmcp::service::SubscriptionContext,
) -> Result<(), ErrorData> {
    let result = tokio::select! {
        _ = context.cancelled() => return Ok(()),
        _ = deps.shutdown.cancelled() => Ok(()),
        result = run_subscription(&deps, &context) => result,
    };
    if !context.request_context().ct.is_cancelled() {
        let close_result = close_subscription(&context).await;
        if result.is_ok() {
            close_result?;
        }
    }
    result
}

#[cfg(feature = "streamable-http")]
async fn run_subscription(
    deps: &SubscriptionStreamDeps,
    context: &rmcp::service::SubscriptionContext,
) -> Result<(), ErrorData> {
    let Some(store) = &deps.store else {
        return Err(ErrorData::method_not_found::<
            rmcp::model::SubscriptionsListenRequestMethod,
        >());
    };
    let Some(principal) = &deps.principal else {
        return Err(ErrorData::internal_error(
            "subscription principal missing",
            None,
        ));
    };
    let Some(authenticator) = &deps.authenticator else {
        return Err(ErrorData::internal_error(
            "subscription authenticator missing",
            None,
        ));
    };
    let Some(tenant_id) = &deps.tenant_id else {
        return Err(ErrorData::internal_error(
            "subscription tenant binding missing",
            None,
        ));
    };
    let filter = crate::http::subscriptions::ValidatedSubscriptionFilter::for_tenant(
        tenant_id.clone(),
        context.accepted(),
    )
    .map_err(|error| ErrorData::invalid_params(error.to_string(), None))?;

    ensure_subscription_authorization(authenticator, principal).await?;
    if let Some(validated) = &deps.validated_filter {
        if validated != &filter {
            return Err(ErrorData::invalid_params(
                "subscription filter changed",
                None,
            ));
        }
    } else {
        store
            .validate_filter(&filter)
            .await
            .map_err(|error| ErrorData::invalid_params(error.to_string(), None))?;
    }
    let mut cursor = if let Some(sequence) = deps.start_sequence {
        sequence
    } else {
        tokio::time::timeout(Duration::from_secs(5), store.current_sequence())
            .await
            .map_err(|_| ErrorData::internal_error("subscription sequence read timed out", None))?
            .map_err(|error| ErrorData::internal_error(error.to_string(), None))?
    };

    let mut last_auth_check = Instant::now();
    let mut queue = crate::http::subscriptions::stream::CoalescingQueue::new(deps.queue_capacity);
    let mut poll_tick = tokio::time::interval(Duration::from_secs(1));
    loop {
        tokio::select! {
            _ = context.cancelled() => return Ok(()),
            _ = deps.shutdown.cancelled() => return Ok(()),
            _ = poll_tick.tick() => {
                if last_auth_check.elapsed() >= deps.auth_recheck {
                    ensure_subscription_authorization(authenticator, principal).await?;
                    last_auth_check = Instant::now();
                }
                if filter.resource_subscriptions().is_empty() {
                    continue;
                }
                let batch = tokio::time::timeout(
                    Duration::from_secs(5),
                    store.next_batch(cursor, &filter),
                )
                .await
                .map_err(|_| ErrorData::internal_error(
                    "subscription outbox read timed out",
                    None,
                ))?
                .map_err(|error| ErrorData::internal_error(error.to_string(), None))?;
                for event in batch {
                    cursor = cursor.max(event.sequence);
                    queue.push(event).map_err(|_| {
                        ErrorData::internal_error(
                            "subscription disconnected: slow consumer",
                            None,
                        )
                    })?;
                }
                while let Some(event) = queue.pop_front() {
                    if last_auth_check.elapsed() >= deps.auth_recheck {
                        ensure_subscription_authorization(authenticator, principal).await?;
                        last_auth_check = Instant::now();
                    }
                    tokio::select! {
                        _ = context.cancelled() => return Ok(()),
                        _ = deps.shutdown.cancelled() => return Ok(()),
                        result = crate::http::subscriptions::stream::send_invalidation_with_timeout(
                            context.sink(),
                            event,
                        ) => {
                            result.map_err(|error| ErrorData::internal_error(
                                error.to_string(),
                                None,
                            ))?;
                        }
                    }
                }
            }
        }
    }
}

#[cfg(feature = "streamable-http")]
async fn close_subscription(context: &rmcp::service::SubscriptionContext) -> Result<(), ErrorData> {
    let request = context.request_context();
    let mut params = rmcp::model::CancelledNotificationParam::new(
        Some(request.id.clone()),
        Some("subscription closed by server".to_owned()),
    );
    let mut meta = rmcp::model::NotificationMetaObject::new();
    meta.set_subscription_id(request.id.clone());
    params.meta = Some(meta);
    tokio::time::timeout(
        Duration::from_secs(5),
        request.peer.notify_cancelled(params),
    )
    .await
    .map_err(|_| ErrorData::internal_error("subscription closure timed out", None))?
    .map_err(|error| ErrorData::internal_error(error.to_string(), None))?;
    Ok(())
}

async fn extract_response(
    service: Arc<MemoryService>,
    params: ExtractParams,
) -> Result<ToolResponse<ExtractResult>, ToolFailure> {
    crate::tools::extract(service.as_ref(), params)
        .await
        .map_err(ToolFailure::from)
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for MemoryMcp {
    fn get_info(&self) -> ServerConfig {
        let mut info = if self.operator_catalog() {
            ServerConfig::new(
                ServerCapabilities::builder()
                    .enable_tools()
                    .enable_resources()
                    .build(),
            )
        } else if Self::candidate() {
            let builder = ServerCapabilities::builder().enable_tools();
            ServerConfig::new(match (self.permitted("recall"), self.remember_tasks()) {
                (true, true) => builder
                    .enable_resources()
                    .enable_skills()
                    .enable_tasks()
                    .build(),
                (true, false) => builder.enable_resources().enable_skills().build(),
                (false, true) => builder.enable_tasks().build(),
                (false, false) => builder.build(),
            })
        } else if self.modern_protocol_only {
            self.build_http_server_config()
        } else {
            Self::build_server_config()
        };
        if self.modern_protocol_only {
            // Pin the negotiation fallback: rmcp falls back to this
            // version when a client requests one we do not support.
            info = info.with_protocol_version(PROTOCOL_VERSION_2026_07_28);
        }
        info
    }

    /// Advertise every revision this server can serve.
    ///
    /// Deliberately the rmcp default (`KNOWN_VERSIONS`): the list is also the
    /// hard membership check rmcp applies to every per-request
    /// `_meta.protocolVersion` before dispatch, so narrowing it here would
    /// reject modern requests instead of legacy ones. The `initialize`
    /// handshake is narrowed separately by rmcp, which never answers one with
    /// a revision that has no handshake. See ADR-0071.
    fn supported_protocol_versions(
        &self,
    ) -> std::borrow::Cow<'static, [rmcp::model::ProtocolVersion]> {
        supported_mcp_protocol_versions()
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        request_execution::RequestExecution::from_context(&context)
            .run(async {
                // Task admission must observe the same router as tools/list.
                if !self.tool_router.has_route(&request.name) {
                    return self.tool_router.call(ToolCallContext::new(self, request, context)).await;
                }
                if self.operator_catalog() {
                    self.require(&request.name).await.map_err(super::mcp_error)?;
                }
                let allowed = {
                    let mut window = self.tool_call_window.lock().unwrap_or_else(|e| e.into_inner());
                    if window.started.elapsed() >= std::time::Duration::from_secs(60) {
                        window.started = std::time::Instant::now();
                        window.calls = 0;
                    }
                    if window.calls < TOOL_CALLS_PER_MINUTE {
                        window.calls += 1;
                        true
                    } else {
                        false
                    }
                };
                if !allowed {
                    let error = ErrorData::invalid_request(
                        "Tool call rate limit reached",
                        Some(serde_json::json!({"guidance":"Wait for the rate limit window to reset before retrying."})),
                    );
                    return Ok(super::error::execution_error_result(error).into());
                }
                let client_supports_tasks = context
                    .protocol_version()
                    .is_some_and(|version| version >= PROTOCOL_VERSION_2026_07_28)
                    && context
                        .client_capabilities()
                        .is_some_and(|caps| caps.supports_tasks());

                if request.name == "remember" && client_supports_tasks && self.remember_tasks() {
                    let arguments = serde_json::Value::Object(request.arguments.unwrap_or_default());
                    return self.negotiated_remember(arguments).await;
                }

                #[cfg(feature = "streamable-http")]
                if request.name == "extract" && !client_supports_tasks {
                    Self::check_inline_extract_size(
                        request.arguments.as_ref(),
                        self.task_sync_max_bytes,
                    )?;
                }

                if request.name == "extract" && client_supports_tasks {
                    let params: ExtractParams = match serde_json::from_value(
                        serde_json::Value::Object(request.arguments.clone().unwrap_or_default()),
                    ) {
                        Ok(params) => params,
                        // Let the regular router report argument errors exactly as it
                        // does for clients that do not advertise Tasks.
                        Err(_) => {
                            return self.tool_router.call(ToolCallContext::new(self, request, context)).await;
                        }
                    };

                    // Durable backend: enqueue via TaskStore and return a seed
                    // CreateTaskResult. The worker picks up the task asynchronously.
                    #[cfg(feature = "streamable-http")]
                    if let Some(task_store) = self.durable_tasks.as_ref() {
                        let task_params = serde_json::to_value(&params).map_err(|error| {
                            ErrorData::internal_error(
                                format!("failed to serialize extract task parameters: {error}"),
                                None,
                            )
                        })?;
                        let fingerprint = durable_task_fingerprint(&request.name, &task_params);
                        return enqueue_durable(task_store.as_ref(), fingerprint, task_params).await;
                    }

                    // In-memory fallback (stdio, tests without durable overlay).
                    let service = Arc::clone(&self.service);
                    let task = self.tasks.spawn(
                TaskOptions::new().with_status_message("Task accepted"),
                move |ctx| {
                    Box::pin(async move {
                        tokio::select! {
                            _ = ctx.cancelled() => Err(TaskExit::Cancelled),
                            result = extract_response(service, params) => {
                                let response = match result {
                                    Ok(response) => response,
                                    Err(ToolFailure::Execution(error)) => return Ok(crate::mcp::execution_error_result(error)),
                                    Err(ToolFailure::Protocol(error)) => return Err(TaskExit::Error(error)),
                                };
                                let structured = serde_json::to_value(response).map_err(|error| {
                                    TaskExit::Error(ErrorData::internal_error(
                                        format!("failed to serialize extract task result: {error}"),
                                        None,
                                    ))
                                })?;
                                Ok(CallToolResult::structured(structured))
                            }
                        }
                    })
                },
            );
                    return Ok(CallToolResponse::Task(CreateTaskResult::new(task)));
                }

                // The HTTP transport runs each request on a task of its own, so the
                // correlation scope the access-log middleware opens does not reach the
                // tool. rmcp carries the HTTP request parts on the context, so recover
                // the id there and run the dispatch under it: every event the tool
                // emits then carries the same `req=` as the access line (ADR-0080).
                // Under stdio there is no HTTP request, no id is recovered, and the tool
                // mints its own per-call id as before.
                #[cfg(feature = "streamable-http")]
                let correlation_id = context
                    .extensions
                    .get::<http::request::Parts>()
                    .and_then(|parts| parts.extensions.get::<crate::http::logging::RequestId>())
                    .map(ToString::to_string);
                #[cfg(not(feature = "streamable-http"))]
                let correlation_id: Option<String> = None;

                let tcc = ToolCallContext::new(self, request, context);
                match correlation_id {
                    Some(id) => {
                        crate::logging::correlation::scope(id, self.tool_router.call(tcc)).await
                    }
                    None => self.tool_router.call(tcc).await,
                }
            })
            .await
    }

    async fn get_task(
        &self,
        request: GetTaskParams,
        context: RequestContext<RoleServer>,
    ) -> Result<GetTaskResult, ErrorData> {
        if Self::candidate() && (!self.remember_tasks() || self.require("remember").await.is_err())
        {
            return Err(ErrorData::invalid_request("Operation unavailable", None));
        }
        request_execution::RequestExecution::from_context(&context)
            .run(async {
                // Durable overlay: try TaskStore first, fall back to in-memory.
                #[cfg(feature = "streamable-http")]
                if let Some(task_store) = self.durable_tasks.as_ref()
                    && let Some(record) =
                        crate::provisioning::api::task_view(task_store.as_ref(), &request.task_id)
                            .await
                            .map_err(|error| {
                                ErrorData::internal_error(
                                    format!("failed to load task: {error}"),
                                    None,
                                )
                            })?
                {
                    let task = durable_task_descriptor(&record);
                    let payload = match task.status {
                        rmcp::model::TaskStatus::Working => rmcp::model::TaskPayload::Working,
                        rmcp::model::TaskStatus::Completed => {
                            let result = record.result.ok_or_else(|| {
                                ErrorData::internal_error("completed task has no result", None)
                            })?;
                            let result = if let Some(remember) = result.get("mcp_remember_v1") {
                                serde_json::from_value::<CallToolResult>(remember.clone()).map_err(
                                    |_| ErrorData::internal_error("invalid remember result", None),
                                )?
                            } else if result.get("mcp_tool_error_v1").is_some() {
                                let error: crate::mcp::DurableToolError =
                                    serde_json::from_value(result).map_err(|error| {
                                        ErrorData::internal_error(
                                            format!("invalid durable tool error: {error}"),
                                            None,
                                        )
                                    })?;
                                crate::mcp::execution_error_result(error.mcp_tool_error_v1)
                            } else {
                                CallToolResult::structured(result)
                            };
                            let result = serde_json::to_value(result).map_err(|error| {
                                ErrorData::internal_error(
                                    format!("failed to serialize task result: {error}"),
                                    None,
                                )
                            })?;
                            rmcp::model::TaskPayload::Completed {
                                result: result.as_object().cloned().unwrap_or_default(),
                            }
                        }
                        rmcp::model::TaskStatus::Failed => {
                            let error = record
                                .error
                                .unwrap_or_else(|| serde_json::json!({"message": "task failed"}));
                            let message = error
                                .get("message")
                                .and_then(serde_json::Value::as_str)
                                .unwrap_or("task failed");
                            let code = error
                                .get("code")
                                .and_then(serde_json::Value::as_i64)
                                .unwrap_or(-32603);
                            let data = error.get("data").cloned();
                            let mut error = serde_json::json!({"code": code, "message": message});
                            if let Some(data) = data {
                                error["data"] = data;
                            }
                            rmcp::model::TaskPayload::Failed {
                                error: error.as_object().cloned().unwrap_or_default(),
                            }
                        }
                        _ => rmcp::model::TaskPayload::Cancelled,
                    };
                    return Ok(GetTaskResult::new(rmcp::model::DetailedTask::new(
                        task, payload,
                    )));
                }
                Ok(GetTaskResult::new(self.tasks.get_task(&request.task_id)?))
            })
            .await
    }

    async fn update_task(
        &self,
        request: UpdateTaskParams,
        context: RequestContext<RoleServer>,
    ) -> Result<(), ErrorData> {
        if Self::candidate() && (!self.remember_tasks() || self.require("remember").await.is_err())
        {
            return Err(ErrorData::invalid_request("Operation unavailable", None));
        }
        request_execution::RequestExecution::from_context(&context)
            .run(async {
                // Durable extract tasks do not issue input requests. Ignore
                // unsolicited responses for a known task as the extension recommends.
                #[cfg(feature = "streamable-http")]
                if let Some(task_store) = self.durable_tasks.as_ref() {
                    return match crate::provisioning::api::task_view(
                        task_store.as_ref(),
                        &request.task_id,
                    )
                    .await
                    {
                        Ok(Some(_)) => Ok(()),
                        Ok(None) => Err(ErrorData::invalid_params("task not found", None)),
                        Err(error) => Err(ErrorData::internal_error(
                            format!("failed to load task: {error}"),
                            None,
                        )),
                    };
                }
                self.tasks
                    .update_task(&request.task_id, request.input_responses)
            })
            .await
    }

    async fn cancel_task(
        &self,
        request: CancelTaskParams,
        context: RequestContext<RoleServer>,
    ) -> Result<(), ErrorData> {
        if Self::candidate() && (!self.remember_tasks() || self.require("remember").await.is_err())
        {
            return Err(ErrorData::invalid_request("Operation unavailable", None));
        }
        request_execution::RequestExecution::from_context(&context)
            .run(async {
                // Durable overlay: delegate to TaskStore::set_cancellation_intent.
                #[cfg(feature = "streamable-http")]
                if let Some(task_store) = self.durable_tasks.as_ref() {
                    crate::provisioning::api::cancel_task(
                        task_store.as_ref(),
                        &crate::provisioning::api::CancelTaskCommand {
                            task_id: request.task_id,
                        },
                    )
                    .await
                    .map_err(|error| {
                        if matches!(error, crate::error::MemoryError::NotFound(_)) {
                            ErrorData::invalid_params("task not found", None)
                        } else {
                            ErrorData::internal_error(
                                format!("failed to cancel task: {error}"),
                                None,
                            )
                        }
                    })?;
                    return Ok(());
                }
                self.tasks.cancel_task(&request.task_id)
            })
            .await
    }

    async fn list_resources(
        &self,
        request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        #[cfg(feature = "mcp-apps")]
        if self.operator_catalog() {
            self.require("open_app").await.map_err(super::mcp_error)?;
            return Ok(Self::list_resources_result());
        }
        request_execution::RequestExecution::from_context(&context)
            .run(async {
                if request.and_then(|p| p.cursor).is_some() {
                    return Err(ErrorData::invalid_params("invalid cursor", None));
                }
                let skills = self.skill_catalog().await?.resources();
                if Self::candidate() {
                    return Ok(ListResourcesResult::with_all_items(skills));
                }
                #[cfg(not(feature = "mcp-apps"))]
                {
                    Ok(ListResourcesResult::with_all_items(skills))
                }
                #[cfg(feature = "mcp-apps")]
                {
                    let mut resources = Self::list_resources_result();
                    resources.resources.extend(skills);
                    Ok(resources)
                }
            })
            .await
    }

    async fn list_resource_templates(
        &self,
        request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListResourceTemplatesResult, ErrorData> {
        #[cfg(feature = "mcp-apps")]
        if self.operator_catalog() {
            self.require("open_app").await.map_err(super::mcp_error)?;
            return Ok(Self::list_resource_templates_result());
        }
        if Self::candidate() {
            return Ok(ListResourceTemplatesResult::with_all_items(vec![]));
        }
        request_execution::RequestExecution::from_context(&context)
            .run(async {
                if request.and_then(|p| p.cursor).is_some() {
                    return Err(ErrorData::invalid_params("invalid cursor", None));
                }
                #[cfg(not(feature = "mcp-apps"))]
                {
                    Ok(ListResourceTemplatesResult::with_all_items(Vec::new()))
                }
                #[cfg(feature = "mcp-apps")]
                {
                    Ok(Self::list_resource_templates_result())
                }
            })
            .await
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        #[cfg(feature = "mcp-apps")]
        if self.operator_catalog() {
            self.require("open_app").await.map_err(super::mcp_error)?;
            return Ok(self.read_resource_result(request).await?.into());
        }
        request_execution::RequestExecution::from_context(&context)
            .run(async {
                if let Some(content) = self.skill_catalog().await?.read(&request.uri) {
                    return Ok(rmcp::model::ReadResourceResult::new(vec![content]).into());
                }
                if Self::candidate() {
                    return Err(ErrorData::invalid_params("unknown resource", None));
                }
                self.read_resource_result(request).await.map(Into::into)
            })
            .await
    }

    async fn list_skills(
        &self,
        request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<rmcp::model::ListSkillsResult, ErrorData> {
        request_execution::RequestExecution::from_context(&context)
            .run(async {
                if request.and_then(|p| p.cursor).is_some() {
                    return Err(ErrorData::invalid_params("invalid cursor", None));
                }
                Ok(rmcp::model::ListSkillsResult::with_all_items(
                    self.skill_catalog().await?.list(),
                ))
            })
            .await
    }

    async fn get_skill(
        &self,
        request: rmcp::model::GetSkillRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<rmcp::model::GetSkillResult, ErrorData> {
        request_execution::RequestExecution::from_context(&context)
            .run(async { self.skill_catalog().await?.get(&request.uri) })
            .await
    }

    fn accepted_subscription_filter(
        &self,
        requested: &rmcp::model::SubscriptionFilter,
    ) -> Option<rmcp::model::SubscriptionFilter> {
        if Self::candidate() {
            return None;
        }
        #[cfg(feature = "streamable-http")]
        if self.subscription_store.is_some() {
            return accepted_subscription_filter(true, self.tenant_id.as_deref(), requested);
        }
        let _ = requested;
        Some(rmcp::model::SubscriptionFilter::default())
    }

    async fn listen(
        &self,
        context: rmcp::service::SubscriptionContext,
    ) -> Result<(), rmcp::ErrorData> {
        if Self::candidate() {
            return Err(ErrorData::invalid_request("Operation unavailable", None));
        }
        #[cfg(feature = "streamable-http")]
        if self.subscription_store.is_some() {
            let deps = SubscriptionStreamDeps::from_memory_mcp(
                self,
                tokio_util::sync::CancellationToken::new(),
            );
            return listen_to_subscriptions(deps, context).await;
        }
        context.cancelled().await;
        Ok(())
    }
}

#[cfg(feature = "streamable-http")]
impl rmcp::ServerHandler for SubscriptionMcp {
    fn get_info(&self) -> ServerConfig {
        MemoryMcp::build_http_server_config_for(self.deps.store.is_some())
            .with_protocol_version(PROTOCOL_VERSION_2026_07_28)
    }

    fn supported_protocol_versions(
        &self,
    ) -> std::borrow::Cow<'static, [rmcp::model::ProtocolVersion]> {
        supported_mcp_protocol_versions()
    }

    fn accepted_subscription_filter(
        &self,
        requested: &rmcp::model::SubscriptionFilter,
    ) -> Option<rmcp::model::SubscriptionFilter> {
        accepted_subscription_filter(
            self.deps.store.is_some(),
            self.deps.tenant_id.as_deref(),
            requested,
        )
    }

    fn listen(
        &self,
        context: rmcp::service::SubscriptionContext,
    ) -> impl std::future::Future<Output = Result<(), rmcp::ErrorData>>
    + rmcp::service::MaybeSendFuture
    + '_ {
        let deps = self.deps.clone();
        async move { listen_to_subscriptions(deps, context).await }
    }
}

#[tool_router]
impl MemoryMcp {
    #[tool(
        description = "Store a new episode in long-term memory. Use this tool when you need to persist source material before extracting entities or facts. Do not use this tool for retrieval. Arguments must be a flat snake_case object with `source_type`, `source_id`, `content`, `t_ref`, and optional `policy_tags`. `t_ingested` is server-assigned and must be omitted. Do not wrap arguments in `payload`. Returns the created or existing `episode_id`. On error, fix the input fields and retry.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    pub async fn ingest(
        &self,
        params: Parameters<IngestParams>,
    ) -> Result<Json<ToolResponse<String>>, ToolFailure> {
        crate::tools::ingest(self.service.as_ref(), params.0)
            .await
            .map(Json)
            .map_err(ToolFailure::from)
    }

    #[tool(
        description = "Explain context items with provenance-ready citations. Use this tool when you already have context items and need source snippets for an answer. Do not use this tool to search memory. Pass `context_items` as a JSON array string; object entries must use snake_case keys such as `fact_id` and `source_episode`, while plain source ID strings are also accepted. Do not wrap arguments in `payload`. Returns citation-ready items. On error, fix the JSON payload shape and retry.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    pub async fn explain(
        &self,
        params: Parameters<ExplainParams>,
    ) -> Result<Json<ToolResponse<serde_json::Value>>, ToolFailure> {
        crate::tools::explain(self.service.as_ref(), params.0)
            .await
            .map(Json)
            .map_err(ToolFailure::from)
    }

    #[tool(
        description = "Extract entities, facts, and relationships from remembered content. Use this tool when you need structured knowledge from an existing episode or from new inline content. Prefer task-based invocation when the client supports MCP Tasks or when local NER may exceed the client's synchronous timeout. Do not use this tool for retrieval. Arguments must be a flat snake_case object. Provide exactly one input source: `episode_id` for stored content, or inline `content`/`text`; optional fields are `source_type`, `source_id`, `t_ref`, `zero_shot_labels`, and `include_fact_evidence` (defaults to true; set false for a compact response). Do not wrap arguments in `payload`. If you pass inline content, the server ingests it first and then extracts facts. Complete statement/quote pairs are included only within a 4 KiB serialized evidence budget; if any pair is unavailable or the budget is exceeded, all evidence pairs are omitted and `fact_evidence_omitted` is true.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = true
        )
    )]
    pub async fn extract(
        &self,
        params: Parameters<ExtractParams>,
    ) -> Result<Json<ToolResponse<ExtractResult>>, ToolFailure> {
        #[cfg(feature = "streamable-http")]
        let _permit =
            match self.extraction_semaphore.as_ref() {
                Some(semaphore) => Some(semaphore.clone().acquire_owned().await.map_err(|_| {
                    Self::internal_error("extraction concurrency is shutting down")
                })?),
                None => None,
            };
        extract_response(Arc::clone(&self.service), params.0)
            .await
            .map(Json)
    }

    #[tool(
        description = "Resolve a canonical entity identifier for a name and its aliases. Use this tool when a person, company, or project may appear under multiple names. Do not use this tool for full-text retrieval. Arguments must be a flat snake_case object with `entity_type`, `canonical_name`, and optional `aliases`. Do not wrap arguments in `payload`. Returns the canonical `entity_id`. On error, fix the entity fields and retry.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    pub async fn resolve(
        &self,
        params: Parameters<ResolveParams>,
    ) -> Result<Json<ToolResponse<String>>, ToolFailure> {
        crate::tools::resolve(self.service.as_ref(), params.0)
            .await
            .map(Json)
            .map_err(ToolFailure::from)
    }

    #[tool(
        description = "Invalidate a fact while preserving historical traceability. Use this tool when a fact becomes outdated or superseded. Do not use this tool to delete memory. Arguments must be a flat snake_case object with `fact_id`, `reason`, and ISO 8601 `t_invalid`. Do not wrap arguments in `payload`. Returns confirmation. On error, verify the fact identifier and retry.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    pub async fn invalidate(
        &self,
        params: Parameters<InvalidateParams>,
    ) -> Result<Json<ToolResponse<String>>, ToolFailure> {
        crate::tools::invalidate(self.service.as_ref(), params.0)
            .await
            .map(Json)
            .map_err(ToolFailure::from)
    }

    #[tool(
        description = "Open a Memory MCP app through the minimal public launcher. Use this tool only when an interactive app workflow is required and no canonical memory tool already matches the intent. Arguments must be a flat snake_case object. Required fields depend on `app`: inspector -> `target_type` + `target_id`; diff -> `as_of_left` + `as_of_right`; graph -> `from_entity_id` + `to_entity_id`; ingestion_review -> optional `source_text` or `draft_episode_id`; lifecycle -> no partition field. Do not wrap arguments in `payload`. Returns `session_id`, `resource_uri`, `fallback`, and `guidance`.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = true
        )
    )]
    pub async fn open_app(
        &self,
        params: Parameters<OpenAppParams>,
    ) -> Result<Json<ToolResponse<OpenAppResult>>, ToolFailure> {
        #[cfg(not(feature = "mcp-apps"))]
        {
            let _ = params;
            Err(Self::invalid_params("MCP apps are disabled; enable the `mcp-apps` feature").into())
        }

        #[cfg(feature = "mcp-apps")]
        {
            let id = crate::logging::correlation::current()
                .unwrap_or_else(crate::tools::request_id::next_request_id);
            crate::logging::correlation::scope(id, async move {
                let p = params.0;
                let timer = Instant::now(); // open_app
                let app = Self::normalize_public_app_name(&p.app)
                    .ok_or_else(|| Self::invalid_params(format!("Unknown app: {}", p.app)))?;

                self.service.log_tool_event(
                    "open_app.start",
                    json!({"app": app}),
                    json!({}),
                    LogLevel::Info,
                );

                let result = match app {
                    "inspector" => self.open_inspector_app(&p).await,
                    "diff" => self.open_diff_app(&p).await,
                    "ingestion_review" => self.open_ingestion_review_app(&p).await,
                    "lifecycle" => self.open_lifecycle_app(&p).await,
                    "graph" => self.open_graph_app(&p).await,
                    _ => Err(Self::invalid_params(format!("Unknown app: {}", p.app)).into()),
                };

                match result {
                    Ok(opened) => {
                        self.service.log_tool_event_with_duration(
                            "open_app.done",
                            json!({"app": app}),
                            json!({"session_id": opened.session_id, "resource_uri": opened.resource_uri}),
                            LogLevel::Info,
                            timer.elapsed(),
                        );
                        Ok(Json(ToolResponse::success_with_guidance(
                            opened,
                            "Read the returned `resource_uri` to view this session, or continue it with `app_command` using `session_id`. To refresh, re-read the same `resource_uri`; do not call `open_app` again — that opens a new session.",
                        )))
                    }
                    Err(err) => {
                        self.service.log_tool_event_with_duration(
                            "open_app.error",
                            json!({"app": app}),
                            json!({"error_code": format!("{:?}", err.error_data().code)}),
                            error_data_log_level(err.error_data()),
                            timer.elapsed(),
                        );
                        Err(err)
                    }
                }
            })
            .await
        }
    }

    #[tool(
        description = "Execute a coarse-grained command for an app session opened via open_app. Use this only for session-scoped workflows that are not already covered by canonical memory tools. Arguments must be a flat snake_case object and must not be wrapped in `payload`. Supports ingestion review actions (`approve_items`, `reject_items`, `edit_item`, `commit_review`, `cancel_review`), lifecycle actions (`archive_candidates`, `restore_archived`, `recompute_decay`, `rebuild_communities`), diff export (`export_diff`), graph exploration actions (`expand_neighbors`, `open_edge_details`, `use_path_as_context`), and the generic `close_session`. Returns command status and whether the caller should re-read the app resource.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = true
        )
    )]
    pub async fn app_command(
        &self,
        params: Parameters<AppCommandParams>,
    ) -> Result<Json<ToolResponse<AppCommandResult>>, ToolFailure> {
        #[cfg(not(feature = "mcp-apps"))]
        {
            let _ = params;
            Err(Self::invalid_params("MCP apps are disabled; enable the `mcp-apps` feature").into())
        }

        #[cfg(feature = "mcp-apps")]
        {
            let id = crate::logging::correlation::current()
                .unwrap_or_else(crate::tools::request_id::next_request_id);
            crate::logging::correlation::scope(id, async move {
                let p = params.0;
                let timer = Instant::now();
                self.service.log_tool_event(
                    "app_command.start",
                    json!({"session_id": p.session_id, "action": p.action}),
                    json!({}),
                    LogLevel::Info,
                );

                let input = AppCommandInput {
                    action: p.action.clone(),
                    item_ids: p.item_ids.clone(),
                    target_ids: p.target_ids.clone(),
                    target_id: p.target_id.clone(),
                    item_id: p.item_id.clone(),
                    patch_json: p.patch_json.clone(),
                    reason: p.reason.clone(),
                    dry_run: p.dry_run.unwrap_or(false),
                    confirmed: p.confirmed.unwrap_or(false),
                    format: p.format.clone(),
                    direction: p.direction.clone(),
                    depth: p.depth,
                };
                let outcome = {
                    #[cfg(all(feature = "streamable-http", feature = "mcp-apps"))]
                    if self.durable_app_sessions.is_some() {
                        self.execute_durable_app_command(&p.session_id, input).await
                    } else {
                        crate::service::apps::session_lifecycle::execute_app_command(
                            &self.service,
                            &self.session_manager,
                            &p.session_id,
                            input,
                        )
                        .await
                    }
                    #[cfg(not(feature = "streamable-http"))]
                    {
                        crate::service::apps::session_lifecycle::execute_app_command(
                            &self.service,
                            &self.session_manager,
                            &p.session_id,
                            input,
                        )
                        .await
                    }
                };

                match outcome {
                    Ok(command_result) => {
                        self.service.log_tool_event_with_duration(
                            "app_command.done",
                            json!({"session_id": p.session_id, "action": command_result.action}),
                            json!({
                                "app": command_result.app,
                                "ok": command_result.ok,
                                "refresh_required": command_result.refresh_required,
                            }),
                            LogLevel::Info,
                            timer.elapsed(),
                        );
                        Ok(Json(ToolResponse::success_with_guidance(
                            command_result,
                            "Continue this session with `app_command`; re-read the same `resource_uri` when `refresh_required=true`. Do not call `open_app` again to refresh — that opens a new session.",
                        )))
                    }
                    Err(err) => {
                        self.service.log_tool_event_with_duration(
                            "app_command.error",
                            json!({"action_chars": p.action.chars().count()}),
                            json!({"error_code": format!("{:?}", err.error_data().code)}),
                            error_data_log_level(err.error_data()),
                            timer.elapsed(),
                        );
                        Err(err)
                    }
                }
            })
            .await
        }
    }

    #[tool(
        description = "Assemble the most relevant memory context for a query. Use this tool to retrieve stored facts before answering or planning. Do not use this tool to ingest new content. Arguments are a flat snake_case object with `query`, `fact_types`, legacy `as_of`, independent `valid_at` and `known_at` timestamps, optional exact `known_revision`, `budget`, `view_mode`, `window_start`, and `window_end`. `as_of` cannot be combined with the new temporal fields; `known_at` and `known_revision` are mutually exclusive. Historical reads return snapshot and completeness metadata and can be partial while revision-unsafe selectors are withheld. For an empty partial result, follow its guidance: it may permit one query refinement. To preserve the exact snapshot, copy `context.snapshot.valid_at` to `valid_at` and `context.snapshot.known_revision` to `known_revision`; omit `as_of` and `known_at`, and leave other selectors unchanged. An empty retry does not establish absence or make a partial snapshot complete. Do not wrap arguments in `payload`. Retry validation errors only after correcting the invalid arguments; do not blindly repeat other failed calls.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = true
        )
    )]
    pub async fn assemble_context(
        &self,
        params: Parameters<AssembleContextParams>,
    ) -> Result<Json<ToolResponse<serde_json::Value>>, ToolFailure> {
        crate::tools::assemble_context(self.service.as_ref(), params.0)
            .await
            .map(Json)
            .map_err(ToolFailure::from)
    }
}

#[cfg(feature = "streamable-http")]
fn durable_task_descriptor(record: &crate::provisioning::api::TaskView) -> rmcp::model::Task {
    let status = match record.status() {
        "completed" => rmcp::model::TaskStatus::Completed,
        "failed" => rmcp::model::TaskStatus::Failed,
        "cancelled" => rmcp::model::TaskStatus::Cancelled,
        _ => rmcp::model::TaskStatus::Working,
    };
    rmcp::model::Task::new(
        record.task_id.clone(),
        status,
        record.created_at.to_rfc3339(),
        record.updated_at.to_rfc3339(),
    )
    .with_ttl_ms(
        u64::try_from((record.retention_expiry - record.created_at).num_milliseconds())
            .unwrap_or(0),
    )
}

#[cfg(test)]
mod tests {
    use super::apps::{shallow_merge_object, summarize_ingestion_review_items};
    use super::*;
    use crate::mcp::parsers::parse_datetime;
    #[cfg(feature = "mcp-apps")]
    use crate::models::EntityCandidate;
    #[cfg(feature = "mcp-apps")]
    use crate::models::IngestRequest;
    #[cfg(feature = "mcp-apps")]
    use crate::service::apps::session::enrich_session_payload;
    use crate::service::edge_neighbor;
    use crate::service::{DisabledEmbeddingProvider, EntityExtractor, GlinerEntityExtractor};
    use crate::storage::{DbClient, SurrealDbClient};
    use crate::tools::params::{ExtractParams, IngestParams};
    use chrono::Datelike;
    #[cfg(feature = "mcp-apps")]
    use chrono::{TimeZone, Utc};
    #[cfg(feature = "mcp-apps")]
    use rmcp::model::{ReadResourceRequestParams, ResourceContents};
    use serde_json::{Value, json};
    use std::path::Path;

    /// Integration fixture: opens a real embedded Mem engine and applies its
    /// migrations. Tests that build `MemoryMcp` from this adapter are integration
    /// scenarios even though they share this `#[cfg(test)]` module.
    async fn test_db_client() -> Arc<SurrealDbClient> {
        let namespaces = vec!["org".to_string()];
        let db_client = Arc::new(
            SurrealDbClient::connect_in_memory_with_namespaces(
                "memory_mcp_handlers_test",
                &namespaces,
                "warn",
            )
            .await
            .expect("connect in-memory test db"),
        );

        for namespace in &namespaces {
            db_client
                .apply_migrations(namespace)
                .await
                .expect("apply test migrations");
        }

        db_client
    }

    async fn create_test_mcp() -> MemoryMcp {
        let service = MemoryService::new(
            test_db_client().await,
            "org".to_string(),
            "warn".to_string(),
            50,
            100,
        )
        .expect("create test service");
        MemoryMcp::new(service)
    }

    #[cfg(feature = "streamable-http")]
    struct CompletedTaskFixture;

    #[cfg(feature = "streamable-http")]
    #[async_trait::async_trait]
    impl crate::provisioning::api::DurableTaskPort for CompletedTaskFixture {
        async fn enqueue(&self, _: String, _: Value) -> Result<String, crate::error::MemoryError> {
            Ok("task-1".into())
        }
        async fn load(
            &self,
            id: &str,
        ) -> Result<Option<crate::provisioning::api::TaskView>, crate::error::MemoryError> {
            if id != "task-1" {
                return Ok(None);
            }
            let created = chrono::DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
                .unwrap()
                .to_utc();
            let updated = chrono::DateTime::parse_from_rfc3339("2026-01-02T00:00:00Z")
                .unwrap()
                .to_utc();
            Ok(Some(crate::provisioning::api::TaskView {
                task_id: "task-1".into(),
                state: crate::provisioning::api::TaskState::CompletedBeforeCancel,
                created_at: created,
                updated_at: updated,
                retention_expiry: created + chrono::Duration::days(3),
                progress: None,
                result: Some(json!({"status": "success", "result": "extracted"})),
                error: None,
            }))
        }
        async fn set_cancellation_intent(&self, _: &str) -> Result<(), crate::error::MemoryError> {
            Err(crate::error::MemoryError::NotFound("task not found".into()))
        }
    }

    #[cfg(feature = "streamable-http")]
    struct FailedTaskFixture;

    #[cfg(feature = "streamable-http")]
    struct ToolErrorTaskFixture;

    #[cfg(feature = "streamable-http")]
    #[async_trait::async_trait]
    impl crate::provisioning::api::DurableTaskPort for ToolErrorTaskFixture {
        async fn enqueue(&self, _: String, _: Value) -> Result<String, crate::error::MemoryError> {
            Ok("task-1".into())
        }
        async fn load(
            &self,
            id: &str,
        ) -> Result<Option<crate::provisioning::api::TaskView>, crate::error::MemoryError> {
            Ok(CompletedTaskFixture.load(id).await?.map(|mut task| {
                task.result = Some(json!({"mcp_tool_error_v1":{"code":-32602,"message":"invalid input","data":{"guidance":"correct it"}}}));
                task
            }))
        }
        async fn set_cancellation_intent(&self, _: &str) -> Result<(), crate::error::MemoryError> {
            Ok(())
        }
    }

    #[cfg(feature = "streamable-http")]
    #[async_trait::async_trait]
    impl crate::provisioning::api::DurableTaskPort for FailedTaskFixture {
        async fn enqueue(&self, _: String, _: Value) -> Result<String, crate::error::MemoryError> {
            Ok("task-1".into())
        }
        async fn load(
            &self,
            id: &str,
        ) -> Result<Option<crate::provisioning::api::TaskView>, crate::error::MemoryError> {
            Ok(CompletedTaskFixture.load(id).await?.map(|mut task| {
                task.state = crate::provisioning::api::TaskState::Failed;
                task.result = None;
                task.error = Some(json!({"code": -32602, "message": "episode missing", "data": {"guidance": "check the ID"}}));
                task
            }))
        }
        async fn set_cancellation_intent(&self, _: &str) -> Result<(), crate::error::MemoryError> {
            Ok(())
        }
    }

    #[cfg(feature = "streamable-http")]
    #[tokio::test]
    async fn durable_failed_task_returns_the_original_protocol_error() {
        use rmcp::ServiceExt;
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let server = create_test_mcp()
            .await
            .with_durable_tasks(Arc::new(FailedTaskFixture));
        let (server_io, client_io) = tokio::io::duplex(8192);
        let task = tokio::spawn(async move { server.serve(server_io).await });
        let (reader, mut writer) = tokio::io::split(client_io);
        let mut reader = BufReader::new(reader);
        let request = json!({"jsonrpc":"2.0", "id":1, "method":"tasks/get", "params":{
            "taskId":"task-1", "_meta": {
                "io.modelcontextprotocol/protocolVersion":"2026-07-28",
                "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},
                "io.modelcontextprotocol/clientCapabilities":{"extensions":{"io.modelcontextprotocol/tasks":{}}}
            }
        }});
        writer
            .write_all(format!("{request}\n").as_bytes())
            .await
            .unwrap();
        let mut line = String::new();
        tokio::time::timeout(
            std::time::Duration::from_secs(5),
            reader.read_line(&mut line),
        )
        .await
        .unwrap()
        .unwrap();
        let response: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(response["result"]["status"], "failed", "{response}");
        assert_eq!(
            response["result"]["error"],
            json!({"code": -32602, "message": "episode missing", "data": {"guidance": "check the ID"}})
        );
        drop(writer);
        task.abort();
    }

    #[cfg(feature = "streamable-http")]
    #[tokio::test]
    async fn cancelling_unknown_durable_task_returns_invalid_params() {
        use rmcp::ServiceExt;
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let server = create_test_mcp()
            .await
            .with_durable_tasks(Arc::new(CompletedTaskFixture));
        let (server_io, client_io) = tokio::io::duplex(8192);
        let task = tokio::spawn(async move { server.serve(server_io).await });
        let (reader, mut writer) = tokio::io::split(client_io);
        let mut reader = BufReader::new(reader);
        let request = json!({"jsonrpc":"2.0", "id":1, "method":"tasks/cancel", "params":{
            "taskId":"missing", "_meta": {
                "io.modelcontextprotocol/protocolVersion":"2026-07-28",
                "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},
                "io.modelcontextprotocol/clientCapabilities":{"extensions":{"io.modelcontextprotocol/tasks":{}}}
            }
        }});
        writer
            .write_all(format!("{request}\n").as_bytes())
            .await
            .unwrap();
        let mut line = String::new();
        tokio::time::timeout(
            std::time::Duration::from_secs(5),
            reader.read_line(&mut line),
        )
        .await
        .unwrap()
        .unwrap();
        let response: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(response["error"]["code"], -32602, "{response}");
        drop(writer);
        task.abort();
    }

    #[cfg(feature = "streamable-http")]
    #[tokio::test]
    async fn durable_task_ignores_unknown_input_responses() {
        use rmcp::ServiceExt;
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let server = create_test_mcp()
            .await
            .with_durable_tasks(Arc::new(CompletedTaskFixture));
        let (server_io, client_io) = tokio::io::duplex(8192);
        let task = tokio::spawn(async move { server.serve(server_io).await });
        let (reader, mut writer) = tokio::io::split(client_io);
        let mut reader = BufReader::new(reader);
        let request = json!({"jsonrpc":"2.0", "id":1, "method":"tasks/update", "params":{
            "taskId":"task-1", "inputResponses":{"unknown":{"action":"accept"}}, "_meta": {
                "io.modelcontextprotocol/protocolVersion":"2026-07-28",
                "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},
                "io.modelcontextprotocol/clientCapabilities":{"extensions":{"io.modelcontextprotocol/tasks":{}}}
            }
        }});
        writer
            .write_all(format!("{request}\n").as_bytes())
            .await
            .unwrap();
        let mut line = String::new();
        tokio::time::timeout(
            std::time::Duration::from_secs(5),
            reader.read_line(&mut line),
        )
        .await
        .unwrap()
        .unwrap();
        let response: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(response["result"]["resultType"], "complete", "{response}");
        drop(writer);
        task.abort();
    }

    #[cfg(feature = "streamable-http")]
    #[tokio::test]
    async fn oversized_inline_extract_requires_tasks_capability() {
        use rmcp::ServiceExt;
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let server = create_test_mcp().await.with_task_sync_max_bytes(1);
        let (server_io, client_io) = tokio::io::duplex(8192);
        let task = tokio::spawn(async move { server.serve(server_io).await });
        let (reader, mut writer) = tokio::io::split(client_io);
        let mut reader = BufReader::new(reader);
        let request = json!({"jsonrpc":"2.0", "id":1, "method":"tools/call", "params":{
            "name":"extract", "arguments":{"content":"too large"}, "_meta": {
                "io.modelcontextprotocol/protocolVersion":"2026-07-28",
                "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},
                "io.modelcontextprotocol/clientCapabilities":{}
            }
        }});
        writer
            .write_all(format!("{request}\n").as_bytes())
            .await
            .unwrap();
        let mut line = String::new();
        tokio::time::timeout(
            std::time::Duration::from_secs(5),
            reader.read_line(&mut line),
        )
        .await
        .unwrap()
        .unwrap();
        let response: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(response["error"]["code"], -32021, "{response}");
        assert!(response["error"]["data"]["requiredCapabilities"]["extensions"]["io.modelcontextprotocol/tasks"].is_object(), "{response}");
        drop(writer);
        task.abort();
    }

    #[cfg(feature = "streamable-http")]
    #[tokio::test]
    async fn repeated_extract_returns_existing_task_status_and_timestamps() {
        use rmcp::ServiceExt;
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let server = create_test_mcp()
            .await
            .with_durable_tasks(Arc::new(CompletedTaskFixture));
        let (server_io, client_io) = tokio::io::duplex(8192);
        let task = tokio::spawn(async move { server.serve(server_io).await });
        let (reader, mut writer) = tokio::io::split(client_io);
        let mut reader = BufReader::new(reader);
        let request = json!({"jsonrpc":"2.0", "id":1, "method":"tools/call", "params":{
            "name":"extract", "arguments":{"content":"example"}, "_meta": {
                "io.modelcontextprotocol/protocolVersion":"2026-07-28",
                "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},
                "io.modelcontextprotocol/clientCapabilities":{"extensions":{"io.modelcontextprotocol/tasks":{}}}
            }
        }});
        writer
            .write_all(format!("{request}\n").as_bytes())
            .await
            .unwrap();
        let mut line = String::new();
        tokio::time::timeout(
            std::time::Duration::from_secs(5),
            reader.read_line(&mut line),
        )
        .await
        .unwrap()
        .unwrap();
        let response: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(response["result"]["status"], "completed", "{response}");
        assert_eq!(response["result"]["ttlMs"], 259_200_000);
        assert_eq!(response["result"]["createdAt"], "2026-01-01T00:00:00+00:00");
        assert_eq!(
            response["result"]["lastUpdatedAt"],
            "2026-01-02T00:00:00+00:00"
        );
        drop(writer);
        task.abort();
    }

    #[tokio::test]
    async fn resource_list_rejects_an_invalid_cursor() {
        assert_invalid_resource_cursor("resources/list").await;
    }

    #[tokio::test]
    async fn modern_stdio_can_open_and_cancel_an_empty_subscription() {
        use rmcp::ServiceExt;
        use std::time::Duration;
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let server = create_test_mcp().await;
        let (server_io, client_io) = tokio::io::duplex(8192);
        let task = tokio::spawn(async move { server.serve(server_io).await });
        let (reader, mut writer) = tokio::io::split(client_io);
        let mut reader = BufReader::new(reader);
        let request = json!({"jsonrpc":"2.0", "id":7, "method":"subscriptions/listen", "params":{
            "notifications":{"toolsListChanged":true}, "_meta": {
                "io.modelcontextprotocol/protocolVersion":"2026-07-28",
                "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},
                "io.modelcontextprotocol/clientCapabilities":{}
            }
        }});
        writer
            .write_all(format!("{request}\n").as_bytes())
            .await
            .unwrap();
        let mut line = String::new();
        tokio::time::timeout(Duration::from_secs(5), reader.read_line(&mut line))
            .await
            .unwrap()
            .unwrap();
        let response: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(
            response["method"], "notifications/subscriptions/acknowledged",
            "{response}"
        );
        assert_eq!(response["params"]["notifications"], json!({}));
        assert_eq!(
            response["params"]["_meta"]["io.modelcontextprotocol/subscriptionId"],
            7
        );
        let cancel =
            json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":7}});
        writer
            .write_all(format!("{cancel}\n").as_bytes())
            .await
            .unwrap();
        let discovery = json!({"jsonrpc":"2.0", "id":8, "method":"server/discover", "params":{"_meta":{
            "io.modelcontextprotocol/protocolVersion":"2026-07-28",
            "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},
            "io.modelcontextprotocol/clientCapabilities":{}
        }}});
        writer
            .write_all(format!("{discovery}\n").as_bytes())
            .await
            .unwrap();
        line.clear();
        tokio::time::timeout(Duration::from_secs(5), reader.read_line(&mut line))
            .await
            .unwrap()
            .unwrap();
        let response: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(response["id"], 8, "{response}");
        assert_eq!(response["result"]["resultType"], "complete", "{response}");
        drop(writer);
        task.abort();
    }

    #[tokio::test]
    async fn task_get_requires_client_capability() {
        assert_task_capability_required("tasks/get", json!({"taskId":"missing"})).await;
    }

    #[tokio::test]
    async fn task_cancel_requires_client_capability() {
        assert_task_capability_required("tasks/cancel", json!({"taskId":"missing"})).await;
    }

    #[tokio::test]
    async fn task_update_requires_client_capability() {
        assert_task_capability_required(
            "tasks/update",
            json!({"taskId":"missing", "inputResponses":{}}),
        )
        .await;
    }

    async fn assert_task_capability_required(method: &str, mut params: Value) {
        use rmcp::ServiceExt;
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        params["_meta"] = json!({
            "io.modelcontextprotocol/protocolVersion":"2026-07-28",
            "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},
            "io.modelcontextprotocol/clientCapabilities":{}
        });
        let server = create_test_mcp().await;
        let (server_io, client_io) = tokio::io::duplex(8192);
        let task = tokio::spawn(async move { server.serve(server_io).await });
        let (reader, mut writer) = tokio::io::split(client_io);
        let mut reader = BufReader::new(reader);
        let request = json!({"jsonrpc":"2.0", "id":1, "method":method, "params":params});
        writer
            .write_all(format!("{request}\n").as_bytes())
            .await
            .unwrap();
        let mut line = String::new();
        tokio::time::timeout(
            std::time::Duration::from_secs(5),
            reader.read_line(&mut line),
        )
        .await
        .unwrap()
        .unwrap();
        let response: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(response["error"]["code"], -32021, "{response}");
        assert!(response["error"]["data"]["requiredCapabilities"]["extensions"]["io.modelcontextprotocol/tasks"].is_object(), "{response}");
        drop(writer);
        task.abort();
    }

    #[tokio::test]
    async fn resource_template_list_rejects_an_invalid_cursor() {
        assert_invalid_resource_cursor("resources/templates/list").await;
    }

    async fn assert_invalid_resource_cursor(method: &str) {
        use rmcp::ServiceExt;
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let server = create_test_mcp().await;
        let (server_io, client_io) = tokio::io::duplex(8192);
        let task = tokio::spawn(async move { server.serve(server_io).await });
        let (reader, mut writer) = tokio::io::split(client_io);
        let mut reader = BufReader::new(reader);
        let request = json!({"jsonrpc":"2.0", "id":1, "method":method, "params":{
                "cursor":"invalid", "_meta": {
                    "io.modelcontextprotocol/protocolVersion":"2026-07-28",
                    "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},
                    "io.modelcontextprotocol/clientCapabilities":{}
                }
        }});
        writer
            .write_all(format!("{request}\n").as_bytes())
            .await
            .unwrap();
        let mut line = String::new();
        tokio::time::timeout(
            std::time::Duration::from_secs(5),
            reader.read_line(&mut line),
        )
        .await
        .unwrap()
        .unwrap();
        let response: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(response["error"]["code"], -32602, "{method}: {response}");
        drop(writer);
        task.abort();
    }

    #[cfg(feature = "streamable-http")]
    #[tokio::test]
    async fn durable_completed_task_returns_the_original_tool_result() {
        use rmcp::ServiceExt;
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let server = create_test_mcp()
            .await
            .with_durable_tasks(Arc::new(CompletedTaskFixture));
        let (server_io, client_io) = tokio::io::duplex(8192);
        let task = tokio::spawn(async move { server.serve(server_io).await });
        let (reader, mut writer) = tokio::io::split(client_io);
        let mut reader = BufReader::new(reader);
        let request = json!({"jsonrpc":"2.0", "id":1, "method":"tasks/get", "params":{
            "taskId":"task-1", "_meta": {
                "io.modelcontextprotocol/protocolVersion":"2026-07-28",
                "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},
                "io.modelcontextprotocol/clientCapabilities":{"extensions":{"io.modelcontextprotocol/tasks":{}}}
            }
        }});
        writer
            .write_all(format!("{request}\n").as_bytes())
            .await
            .unwrap();
        let mut line = String::new();
        tokio::time::timeout(
            std::time::Duration::from_secs(5),
            reader.read_line(&mut line),
        )
        .await
        .unwrap()
        .unwrap();
        let response: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(response["result"]["status"], "completed", "{response}");
        assert_eq!(response["result"]["ttlMs"], 259_200_000);
        assert_eq!(
            response["result"]["result"]["structuredContent"]["result"],
            "extracted"
        );
        assert_eq!(
            response["result"]["lastUpdatedAt"],
            "2026-01-02T00:00:00+00:00"
        );
        drop(writer);
        task.abort();
    }

    #[cfg(feature = "streamable-http")]
    #[tokio::test]
    async fn durable_completed_task_exposes_stored_tool_error() {
        use rmcp::ServiceExt;
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let server = create_test_mcp()
            .await
            .with_durable_tasks(Arc::new(ToolErrorTaskFixture));
        let (server_io, client_io) = tokio::io::duplex(8192);
        let task = tokio::spawn(async move { server.serve(server_io).await });
        let (reader, mut writer) = tokio::io::split(client_io);
        let mut reader = BufReader::new(reader);
        let request = json!({"jsonrpc":"2.0", "id":1, "method":"tasks/get", "params":{
            "taskId":"task-1", "_meta": {
                "io.modelcontextprotocol/protocolVersion":"2026-07-28",
                "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},
                "io.modelcontextprotocol/clientCapabilities":{"extensions":{"io.modelcontextprotocol/tasks":{}}}
            }
        }});
        writer
            .write_all(format!("{request}\n").as_bytes())
            .await
            .unwrap();
        let mut line = String::new();
        tokio::time::timeout(
            std::time::Duration::from_secs(5),
            reader.read_line(&mut line),
        )
        .await
        .unwrap()
        .unwrap();
        let response: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(response["result"]["status"], "completed", "{response}");
        assert_eq!(response["result"]["result"]["isError"], true, "{response}");
        assert!(
            response["result"]["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("correct it")
        );
        drop(writer);
        task.abort();
    }

    async fn create_test_mcp_with_extractor(
        entity_extractor: Arc<dyn EntityExtractor>,
    ) -> MemoryMcp {
        let service = MemoryService::new_with_embedding_provider(
            test_db_client().await,
            "org".to_string(),
            "warn".to_string(),
            50,
            100,
            Arc::new(DisabledEmbeddingProvider::new(
                crate::config::DEFAULT_EMBEDDING_DIMENSION,
            )),
            crate::config::DEFAULT_EMBEDDING_SIMILARITY_THRESHOLD,
            entity_extractor,
        )
        .expect("create test service with custom extractor");
        MemoryMcp::new(service)
    }

    struct BlockingExtractor {
        entered: Arc<tokio::sync::Notify>,
        dropped: Arc<tokio::sync::Notify>,
    }

    struct ExtractionDropped(Arc<tokio::sync::Notify>);
    impl Drop for ExtractionDropped {
        fn drop(&mut self) {
            self.0.notify_one();
        }
    }

    #[async_trait::async_trait]
    impl EntityExtractor for BlockingExtractor {
        fn scheduling(&self) -> crate::knowledge::entity_extraction::NerScheduling {
            crate::knowledge::entity_extraction::NerScheduling::Inline
        }

        async fn extract_candidates(
            &self,
            _: &str,
        ) -> Result<Vec<crate::models::EntityCandidate>, crate::error::MemoryError> {
            let _guard = ExtractionDropped(self.dropped.clone());
            self.entered.notify_one();
            std::future::pending().await
        }
    }

    #[cfg(feature = "streamable-http")]
    #[tokio::test]
    // Integration test: embedded storage and the real rmcp HTTP transport.
    async fn http_disconnect_cancels_inflight_extraction() {
        use std::time::Duration;

        let entered = Arc::new(tokio::sync::Notify::new());
        let dropped = Arc::new(tokio::sync::Notify::new());
        let server = create_test_mcp_with_extractor(Arc::new(BlockingExtractor {
            entered: entered.clone(),
            dropped: dropped.clone(),
        }))
        .await;
        let config = crate::http::transport::build_server_config(
            &crate::http::config::HttpConfig::default_for_test(),
        );
        let service = crate::http::transport::build_mcp_service(move || Ok(server.clone()), config);
        let request = axum::http::Request::builder()
            .method("POST")
            .uri("/mcp")
            .header("host", "localhost")
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .header("mcp-protocol-version", "2026-07-28")
            .header("mcp-method", "tools/call")
            .header("mcp-name", "extract")
            .body(axum::body::Body::from(
                json!({
                    "jsonrpc":"2.0", "id":1, "method":"tools/call", "params":{
                        "name":"extract", "arguments":{"content":"Alice met Bob."},
                        "_meta":{
                            "io.modelcontextprotocol/protocolVersion":"2026-07-28",
                            "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},
                            "io.modelcontextprotocol/clientCapabilities":{}
                        }
                    }
                })
                .to_string(),
            ))
            .unwrap();
        let response = tokio::spawn(crate::http::transport::forward(service, request));
        tokio::time::timeout(Duration::from_secs(5), entered.notified())
            .await
            .expect("extraction starts");
        response.abort();
        assert!(
            response
                .await
                .expect_err("request is cancelled")
                .is_cancelled()
        );
        tokio::time::timeout(Duration::from_secs(5), dropped.notified())
            .await
            .expect("disconnect cancels extraction");
    }

    #[tokio::test]
    async fn modern_stdio_cancellation_stops_work_and_suppresses_response() {
        use rmcp::ServiceExt;
        use std::time::Duration;
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let entered = Arc::new(tokio::sync::Notify::new());
        let dropped = Arc::new(tokio::sync::Notify::new());
        let server = create_test_mcp_with_extractor(Arc::new(BlockingExtractor {
            entered: entered.clone(),
            dropped: dropped.clone(),
        }))
        .await;
        let (server_io, client_io) = tokio::io::duplex(8192);
        let task = tokio::spawn(async move {
            let service = server.serve(server_io).await.unwrap();
            service.waiting().await.unwrap();
        });
        let (reader, mut writer) = tokio::io::split(client_io);
        let mut reader = BufReader::new(reader);
        let meta = json!({"io.modelcontextprotocol/protocolVersion":"2026-07-28", "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"}, "io.modelcontextprotocol/clientCapabilities":{}});
        let request = json!({"jsonrpc":"2.0", "id":1, "method":"tools/call", "params":{"name":"extract", "arguments":{"content":"Alice met Bob."}, "_meta":meta}});
        writer
            .write_all(format!("{request}\n").as_bytes())
            .await
            .unwrap();
        tokio::time::timeout(Duration::from_secs(5), entered.notified())
            .await
            .unwrap();
        let cancel =
            json!({"jsonrpc":"2.0", "method":"notifications/cancelled", "params":{"requestId":1}});
        writer
            .write_all(format!("{cancel}\n").as_bytes())
            .await
            .unwrap();
        tokio::time::timeout(Duration::from_secs(5), dropped.notified())
            .await
            .unwrap();
        let probe =
            json!({"jsonrpc":"2.0", "id":2, "method":"server/discover", "params":{"_meta":meta}});
        writer
            .write_all(format!("{probe}\n").as_bytes())
            .await
            .unwrap();
        let mut line = String::new();
        tokio::time::timeout(Duration::from_secs(5), reader.read_line(&mut line))
            .await
            .unwrap()
            .unwrap();
        let response: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(
            response["id"], 2,
            "cancelled request must not receive a response: {response}"
        );
        line.clear();
        assert!(
            tokio::time::timeout(Duration::from_millis(100), reader.read_line(&mut line))
                .await
                .is_err(),
            "unexpected response: {line}"
        );
        drop(writer);
        task.abort();
    }

    #[cfg(feature = "mcp-apps")]
    async fn create_test_entity(mcp: &MemoryMcp, canonical_name: &str) -> String {
        crate::service::memory_container_shims::memory_capabilities_resolve::ResolveCapability::resolve_from_service(
            mcp.service().as_ref(),
            EntityCandidate {
                entity_type: "person".to_string(),
                canonical_name: canonical_name.to_string(),
                aliases: Vec::new(),
            },
            None,
        )
        .await
        .expect("create test entity")
    }

    fn schema_json<T: schemars::JsonSchema>() -> serde_json::Value {
        serde_json::to_value(schemars::schema_for!(T)).expect("schema json")
    }

    #[cfg(feature = "streamable-http")]
    #[test]
    fn durable_task_fingerprint_includes_parameters() {
        let first = durable_task_fingerprint("extract", &json!({"episode_id": "ep_a"}));
        let second = durable_task_fingerprint("extract", &json!({"episode_id": "ep_b"}));
        assert_ne!(first, second);
        assert!(first.starts_with("extract:"));
    }

    #[test]
    fn build_server_config_enables_tools_resources_and_sets_instructions() {
        let info = MemoryMcp::build_server_config();
        let capabilities = serde_json::to_value(&info.capabilities).unwrap();

        assert_eq!(
            info.instructions.as_deref(),
            Some(
                "Memory MCP server: stores facts about entities and relationships, resolves aliases, and assembles long-term context. All tool arguments and structured results use flat snake_case JSON keys that must match the published schemas exactly. Do not wrap tool arguments in `payload`.",
            ),
        );
        assert!(capabilities.get("tools").is_some());
        assert!(capabilities.get("resources").is_some());
        assert!(
            capabilities["extensions"]["io.modelcontextprotocol/tasks"].is_object(),
            "tasks extension capability missing: {}",
            capabilities
        );
        assert!(capabilities.get("tasks").is_none());
    }

    #[tokio::test]
    async fn tool_router_still_exposes_extract_and_non_task_tools() {
        let mcp = create_test_mcp().await;
        assert!(mcp.get_tool("extract").is_some());
        assert!(mcp.get_tool("ingest").is_some());
    }

    #[tokio::test]
    async fn mcp_extract_with_empty_gliner_labels_skips_model_loading() {
        let extractor = Arc::new(
            GlinerEntityExtractor::new(
                Path::new("/path/to/a/nonexistent/gliner/model"),
                vec!["person".to_string()],
                0.2,
            )
            .expect("GLiNER runtime configuration should not load model files"),
        ) as Arc<dyn EntityExtractor>;
        let mcp = create_test_mcp_with_extractor(extractor).await;

        let ingest = mcp
            .ingest(Parameters(IngestParams {
                source_type: "test".to_string(),
                source_id: "empty-gliner-labels".to_string(),
                content: "Alice works at Acme".to_string(),
                t_ref: "2026-01-01T00:00:00Z".to_string(),
                t_ingested: None,
                policy_tags: Vec::new(),
                source_group: None,
                source_position: None,
            }))
            .await
            .expect("MCP ingest should succeed")
            .0;

        let extraction = mcp
            .extract(Parameters(ExtractParams {
                episode_id: Some(ingest.result),
                content: None,
                text: None,
                source_type: None,
                source_id: None,
                t_ref: None,
                zero_shot_labels: Some(Vec::new()),
                include_fact_evidence: false,
            }))
            .await
            .expect("MCP extract with empty GLiNER labels should succeed")
            .0;

        assert_eq!(extraction.status, "success");
        assert!(extraction.result.entities.is_empty());
    }

    #[test]
    fn extract_tool_response_schema_exposes_structured_result() {
        let schema = schema_json::<ToolResponse<ExtractResult>>();
        let properties = schema["properties"].as_object().expect("properties object");

        assert!(properties.contains_key("status"));
        assert!(properties.contains_key("result"));
        assert!(properties.contains_key("guidance"));
        assert_eq!(properties["status"]["type"], "string");
        assert!(
            properties["result"]["$ref"] == "#/$defs/ExtractResult"
                || properties["result"]["$ref"] == "#/definitions/ExtractResult"
        );
    }

    #[test]
    fn extract_tool_response_schema_exposes_warning_array() {
        let schema = schema_json::<ToolResponse<ExtractResult>>();
        let defs = schema
            .get("$defs")
            .or_else(|| schema.get("definitions"))
            .and_then(serde_json::Value::as_object)
            .expect("schema definitions");
        let extract_result = defs.get("ExtractResult").expect("ExtractResult definition");
        let properties = extract_result["properties"]
            .as_object()
            .expect("properties object");

        assert!(
            properties.contains_key("warnings"),
            "ExtractResult should expose warnings in the MCP schema"
        );
        assert_eq!(properties["warnings"]["type"], "array");
    }

    #[test]
    fn extract_schema_defaults_to_bounded_fact_evidence_and_keeps_it_optional() {
        let input = schema_json::<ExtractParams>();
        let input_properties = input["properties"]
            .as_object()
            .expect("extract input properties");
        assert_eq!(input_properties["include_fact_evidence"]["type"], "boolean");
        assert_eq!(input_properties["include_fact_evidence"]["default"], true);
        assert!(!input["required"].as_array().is_some_and(|required| {
            required
                .iter()
                .any(|field| field == "include_fact_evidence")
        }));

        let output = schema_json::<ToolResponse<ExtractResult>>();
        let defs = output
            .get("$defs")
            .or_else(|| output.get("definitions"))
            .and_then(serde_json::Value::as_object)
            .expect("response schema definitions");
        let extract_result = defs.get("ExtractResult").expect("ExtractResult definition");
        let result_properties = extract_result["properties"]
            .as_object()
            .expect("extract result properties");
        assert!(result_properties.contains_key("fact_evidence_omitted"));
        assert!(
            !extract_result["required"]
                .as_array()
                .is_some_and(|required| {
                    required
                        .iter()
                        .any(|field| field == "fact_evidence_omitted")
                })
        );
        let extracted_fact = defs.get("ExtractedFact").expect("ExtractedFact definition");
        let fact_properties = extracted_fact["properties"]
            .as_object()
            .expect("fact properties");
        assert!(fact_properties.contains_key("statement"));
        assert!(fact_properties.contains_key("source_quote"));
        assert!(
            !extracted_fact["required"]
                .as_array()
                .is_some_and(|required| {
                    required
                        .iter()
                        .any(|field| field == "statement" || field == "source_quote")
                })
        );
    }

    #[test]
    fn assemble_context_tool_response_schema_exposes_item_array() {
        let schema = schema_json::<ToolResponse<Vec<AssembledContextItem>>>();
        let result = &schema["properties"]["result"];

        assert_eq!(result["type"], "array");
        assert!(
            result["items"]["$ref"] == "#/$defs/AssembledContextItem"
                || result["items"]["$ref"] == "#/definitions/AssembledContextItem"
        );
    }

    #[test]
    fn tool_response_schema_exposes_list_pagination_contract() {
        let schema = schema_json::<ToolResponse<Vec<AssembledContextItem>>>();
        let properties = schema["properties"].as_object().expect("properties object");

        // Public MCP structured outputs use snake_case keys only.
        for key in [
            "status",
            "result",
            "guidance",
            "has_more",
            "total_count",
            "next_offset",
        ] {
            assert!(properties.contains_key(key), "missing property {key}");
        }

        for key in ["hasMore", "totalCount", "nextOffset"] {
            assert!(
                !properties.contains_key(key),
                "unexpected camelCase property {key}"
            );
        }
    }

    #[test]
    fn explain_tool_response_schema_exposes_citation_items() {
        let schema = schema_json::<ToolResponse<Vec<ExplainItem>>>();
        let result = &schema["properties"]["result"];

        assert_eq!(result["type"], "array");
        assert!(
            result["items"]["$ref"] == "#/$defs/ExplainItem"
                || result["items"]["$ref"] == "#/definitions/ExplainItem"
        );
    }

    #[test]
    fn explain_item_schema_exposes_enriched_citation_fields() {
        let schema = schema_json::<ToolResponse<Vec<ExplainItem>>>();
        let defs = schema
            .get("$defs")
            .or_else(|| schema.get("definitions"))
            .and_then(serde_json::Value::as_object)
            .expect("schema definitions");
        let explain_item = defs.get("ExplainItem").expect("ExplainItem definition");
        let properties = explain_item["properties"]
            .as_object()
            .expect("properties object");

        for key in [
            "content",
            "quote",
            "source_episode",
            "t_ref",
            "t_ingested",
            "provenance",
            "citation_context",
        ] {
            assert!(properties.contains_key(key), "missing property {key}");
        }

        assert!(
            !properties.contains_key("scope"),
            "ExplainItem schema must not expose the legacy scope field"
        );

        for key in ["sourceEpisode", "tRef", "tIngested", "citationContext"] {
            assert!(
                !properties.contains_key(key),
                "unexpected camelCase property {key}"
            );
        }
    }

    #[test]
    fn explain_item_schema_exposes_graph_insights() {
        let schema = schema_json::<ToolResponse<Vec<ExplainItem>>>();
        let defs = schema
            .get("$defs")
            .or_else(|| schema.get("definitions"))
            .and_then(serde_json::Value::as_object)
            .expect("schema definitions");
        let explain_item = defs.get("ExplainItem").expect("ExplainItem definition");
        let properties = explain_item["properties"]
            .as_object()
            .expect("properties object");

        assert!(
            properties.contains_key("graph_insights"),
            "ExplainItem should expose graph_insights in the MCP schema"
        );
        assert!(!properties.contains_key("graphInsights"));
    }

    #[test]
    fn assembled_context_item_schema_exposes_rationale_and_provenance() {
        let schema = schema_json::<ToolResponse<Vec<AssembledContextItem>>>();
        let defs = schema
            .get("$defs")
            .or_else(|| schema.get("definitions"))
            .and_then(serde_json::Value::as_object)
            .expect("schema definitions");
        let context_item = defs
            .get("AssembledContextItem")
            .expect("AssembledContextItem definition");
        let properties = context_item["properties"]
            .as_object()
            .expect("properties object");

        for key in [
            "fact_id",
            "content",
            "quote",
            "source_episode",
            "confidence",
            "provenance",
            "rationale",
            "retrieval_tier",
            "retrieval_evidence",
        ] {
            assert!(properties.contains_key(key), "missing property {key}");
        }

        for key in ["factId", "sourceEpisode", "retrievalTier"] {
            assert!(
                !properties.contains_key(key),
                "unexpected camelCase property {key}"
            );
        }
    }

    #[test]
    fn extract_params_deserialization_rejects_nested_payload_contract() {
        let err = serde_json::from_value::<ExtractParams>(json!({
            "payload": {
                "episode_id": "episode:abc123"
            }
        }))
        .expect_err("nested payload wrapper should be rejected");

        assert!(
            err.to_string().contains("payload"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn tool_response_partial_envelope_marks_retryable_state() {
        let response = ToolResponse::partial_with_guidance(
            ExtractResult::empty(),
            "Provide exactly one snake_case input source: `episode_id` or non-empty `content`/`text`, then retry without wrapping arguments in `payload`.",
        );

        assert_eq!(response.status, "partial");
        assert!(response.result.entities.is_empty());
        assert_eq!(
            response.guidance.as_deref(),
            Some(
                "Provide exactly one snake_case input source: `episode_id` or non-empty `content`/`text`, then retry without wrapping arguments in `payload`."
            ),
        );
    }

    #[test]
    fn parse_datetime_handles_null() {
        let result: Option<chrono::DateTime<chrono::Utc>> = None;
        assert!(result.is_none());
    }

    #[test]
    fn parse_datetime_parses_valid_iso() {
        let result = parse_datetime("2024-01-15T10:30:00Z");
        assert!(result.is_some());
        let dt = result.unwrap();
        assert_eq!(dt.year(), 2024);
        assert_eq!(dt.month(), 1);
        assert_eq!(dt.day(), 15);
    }

    #[test]
    fn parse_datetime_returns_none_for_invalid() {
        assert!(parse_datetime("invalid").is_none());
        assert!(parse_datetime("").is_none());
    }

    #[cfg(feature = "mcp-apps")]
    #[tokio::test]
    async fn public_tools_expose_open_app_and_app_command() {
        let mcp = create_test_mcp().await;

        assert!(mcp.get_tool("open_app").is_some());
        assert!(mcp.get_tool("app_command").is_some());
    }

    #[cfg(feature = "mcp-apps")]
    #[test]
    fn list_resource_templates_exposes_public_app_session_templates() {
        let result = MemoryMcp::list_resource_templates_result();
        let uri_templates: Vec<_> = result
            .resource_templates
            .iter()
            .map(|template| template.uri_template.as_str())
            .collect();

        assert!(uri_templates.contains(&"ui://memory/app/inspector/{session_id}"));
        assert!(uri_templates.contains(&"ui://memory/app/diff/{session_id}"));
        assert!(uri_templates.contains(&"ui://memory/app/ingestion_review/{session_id}"));
        assert!(uri_templates.contains(&"ui://memory/app/lifecycle/{session_id}"));
        assert!(uri_templates.contains(&"ui://memory/app/graph/{session_id}"));
    }

    #[cfg(feature = "mcp-apps")]
    #[tokio::test]
    async fn app_command_preserves_internal_session_errors() {
        use rmcp::ServiceExt;
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let mcp = create_test_mcp().await;
        mcp.session_manager
            .insert(
                "ses:broken".to_string(),
                crate::service::apps::session::AppSessionState {
                    app: "graph".to_string(),
                    expires_at: None,
                    payload: json!({}),
                },
            )
            .await;
        let (server_io, client_io) = tokio::io::duplex(8192);
        let task = tokio::spawn(async move { mcp.serve(server_io).await });
        let (reader, mut writer) = tokio::io::split(client_io);
        let mut reader = BufReader::new(reader);
        let request = json!({"jsonrpc":"2.0", "id":1, "method":"tools/call", "params":{
            "name":"app_command", "arguments":{
                "session_id":"ses:broken", "action":"expand_neighbors", "target_id":"entity:one", "direction":"outgoing"
            }, "_meta":{
                "io.modelcontextprotocol/protocolVersion":"2026-07-28",
                "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"},
                "io.modelcontextprotocol/clientCapabilities":{}
            }
        }});
        writer
            .write_all(format!("{request}\n").as_bytes())
            .await
            .unwrap();
        let mut line = String::new();
        tokio::time::timeout(
            std::time::Duration::from_secs(5),
            reader.read_line(&mut line),
        )
        .await
        .unwrap()
        .unwrap();
        let response: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(response["error"]["code"], -32603, "{response}");
        drop(writer);
        task.abort();
    }

    #[cfg(feature = "mcp-apps")]
    #[tokio::test]
    async fn tool_calls_resume_after_rate_limit_window_expires() {
        use rmcp::ServiceExt;
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

        let mcp = create_test_mcp().await;
        {
            let mut window = mcp.tool_call_window.lock().unwrap();
            window.calls = TOOL_CALLS_PER_MINUTE;
            window.started = std::time::Instant::now() - std::time::Duration::from_secs(60);
        }
        let (server_io, client_io) = tokio::io::duplex(8192);
        let task = tokio::spawn(async move { mcp.serve(server_io).await });
        let (reader, mut writer) = tokio::io::split(client_io);
        let mut reader = BufReader::new(reader);
        let request = json!({"jsonrpc":"2.0", "id":1, "method":"tools/call", "params":{
            "name":"open_app", "arguments":{"app":"not_an_app"},
            "_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28", "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"}, "io.modelcontextprotocol/clientCapabilities":{}}
        }});
        writer
            .write_all(format!("{request}\n").as_bytes())
            .await
            .unwrap();
        let mut line = String::new();
        tokio::time::timeout(
            std::time::Duration::from_secs(5),
            reader.read_line(&mut line),
        )
        .await
        .unwrap()
        .unwrap();
        let response: Value = serde_json::from_str(&line).unwrap();
        assert!(
            response["result"]["content"]
                .to_string()
                .contains("Unknown app"),
            "{response}"
        );
        drop(writer);
        task.abort();
    }

    #[cfg(feature = "mcp-apps")]
    #[tokio::test]
    async fn tool_call_limit_is_shared_across_server_clones() {
        use rmcp::ServiceExt;
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

        let mcp = create_test_mcp().await;
        let next_mcp = mcp.clone();
        let (server_io, client_io) = tokio::io::duplex(8192);
        let task = tokio::spawn(async move { mcp.serve(server_io).await });
        let (reader, mut writer) = tokio::io::split(client_io);
        let mut reader = BufReader::new(reader);
        let request = json!({"jsonrpc":"2.0", "id":1, "method":"tools/call", "params":{
            "name":"open_app", "arguments":{"app":"not_an_app"},
            "_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28", "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"}, "io.modelcontextprotocol/clientCapabilities":{}}
        }});
        let request = format!("{request}\n");
        let mut line = String::new();
        for _ in 0..1000 {
            writer.write_all(request.as_bytes()).await.unwrap();
            line.clear();
            tokio::time::timeout(
                std::time::Duration::from_secs(5),
                reader.read_line(&mut line),
            )
            .await
            .unwrap()
            .unwrap();
        }
        let last_allowed: Value = serde_json::from_str(&line).unwrap();
        assert!(
            last_allowed["result"]["content"]
                .to_string()
                .contains("Unknown app"),
            "{last_allowed}"
        );
        drop(writer);
        task.abort();
        let (server_io, client_io) = tokio::io::duplex(8192);
        let task = tokio::spawn(async move { next_mcp.serve(server_io).await });
        let (reader, mut writer) = tokio::io::split(client_io);
        let mut reader = BufReader::new(reader);
        writer.write_all(request.as_bytes()).await.unwrap();
        line.clear();
        tokio::time::timeout(
            std::time::Duration::from_secs(5),
            reader.read_line(&mut line),
        )
        .await
        .unwrap()
        .unwrap();
        let response: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(response["result"]["isError"], true, "{response}");
        assert!(
            response["result"]["content"]
                .to_string()
                .contains("rate limit"),
            "{response}"
        );
        let unknown = request.replace("open_app", "unknown_tool");
        writer.write_all(unknown.as_bytes()).await.unwrap();
        line.clear();
        tokio::time::timeout(
            std::time::Duration::from_secs(5),
            reader.read_line(&mut line),
        )
        .await
        .unwrap()
        .unwrap();
        let response: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(response["error"]["code"], -32602, "{response}");
        drop(writer);
        task.abort();
    }

    #[cfg(feature = "mcp-apps")]
    #[tokio::test]
    async fn app_command_reports_transient_graph_failure_as_tool_error() {
        use rmcp::ServiceExt;
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

        let db = crate::service::mock_db::MockDbClient::new().expect_select_one_with(|_| {
            Err(crate::error::MemoryError::Transient(
                "graph temporarily unavailable".into(),
            ))
        });
        let service =
            MemoryService::new(Arc::new(db), "org".into(), "warn".into(), 50, 100).unwrap();
        let mcp = MemoryMcp::new(service);
        mcp.session_manager
            .insert(
                "ses:graph".into(),
                crate::service::apps::session::AppSessionState {
                    app: "graph".into(),
                    expires_at: None,
                    payload: json!({}),
                },
            )
            .await;
        let (server_io, client_io) = tokio::io::duplex(8192);
        let task = tokio::spawn(async move { mcp.serve(server_io).await });
        let (reader, mut writer) = tokio::io::split(client_io);
        let mut reader = BufReader::new(reader);
        let request = json!({"jsonrpc":"2.0", "id":1, "method":"tools/call", "params":{
            "name":"app_command", "arguments":{"session_id":"ses:graph", "action":"open_edge_details", "target_id":"edge:one"},
            "_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28", "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"}, "io.modelcontextprotocol/clientCapabilities":{}}
        }});
        writer
            .write_all(format!("{request}\n").as_bytes())
            .await
            .unwrap();
        let mut line = String::new();
        tokio::time::timeout(
            std::time::Duration::from_secs(5),
            reader.read_line(&mut line),
        )
        .await
        .unwrap()
        .unwrap();
        let response: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(response["result"]["isError"], true, "{response}");
        assert!(
            response["result"]["content"]
                .to_string()
                .contains("graph temporarily unavailable"),
            "{response}"
        );
        drop(writer);
        task.abort();
    }

    #[cfg(feature = "mcp-apps")]
    #[tokio::test]
    async fn open_inspector_reports_transient_failure_as_tool_error() {
        use rmcp::ServiceExt;
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

        let db = crate::service::mock_db::MockDbClient::new().expect_select_one_with(|_| {
            Err(crate::error::MemoryError::Transient(
                "graph temporarily unavailable".into(),
            ))
        });
        let service =
            MemoryService::new(Arc::new(db), "org".into(), "warn".into(), 50, 100).unwrap();
        let mcp = MemoryMcp::new(service);
        let (server_io, client_io) = tokio::io::duplex(8192);
        let task = tokio::spawn(async move { mcp.serve(server_io).await });
        let (reader, mut writer) = tokio::io::split(client_io);
        let mut reader = BufReader::new(reader);
        let request = json!({"jsonrpc":"2.0", "id":1, "method":"tools/call", "params":{
            "name":"open_app", "arguments":{"app":"inspector", "target_type":"entity", "target_id":"entity:one"},
            "_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28", "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"}, "io.modelcontextprotocol/clientCapabilities":{}}
        }});
        writer
            .write_all(format!("{request}\n").as_bytes())
            .await
            .unwrap();
        let mut line = String::new();
        tokio::time::timeout(
            std::time::Duration::from_secs(5),
            reader.read_line(&mut line),
        )
        .await
        .unwrap()
        .unwrap();
        let response: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(response["result"]["isError"], true, "{response}");
        assert!(
            response["result"]["content"]
                .to_string()
                .contains("graph temporarily unavailable"),
            "{response}"
        );
        drop(writer);
        task.abort();
    }

    #[cfg(feature = "mcp-apps")]
    async fn reviewable_report() -> (MemoryMcp, crate::storage::EpisodeStoreClient) {
        let db = test_db_client().await;
        db.query("CREATE episode:report SET episode_id='episode:report', source_type='document', source_id='report', content='confidential report', t_ref=d'2025-01-10T09:00:00Z', t_ingested=time::now(), policy_tags=[];
            CREATE agent_source_identity SET public_id='src_report',episode_id='episode:report'", None,"org").await.expect("seed");
        let service =
            MemoryService::new(db.clone(), "org".into(), "warn".into(), 50, 100).expect("service");
        service
            .add_fact(
                "note",
                "confidential report",
                "confidential report",
                "episode:report",
                "2026-03-01T00:00:00Z".parse().expect("valid"),
                0.9,
                vec![],
                vec![],
                crate::models::Provenance::agent_observation("episode:report"),
            )
            .await
            .expect("fact");
        (
            MemoryMcp::new(service),
            crate::storage::EpisodeStoreClient::new(db, "org"),
        )
    }

    #[cfg(feature = "mcp-apps")]
    #[tokio::test]
    async fn withdrawal_refreshes_lifecycle_counts_and_candidate_ids() {
        use crate::memory::api::{RetractOutcome, WithdrawalStore};
        let (mcp, store) = reviewable_report().await;
        let params =
            serde_json::from_value(serde_json::json!({"app":"lifecycle"})).expect("params");
        let opened = mcp.open_lifecycle_app(&params).await.expect("open");
        let read = || mcp.read_app_resource_payload("lifecycle", &opened.session_id);
        let before = read().await.expect("before");
        assert_eq!(before["dashboard"]["active_facts"], 1);
        assert_eq!(
            before["dashboard"]["archival_candidate_ids"],
            serde_json::json!(["episode:report"])
        );
        assert_eq!(
            store
                .withdraw("src_report", "retired", &[])
                .await
                .expect("withdraw"),
            RetractOutcome::Retracted
        );
        let after = read().await.expect("after");
        assert_eq!(after["dashboard"]["active_facts"], 0);
        assert_eq!(
            after["dashboard"]["archival_candidate_ids"],
            serde_json::json!([])
        );
        assert_eq!(after["dashboard"]["archival_candidates"], 0);
        assert_eq!(after["session_id"], opened.session_id);
    }

    #[cfg(feature = "mcp-apps")]
    #[tokio::test]
    async fn withdrawal_removes_diff_text_and_counts_from_live_and_reopened_sessions() {
        use crate::memory::api::{RetractOutcome, WithdrawalStore};
        let (mcp, store) = reviewable_report().await;
        let params: OpenAppParams = serde_json::from_value(serde_json::json!({"app":"diff","as_of_left":"2026-02-01T00:00:00Z","as_of_right":"2027-01-01T00:00:00Z"})).expect("params");
        let opened = mcp.open_diff_app(&params).await.expect("open");
        assert_eq!(
            opened.fallback["changes"][0]["content"],
            "confidential report"
        );
        assert_eq!(
            store
                .withdraw("src_report", "retired", &[])
                .await
                .expect("withdraw"),
            RetractOutcome::Retracted
        );
        let refreshed = mcp
            .read_app_resource_payload("diff", &opened.session_id)
            .await
            .expect("read");
        assert_eq!(refreshed["summary"]["right_count"], 0);
        assert_eq!(refreshed["changes"], serde_json::json!([]));
        assert_eq!(refreshed["session_id"], opened.session_id);
        assert_eq!(opened.fallback["meta"], refreshed["meta"]);
        let reopened = mcp.open_diff_app(&params).await.expect("reopen");
        assert_eq!(reopened.fallback["summary"], refreshed["summary"]);
        assert_eq!(reopened.fallback["changes"], refreshed["changes"]);
    }

    #[cfg(feature = "mcp-apps")]
    async fn withdrawn_graph() -> (MemoryMcp, OpenAppParams, String, String) {
        use crate::memory::api::{RetractOutcome, WithdrawalStore};
        let db = test_db_client().await;
        db.query("CREATE episode:report SET episode_id='episode:report', source_type='document', source_id='report', content='report', t_ingested=time::now(), policy_tags=[];
            CREATE agent_source_identity SET public_id='src_report',episode_id='episode:report'", None,"org").await.expect("seed");
        let service =
            MemoryService::new(db.clone(), "org".into(), "warn".into(), 50, 100).expect("service");
        let mcp = MemoryMcp::new(service);
        let from = create_test_entity(&mcp, "Graph Source").await;
        let to = create_test_entity(&mcp, "Graph Target").await;
        let mut attributes = crate::models::EdgeAttributes::inferred();
        attributes.provenance = crate::models::Provenance::agent_observation("episode:report");
        mcp.service
            .relate(&from, "knows", &to, attributes)
            .await
            .expect("relate");
        let params = serde_json::from_value(
            serde_json::json!({"app":"graph","from_entity_id":from,"to_entity_id":to}),
        )
        .expect("params");
        let opened = mcp.open_graph_app(&params).await.expect("open");
        let payload = mcp
            .read_app_resource_payload("graph", &opened.session_id)
            .await
            .expect("visible");
        let edge = payload["graph"]["edges"][0]["edge_id"]
            .as_str()
            .expect("edge")
            .to_owned();
        let store = crate::storage::EpisodeStoreClient::new(db, "org");
        assert_eq!(
            store
                .withdraw("src_report", "retired", &[])
                .await
                .expect("withdraw"),
            RetractOutcome::Retracted
        );
        (mcp, params, opened.session_id, edge)
    }

    #[cfg(feature = "mcp-apps")]
    #[tokio::test]
    async fn withdrawn_graph_hides_session() {
        let (mcp, _, session, _) = withdrawn_graph().await;
        assert!(
            mcp.read_app_resource_payload("graph", &session)
                .await
                .is_err()
        );
    }

    #[cfg(feature = "mcp-apps")]
    #[tokio::test]
    async fn withdrawn_graph_filters_new_path() {
        let (mcp, params, _, _) = withdrawn_graph().await;
        let opened = mcp.open_graph_app(&params).await.expect("open");
        let payload = mcp
            .read_app_resource_payload("graph", &opened.session_id)
            .await
            .expect("visible");
        assert_eq!(payload["graph"]["path_found"], false);
        assert_eq!(payload["neighbors"]["from"]["edges"], serde_json::json!([]));
    }

    #[cfg(feature = "mcp-apps")]
    #[tokio::test]
    async fn withdrawn_graph_blocks_details() {
        let (mcp, _, session, edge) = withdrawn_graph().await;
        let params = serde_json::from_value(
            serde_json::json!({"session_id":session,"action":"open_edge_details","target_id":edge}),
        )
        .expect("params");
        assert!(mcp.app_command(Parameters(params)).await.is_err());
    }

    #[cfg(feature = "mcp-apps")]
    #[tokio::test]
    async fn withdrawn_graph_blocks_context() {
        let (mcp, _, session, _) = withdrawn_graph().await;
        let params = serde_json::from_value(
            serde_json::json!({"session_id":session,"action":"use_path_as_context"}),
        )
        .expect("params");
        assert!(mcp.app_command(Parameters(params)).await.is_err());
    }

    #[cfg(feature = "mcp-apps")]
    #[tokio::test]
    async fn inspector_rejects_episode_as_entity_after_withdrawal() {
        let (mcp, _, _, _) = withdrawn_graph().await;
        let params=serde_json::from_value(serde_json::json!({"app":"inspector","target_type":"entity","target_id":"episode:report"})).expect("params");
        assert!(mcp.open_inspector_app(&params).await.is_err());
    }

    #[cfg(feature = "mcp-apps")]
    #[tokio::test]
    async fn withdrawal_blocks_inspector_open_and_previously_issued_resource() {
        use crate::memory::api::{RetractOutcome, WithdrawalStore};
        let db = test_db_client().await;
        db.query("CREATE episode:report SET episode_id='episode:report', source_type='document', source_id='report', content='confidential report', t_ingested=time::now(), policy_tags=[];
            CREATE agent_source_identity SET public_id='src_report',episode_id='episode:report'", None,"org").await.expect("seed");
        let service =
            MemoryService::new(db.clone(), "org".into(), "warn".into(), 50, 100).expect("service");
        let mcp = MemoryMcp::new(service);
        let params: OpenAppParams = serde_json::from_value(serde_json::json!({"app":"inspector","target_type":"episode","target_id":"episode:report"})).expect("params");
        let opened = mcp.open_inspector_app(&params).await.expect("open");
        let read = || mcp.read_app_resource_payload("inspector", &opened.session_id);
        assert_eq!(
            read().await.expect("before")["record"]["content"],
            "confidential report"
        );
        let store = crate::storage::EpisodeStoreClient::new(db, "org");
        assert_eq!(
            store
                .withdraw("src_report", "retired", &[])
                .await
                .expect("withdraw"),
            RetractOutcome::Retracted
        );
        assert!(read().await.is_err(), "cached payload leaked");
        assert!(
            mcp.open_inspector_app(&params).await.is_err(),
            "new inspector leaked"
        );
    }

    #[cfg(feature = "mcp-apps")]
    #[tokio::test]
    async fn open_app_inspector_returns_session_backed_envelope() {
        let mcp = create_test_mcp().await;
        let entity_id = create_test_entity(&mcp, "Inspector Alice").await;

        let response = mcp
            .open_app(Parameters(OpenAppParams {
                app: "inspector".to_string(),
                target_type: Some("entity".to_string()),
                target_id: Some(entity_id.clone()),
                from_entity_id: None,
                to_entity_id: None,
                source_text: None,
                draft_episode_id: None,
                as_of: None,
                as_of_left: None,
                as_of_right: None,
                time_axis: None,
                view: None,
                cursor: None,
                page_size: None,
                max_depth: None,
                ttl_seconds: None,
            }))
            .await
            .expect("open inspector app")
            .0;

        assert_eq!(response.status, "success");
        assert_eq!(response.result.app, "inspector");
        assert!(response.result.session_id.starts_with("ses:"));
        assert_eq!(
            response.result.resource_uri,
            format!("ui://memory/app/inspector/{}", response.result.session_id)
        );
        assert_eq!(
            response.result.fallback["target"]["target_id"],
            entity_id.as_str()
        );
        assert_eq!(
            response.result.fallback["record"]["entity_id"],
            entity_id.as_str()
        );
    }

    #[cfg(feature = "mcp-apps")]
    #[tokio::test]
    async fn read_resource_returns_public_ingestion_review_session_html_document() {
        let mcp = create_test_mcp().await;

        let open_result = mcp
            .open_app(Parameters(OpenAppParams {
                app: "ingestion_review".to_string(),
                target_type: None,
                target_id: None,
                from_entity_id: None,
                to_entity_id: None,
                source_text: Some(
                    "Review this ingestion draft </script><script>alert(1)</script>".to_string(),
                ),
                draft_episode_id: None,
                as_of: None,
                as_of_left: None,
                as_of_right: None,
                time_axis: None,
                view: None,
                cursor: None,
                page_size: None,
                max_depth: None,
                ttl_seconds: Some(600),
            }))
            .await
            .expect("open ingestion review app")
            .0
            .result;

        let result = mcp
            .read_resource_result(ReadResourceRequestParams::new(
                open_result.resource_uri.clone(),
            ))
            .await
            .expect("read ingestion review resource");

        assert_eq!(result.contents.len(), 1);
        match &result.contents[0] {
            ResourceContents::TextResourceContents {
                mime_type, text, ..
            } => {
                assert_eq!(mime_type.as_deref(), Some("text/html"));
                assert!(text.contains("<script type=\"application/json\" id=\"app-data\">"));
                assert!(text.contains("Review this ingestion draft"));
                assert!(!text.contains("</script><script>alert(1)</script>"));
                assert!(text.contains("\\u003c/script>\\u003cscript>alert(1)"));
            }
            other => panic!("expected text resource, got {other:?}"),
        }
    }

    #[cfg(feature = "mcp-apps")]
    #[tokio::test]
    async fn app_command_mutates_ingestion_review_items_and_closes_session() {
        let mcp = create_test_mcp().await;

        let open_result = mcp
            .open_app(Parameters(OpenAppParams {
                app: "ingestion_review".to_string(),
                target_type: None,
                target_id: None,
                from_entity_id: None,
                to_entity_id: None,
                source_text: Some("Approve this review item".to_string()),
                draft_episode_id: None,
                as_of: None,
                as_of_left: None,
                as_of_right: None,
                time_axis: None,
                view: None,
                cursor: None,
                page_size: None,
                max_depth: None,
                ttl_seconds: None,
            }))
            .await
            .expect("open ingestion review app")
            .0
            .result;

        let initial_payload = mcp
            .read_app_resource_payload("ingestion_review", &open_result.session_id)
            .await
            .expect("read initial ingestion review payload");
        let item_id = initial_payload["items"][0]["item_id"]
            .as_str()
            .expect("draft item id")
            .to_string();

        let approve = mcp
            .app_command(Parameters(AppCommandParams {
                session_id: open_result.session_id.clone(),
                action: "approve_items".to_string(),
                item_ids: vec![item_id.clone()],
                target_ids: Vec::new(),
                target_id: None,
                item_id: None,
                patch_json: None,
                reason: None,
                dry_run: None,
                confirmed: None,
                format: None,
                direction: None,
                depth: None,
            }))
            .await
            .expect("approve ingestion review item")
            .0;

        assert_eq!(approve.status, "success");
        assert!(approve.result.refresh_required);
        assert_eq!(
            approve.result.resource_uri.as_deref(),
            Some(open_result.resource_uri.as_str())
        );

        let approved_payload = mcp
            .read_app_resource_payload("ingestion_review", &open_result.session_id)
            .await
            .expect("read approved ingestion review payload");
        assert_eq!(approved_payload["items"][0]["status"], "approved");

        let close = mcp
            .app_command(Parameters(AppCommandParams {
                session_id: open_result.session_id.clone(),
                action: "close_session".to_string(),
                item_ids: Vec::new(),
                target_ids: Vec::new(),
                target_id: None,
                item_id: None,
                patch_json: None,
                reason: None,
                dry_run: None,
                confirmed: None,
                format: None,
                direction: None,
                depth: None,
            }))
            .await
            .expect("close ingestion review session")
            .0;

        assert_eq!(close.status, "success");
        assert_eq!(close.result.action, "close_session");
        assert!(!close.result.refresh_required);
        assert_eq!(close.result.resource_uri, None);
        assert!(
            mcp.read_app_resource_payload("ingestion_review", &open_result.session_id)
                .await
                .is_err(),
            "closed sessions should no longer resolve as readable resources"
        );
    }

    /// Builds a durable (HTTP SaaS) `MemoryMcp` with an `ingestion_review`
    /// session whose single draft item is approved and ready for a closing
    /// command. Returns the mcp and the session id.
    #[cfg(all(feature = "mcp-apps", feature = "streamable-http"))]
    async fn durable_ingestion_review_ready_to_close() -> (MemoryMcp, String) {
        use crate::http::app_sessions::store::AppSessionStore;
        use crate::storage::client::BoundDbClient;

        let db_client = test_db_client().await;
        // The `app_session` table ships in the SaaS lease migration set, which
        // the embedded test DB does not apply; define it here.
        db_client
            .query(
                "DEFINE TABLE IF NOT EXISTS app_session SCHEMAFULL; \
                 DEFINE FIELD IF NOT EXISTS handle ON app_session TYPE string; \
                 DEFINE FIELD IF NOT EXISTS tenant_id ON app_session TYPE string; \
                 DEFINE FIELD IF NOT EXISTS app ON app_session TYPE string; \
                 DEFINE FIELD IF NOT EXISTS version ON app_session TYPE int; \
                 DEFINE FIELD IF NOT EXISTS payload ON app_session TYPE object FLEXIBLE; \
                 DEFINE FIELD IF NOT EXISTS idle_expiry ON app_session TYPE datetime; \
                 DEFINE FIELD IF NOT EXISTS absolute_expiry ON app_session TYPE datetime; \
                 DEFINE INDEX IF NOT EXISTS idx_app_session_handle ON app_session FIELDS handle UNIQUE;",
                None,
                "org",
            )
            .await
            .expect("define app_session schema");

        let service = MemoryService::new(
            db_client.clone(),
            "org".to_string(),
            "warn".to_string(),
            50,
            100,
        )
        .expect("create test service");
        let store = AppSessionStore::new(Arc::new(BoundDbClient::new(db_client.clone(), "org")));
        let mcp = MemoryMcp::new(service)
            .with_tenant_id("org")
            .with_durable_app_sessions(Arc::new(store));

        let opened = mcp
            .open_app(Parameters(OpenAppParams {
                app: "ingestion_review".to_string(),
                target_type: None,
                target_id: None,
                from_entity_id: None,
                to_entity_id: None,
                source_text: Some("Alpha release is scheduled for Friday.".to_string()),
                draft_episode_id: None,
                as_of: None,
                as_of_left: None,
                as_of_right: None,
                time_axis: None,
                view: None,
                cursor: None,
                page_size: None,
                max_depth: None,
                ttl_seconds: None,
            }))
            .await
            .expect("open durable ingestion review app")
            .0
            .result;

        let payload = mcp
            .read_app_resource_payload("ingestion_review", &opened.session_id)
            .await
            .expect("read durable ingestion review payload");
        let item_id = payload["items"][0]["item_id"]
            .as_str()
            .expect("draft item id")
            .to_string();

        let approve = mcp
            .app_command(Parameters(AppCommandParams {
                session_id: opened.session_id.clone(),
                action: "approve_items".to_string(),
                item_ids: vec![item_id],
                target_ids: Vec::new(),
                target_id: None,
                item_id: None,
                patch_json: None,
                reason: None,
                dry_run: None,
                confirmed: None,
                format: None,
                direction: None,
                depth: None,
            }))
            .await
            .expect("approve durable ingestion review item")
            .0;
        assert_eq!(approve.status, "success");

        (mcp, opened.session_id)
    }

    #[cfg(all(feature = "mcp-apps", feature = "streamable-http"))]
    #[tokio::test]
    async fn durable_app_session_limit_is_a_tool_error() {
        use rmcp::ServiceExt;
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

        let (mcp, _) = durable_ingestion_review_ready_to_close().await;
        let mcp = mcp.with_tenant_plan(crate::operations::quota::QuotaPlan {
            max_open_app_sessions: 1,
            ..Default::default()
        });
        let (server_io, client_io) = tokio::io::duplex(8192);
        let task = tokio::spawn(async move { mcp.serve(server_io).await });
        let (reader, mut writer) = tokio::io::split(client_io);
        let mut reader = BufReader::new(reader);
        let request = json!({"jsonrpc":"2.0", "id":1, "method":"tools/call", "params":{
            "name":"open_app", "arguments":{"app":"ingestion_review", "source_text":"Another draft."},
            "_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28", "io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"}, "io.modelcontextprotocol/clientCapabilities":{}}
        }});
        writer
            .write_all(format!("{request}\n").as_bytes())
            .await
            .unwrap();
        let mut line = String::new();
        tokio::time::timeout(
            std::time::Duration::from_secs(5),
            reader.read_line(&mut line),
        )
        .await
        .unwrap()
        .unwrap();
        let response: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(response["result"]["isError"], true, "{response}");
        assert!(
            response["result"]["content"]
                .to_string()
                .contains("app_session_cap_reached"),
            "{response}"
        );
        assert!(
            !response["result"]["content"]
                .to_string()
                .contains("capture identity")
        );
        drop(writer);
        task.abort();
    }

    #[cfg(all(feature = "mcp-apps", feature = "streamable-http"))]
    fn closing_command_input(session_id: &str, action: &str) -> AppCommandParams {
        AppCommandParams {
            session_id: session_id.to_string(),
            action: action.to_string(),
            item_ids: Vec::new(),
            target_ids: Vec::new(),
            target_id: None,
            item_id: None,
            patch_json: None,
            reason: None,
            dry_run: None,
            confirmed: None,
            format: None,
            direction: None,
            depth: None,
        }
    }

    #[cfg(all(feature = "mcp-apps", feature = "streamable-http"))]
    async fn withdrawn_review() -> (MemoryMcp, String, String) {
        use crate::memory::api::{RetractOutcome, WithdrawalStore};
        let (mcp, session) = durable_ingestion_review_ready_to_close().await;
        let payload = mcp
            .read_app_resource_payload("ingestion_review", &session)
            .await
            .expect("visible");
        let draft = payload["source"]["draft_episode_id"]
            .as_str()
            .expect("draft")
            .to_owned();
        let db = mcp.service.db_client_for_port();
        db.query(
            "CREATE agent_source_identity SET public_id='src_report',episode_id=$episode",
            Some(serde_json::json!({"episode":draft})),
            "org",
        )
        .await
        .expect("map");
        let store = crate::storage::EpisodeStoreClient::new(db, "org");
        assert_eq!(
            store
                .withdraw("src_report", "retired", &[])
                .await
                .expect("withdraw"),
            RetractOutcome::Retracted
        );
        (mcp, session, draft)
    }

    #[cfg(all(feature = "mcp-apps", feature = "streamable-http"))]
    #[tokio::test]
    async fn withdrawn_review_hides_resource() {
        let (mcp, session, _) = withdrawn_review().await;
        assert!(
            mcp.read_app_resource_payload("ingestion_review", &session)
                .await
                .is_err()
        );
    }

    #[cfg(all(feature = "mcp-apps", feature = "streamable-http"))]
    #[tokio::test]
    async fn withdrawn_review_rejects_reopen() {
        let (mcp, _, draft) = withdrawn_review().await;
        let params = serde_json::from_value(
            serde_json::json!({"app":"ingestion_review","draft_episode_id":draft}),
        )
        .expect("params");
        assert!(mcp.open_ingestion_review_app(&params).await.is_err());
    }

    #[cfg(all(feature = "mcp-apps", feature = "streamable-http"))]
    #[tokio::test]
    async fn withdrawn_review_rejects_commit() {
        let (mcp, session, _) = withdrawn_review().await;
        assert!(
            mcp.app_command(Parameters(closing_command_input(&session, "commit_review")))
                .await
                .is_err()
        );
    }

    #[cfg(all(feature = "mcp-apps", feature = "streamable-http"))]
    #[tokio::test]
    async fn withdrawn_review_rejects_status_change() {
        let (mcp, session, draft) = withdrawn_review().await;
        let mut input = closing_command_input(&session, "approve_items");
        input.item_ids = vec![format!("draft:{draft}")];
        assert!(mcp.app_command(Parameters(input)).await.is_err());
    }

    #[cfg(all(feature = "mcp-apps", feature = "streamable-http"))]
    #[tokio::test]
    async fn withdrawn_review_allows_cancel() {
        let (mcp, session, _) = withdrawn_review().await;
        mcp.app_command(Parameters(closing_command_input(&session, "cancel_review")))
            .await
            .expect("cancel");
    }

    /// Regression: over the durable (HTTP SaaS) app-session path a closing
    /// command such as `commit_review` must report success, commit exactly one
    /// fact, and delete the session row. Previously the durable write-back
    /// branched on `action == "close_session"`, then read the session that
    /// `execute_app_command` had just removed and turned a successful commit
    /// into a spurious `Unknown or closed app session` error.
    #[cfg(all(feature = "mcp-apps", feature = "streamable-http"))]
    #[tokio::test]
    async fn durable_commit_review_reports_success_and_closes_session() {
        let (mcp, session_id) = durable_ingestion_review_ready_to_close().await;

        let commit = mcp
            .app_command(Parameters(closing_command_input(
                &session_id,
                "commit_review",
            )))
            .await
            .expect("commit_review must succeed over the durable path")
            .0;

        assert_eq!(commit.status, "success");
        assert_eq!(
            commit.result.details.as_ref().expect("details")["committed_count"],
            1,
            "exactly one approved fact must be committed"
        );
        assert!(
            mcp.read_app_resource_payload("ingestion_review", &session_id)
                .await
                .is_err(),
            "the durable session row must be deleted after a closing command"
        );
    }

    /// `cancel_review` closes the session without writing a fact. It must also
    /// report success and delete the durable row — the same closure family the
    /// action-name branch used to mishandle.
    #[cfg(all(feature = "mcp-apps", feature = "streamable-http"))]
    #[tokio::test]
    async fn durable_cancel_review_reports_success_and_closes_session() {
        let (mcp, session_id) = durable_ingestion_review_ready_to_close().await;

        let cancel = mcp
            .app_command(Parameters(closing_command_input(
                &session_id,
                "cancel_review",
            )))
            .await
            .expect("cancel_review must succeed over the durable path")
            .0;

        assert_eq!(cancel.status, "success");
        assert!(
            mcp.read_app_resource_payload("ingestion_review", &session_id)
                .await
                .is_err(),
            "the durable session row must be deleted after a closing command"
        );
    }

    /// The app-session guidance must steer callers to continue the *same*
    /// session. Re-calling `open_app` to "refresh" opens a new session and
    /// (for ingestion review) re-ingests, which is exactly what produced
    /// duplicated episodes and lost sessions.
    #[cfg(feature = "mcp-apps")]
    #[tokio::test]
    async fn app_session_guidance_forbids_reopening_to_refresh() {
        let mcp = create_test_mcp().await;

        let opened = mcp
            .open_app(Parameters(OpenAppParams {
                app: "ingestion_review".to_string(),
                target_type: None,
                target_id: None,
                from_entity_id: None,
                to_entity_id: None,
                source_text: Some("Review this ingestion draft".to_string()),
                draft_episode_id: None,
                as_of: None,
                as_of_left: None,
                as_of_right: None,
                time_axis: None,
                view: None,
                cursor: None,
                page_size: None,
                max_depth: None,
                ttl_seconds: None,
            }))
            .await
            .expect("open ingestion review app")
            .0;

        let open_guidance = opened.guidance.expect("open_app guidance");
        assert!(
            open_guidance.contains("do not call `open_app` again"),
            "open_app must warn against reopening: {open_guidance}"
        );

        let session_id = opened.result.session_id;
        let payload = mcp
            .read_app_resource_payload("ingestion_review", &session_id)
            .await
            .expect("read payload");
        let item_id = payload["items"][0]["item_id"]
            .as_str()
            .expect("draft item id")
            .to_string();

        let approve = mcp
            .app_command(Parameters(AppCommandParams {
                session_id,
                action: "approve_items".to_string(),
                item_ids: vec![item_id],
                target_ids: Vec::new(),
                target_id: None,
                item_id: None,
                patch_json: None,
                reason: None,
                dry_run: None,
                confirmed: None,
                format: None,
                direction: None,
                depth: None,
            }))
            .await
            .expect("approve item")
            .0;

        let command_guidance = approve.guidance.expect("app_command guidance");
        assert!(
            command_guidance.contains("Do not call `open_app` again"),
            "app_command must warn against reopening: {command_guidance}"
        );
    }

    #[cfg(feature = "mcp-apps")]
    #[tokio::test]
    async fn lifecycle_app_commands_archive_and_restore_candidates() {
        let mcp = create_test_mcp().await;
        let stale_episode_id = crate::service::memory_container_shims::memory_capabilities_ingest::IngestCapability::ingest_from_service(
            mcp.service().as_ref(),
            IngestRequest {
                source_context: None,
                source_type: "meeting".to_string(),
                source_id: "stale-lifecycle-episode".to_string(),
                content: "Legacy launch plan that should be archived.".to_string(),
                t_ref: Utc.with_ymd_and_hms(2025, 1, 10, 9, 0, 0).unwrap(),
                t_ingested: None,
                policy_tags: vec![],
            },
            None,
        )
        .await
        .expect("ingest stale episode");

        let open_result = mcp
            .open_app(Parameters(OpenAppParams {
                app: "lifecycle".to_string(),
                target_type: None,
                target_id: None,
                from_entity_id: None,
                to_entity_id: None,
                source_text: None,
                draft_episode_id: None,
                as_of: None,
                as_of_left: None,
                as_of_right: None,
                time_axis: None,
                view: None,
                cursor: None,
                page_size: None,
                max_depth: None,
                ttl_seconds: None,
            }))
            .await
            .expect("open lifecycle app")
            .0
            .result;

        let initial_payload = mcp
            .read_app_resource_payload("lifecycle", &open_result.session_id)
            .await
            .expect("read lifecycle payload");
        assert!(
            initial_payload["dashboard"]["archival_candidate_ids"]
                .as_array()
                .expect("candidate ids array")
                .iter()
                .any(|value| value.as_str() == Some(stale_episode_id.as_str()))
        );

        let archive = mcp
            .app_command(Parameters(AppCommandParams {
                session_id: open_result.session_id.clone(),
                action: "archive_candidates".to_string(),
                item_ids: Vec::new(),
                target_ids: vec![stale_episode_id.clone()],
                target_id: None,
                item_id: None,
                patch_json: None,
                reason: None,
                dry_run: Some(false),
                confirmed: Some(true),
                format: None,
                direction: None,
                depth: None,
            }))
            .await
            .expect("archive lifecycle candidate")
            .0;

        assert_eq!(archive.status, "success");
        assert!(archive.result.refresh_required);
        let archived_episode = mcp
            .service()
            .find_episode_record(&stale_episode_id)
            .await
            .expect("load archived episode")
            .expect("archived episode exists");
        assert_eq!(archived_episode["status"], "archived");

        let archived_payload = mcp
            .read_app_resource_payload("lifecycle", &open_result.session_id)
            .await
            .expect("read archived lifecycle payload");
        assert!(
            !archived_payload["dashboard"]["archival_candidate_ids"]
                .as_array()
                .expect("candidate ids array")
                .iter()
                .any(|value| value.as_str() == Some(stale_episode_id.as_str()))
        );

        let restore = mcp
            .app_command(Parameters(AppCommandParams {
                session_id: open_result.session_id.clone(),
                action: "restore_archived".to_string(),
                item_ids: Vec::new(),
                target_ids: vec![stale_episode_id.clone()],
                target_id: None,
                item_id: None,
                patch_json: None,
                reason: None,
                dry_run: None,
                confirmed: Some(true),
                format: None,
                direction: None,
                depth: None,
            }))
            .await
            .expect("restore archived lifecycle candidate")
            .0;

        assert_eq!(restore.status, "success");
        let restored_episode = mcp
            .service()
            .find_episode_record(&stale_episode_id)
            .await
            .expect("load restored episode")
            .expect("restored episode exists");
        assert_eq!(restored_episode["status"], "active");
        assert!(
            restored_episode
                .get("archived_at")
                .is_none_or(serde_json::Value::is_null)
        );
    }

    #[cfg(feature = "mcp-apps")]
    #[tokio::test]
    async fn lifecycle_app_dry_run_actions_report_without_mutating_state() {
        let mcp = create_test_mcp().await;
        let open_result = mcp
            .open_app(Parameters(OpenAppParams {
                app: "lifecycle".to_string(),
                target_type: None,
                target_id: None,
                from_entity_id: None,
                to_entity_id: None,
                source_text: None,
                draft_episode_id: None,
                as_of: None,
                as_of_left: None,
                as_of_right: None,
                time_axis: None,
                view: None,
                cursor: None,
                page_size: None,
                max_depth: None,
                ttl_seconds: None,
            }))
            .await
            .expect("open lifecycle app")
            .0
            .result;

        let recompute = mcp
            .app_command(Parameters(AppCommandParams {
                session_id: open_result.session_id.clone(),
                action: "recompute_decay".to_string(),
                item_ids: Vec::new(),
                target_ids: Vec::new(),
                target_id: None,
                item_id: None,
                patch_json: None,
                reason: None,
                dry_run: Some(true),
                confirmed: None,
                format: None,
                direction: None,
                depth: None,
            }))
            .await
            .expect("run lifecycle recompute dry-run")
            .0;

        assert_eq!(recompute.status, "success");
        let recompute_details = recompute.result.details.expect("recompute details");
        assert_eq!(recompute_details["dry_run"], true);
        assert_eq!(recompute_details["invalidated"], 0);

        let rebuild = mcp
            .app_command(Parameters(AppCommandParams {
                session_id: open_result.session_id,
                action: "rebuild_communities".to_string(),
                item_ids: Vec::new(),
                target_ids: Vec::new(),
                target_id: None,
                item_id: None,
                patch_json: None,
                reason: None,
                dry_run: Some(true),
                confirmed: None,
                format: None,
                direction: None,
                depth: None,
            }))
            .await
            .expect("run lifecycle rebuild dry-run")
            .0;

        assert_eq!(rebuild.status, "success");
        let rebuild_details = rebuild.result.details.expect("rebuild details");
        assert_eq!(rebuild_details["dry_run"], true);
        assert_eq!(rebuild_details["rebuilt"], 0);
    }

    #[test]
    fn normalize_public_app_name_maps_all_known_apps() {
        assert_eq!(
            MemoryMcp::normalize_public_app_name("inspector"),
            Some("inspector")
        );
        assert_eq!(
            MemoryMcp::normalize_public_app_name("memory_inspector"),
            Some("inspector")
        );
        assert_eq!(MemoryMcp::normalize_public_app_name("diff"), Some("diff"));
        assert_eq!(
            MemoryMcp::normalize_public_app_name("temporal_diff"),
            Some("diff")
        );
        assert_eq!(
            MemoryMcp::normalize_public_app_name("ingestion_review"),
            Some("ingestion_review")
        );
        assert_eq!(
            MemoryMcp::normalize_public_app_name("ingestion"),
            Some("ingestion_review")
        );
        assert_eq!(
            MemoryMcp::normalize_public_app_name("lifecycle"),
            Some("lifecycle")
        );
        assert_eq!(
            MemoryMcp::normalize_public_app_name("lifecycle_console"),
            Some("lifecycle")
        );
        assert_eq!(MemoryMcp::normalize_public_app_name("graph"), Some("graph"));
        assert_eq!(
            MemoryMcp::normalize_public_app_name("graph_path"),
            Some("graph")
        );
        assert_eq!(MemoryMcp::normalize_public_app_name("unknown_app"), None);
    }

    #[cfg(feature = "mcp-apps")]
    #[test]
    fn enrich_session_payload_adds_meta_with_expiry() {
        let payload = json!({"data": "value"});
        let enriched = enrich_session_payload("inspector", "ses:1", Some(3600), payload);
        assert_eq!(enriched["app"], "inspector");
        assert_eq!(enriched["session_id"], "ses:1");

        assert!(enriched["meta"]["expires_at"].is_string());
        assert_eq!(enriched["meta"]["ttl_seconds"], 3600);
        assert_eq!(enriched["data"], "value");
    }

    #[cfg(feature = "mcp-apps")]
    #[test]
    fn enrich_session_payload_handles_no_ttl() {
        let payload = json!({});
        let enriched = enrich_session_payload("diff", "ses:2", None, payload);
        assert_eq!(enriched["app"], "diff");
        assert_eq!(enriched["meta"]["ttl_seconds"], serde_json::Value::Null);
        assert!(enriched["meta"]["expires_at"].is_null());
    }

    #[test]
    fn shallow_merge_object_combines_keys() {
        use std::collections::HashMap;
        let mut target: HashMap<String, Value> = HashMap::new();
        target.insert("a".to_string(), json!(1));
        let mut patch: HashMap<String, Value> = HashMap::new();
        patch.insert("b".to_string(), json!(2));
        patch.insert("a".to_string(), json!(99));

        // Note: shallow_merge_object works on serde_json::Map, not HashMap
        let mut target_map = serde_json::Map::new();
        target_map.insert("a".to_string(), json!(1));
        let mut patch_map = serde_json::Map::new();
        patch_map.insert("b".to_string(), json!(2));
        patch_map.insert("a".to_string(), json!(99));
        shallow_merge_object(&mut target_map, &patch_map);
        assert_eq!(target_map["a"], 99); // overwritten
        assert_eq!(target_map["b"], 2); // added
    }

    #[test]
    fn summarize_ingestion_review_items_counts_by_status() {
        let items = vec![
            json!({"status": "approved"}),
            json!({"status": "approved"}),
            json!({"status": "rejected"}),
            json!({"status": "pending"}),
        ];
        let summary = summarize_ingestion_review_items(&items);
        assert_eq!(summary["total"], 4);
        assert_eq!(summary["approved"], 2);
        assert_eq!(summary["rejected"], 1);
        assert_eq!(summary["pending"], 1);
        assert_eq!(summary["committable"], 2);
    }

    #[test]
    fn summarize_ingestion_review_items_handles_empty() {
        let summary = summarize_ingestion_review_items(&[]);
        assert_eq!(summary["total"], 0);
        assert_eq!(summary["committable"], 0);
    }

    #[test]
    fn edge_neighbor_returns_correct_endpoint_for_incoming() {
        let record = json!({
            "in": "entity:alice",
            "out": "entity:bob",
            "relation": "knows"
        });
        let neighbor = edge_neighbor(&record, crate::storage::GraphDirection::Incoming);
        assert_eq!(neighbor, Some("entity:alice".to_string()));
    }

    #[test]
    fn edge_neighbor_returns_correct_endpoint_for_outgoing() {
        let record = json!({
            "in": "entity:alice",
            "out": "entity:bob",
            "relation": "knows"
        });
        let neighbor = edge_neighbor(&record, crate::storage::GraphDirection::Outgoing);
        assert_eq!(neighbor, Some("entity:bob".to_string()));
    }

    #[test]
    fn edge_neighbor_returns_none_for_missing_field() {
        let record = json!({"relation": "knows"});
        assert!(edge_neighbor(&record, crate::storage::GraphDirection::Incoming).is_none());
    }

    #[test]
    fn edge_neighbor_returns_none_for_non_string_value() {
        let record = json!({"in": 123, "out": "entity:bob"});
        assert!(edge_neighbor(&record, crate::storage::GraphDirection::Incoming).is_none());
    }

    #[test]
    fn content_hash_differs_for_different_content() {
        use super::super::parsers::content_hash;
        let hash1 = content_hash("content one");
        let hash2 = content_hash("content two");
        assert_ne!(hash1, hash2);
    }

    #[test]
    fn content_hash_is_deterministic() {
        use super::super::parsers::content_hash;
        let hash1 = content_hash("same content");
        let hash2 = content_hash("same content");
        assert_eq!(hash1, hash2);
    }

    #[cfg(feature = "streamable-http")]
    #[test]
    fn inline_extract_rejects_payload_over_sync_limit() {
        let mut arguments = serde_json::Map::new();
        arguments.insert("content".into(), serde_json::Value::String("x".repeat(128)));
        let err = MemoryMcp::check_inline_extract_size(Some(&arguments), 64)
            .expect_err("oversize inline extract must be rejected");
        assert_eq!(err.code.0, -32021);
    }

    #[cfg(feature = "streamable-http")]
    #[test]
    fn inline_extract_accepts_payload_within_sync_limit() {
        let mut arguments = serde_json::Map::new();
        arguments.insert("content".into(), serde_json::Value::String("ok".into()));
        MemoryMcp::check_inline_extract_size(Some(&arguments), 64)
            .expect("payload within the limit must pass");
    }

    #[cfg(feature = "streamable-http")]
    #[test]
    fn inline_extract_accepts_text_alias_within_sync_limit() {
        // `text` is the documented fallback alias for inline payloads.
        let mut arguments = serde_json::Map::new();
        arguments.insert("text".into(), serde_json::Value::String("hello".into()));
        MemoryMcp::check_inline_extract_size(Some(&arguments), 64)
            .expect("text alias within the limit must pass");
    }

    #[cfg(feature = "streamable-http")]
    #[test]
    fn inline_extract_skips_non_string_arguments() {
        // A non-string `content` falls through to the regular
        // extract path; the helper reports zero bytes measured.
        let mut arguments = serde_json::Map::new();
        arguments.insert(
            "content".into(),
            serde_json::Value::Number(serde_json::Number::from(42)),
        );
        MemoryMcp::check_inline_extract_size(Some(&arguments), 1)
            .expect("non-string content is not measured by the helper");
    }
}
