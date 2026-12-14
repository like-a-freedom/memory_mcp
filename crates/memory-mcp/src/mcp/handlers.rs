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

#[cfg(feature = "mcp-apps")]
use crate::logging::LogLevel;
use crate::models::ExtractResult;
#[cfg(test)]
use crate::models::{AssembledContextItem, ExplainItem};
#[cfg(feature = "mcp-apps")]
use crate::service::AppCommandInput;
use crate::service::MemoryService;
#[cfg(feature = "streamable-http")]
use std::time::Duration;
#[cfg(feature = "mcp-apps")]
use std::time::Instant;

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

#[cfg(feature = "streamable-http")]
mod durable_tasks;
#[cfg(feature = "streamable-http")]
mod subscriptions;
#[cfg(feature = "streamable-http")]
use durable_tasks::{durable_task_descriptor, durable_task_fingerprint, enqueue_durable};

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

fn supported_mcp_protocol_versions() -> std::borrow::Cow<'static, [rmcp::model::ProtocolVersion]> {
    std::borrow::Cow::Borrowed(rmcp::model::ProtocolVersion::KNOWN_VERSIONS)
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
            return subscriptions::accepted_subscription_filter(
                true,
                self.tenant_id.as_deref(),
                requested,
            );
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
            return self.listen_durable(context).await;
        }
        context.cancelled().await;
        Ok(())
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

#[cfg(test)]
mod tests;
