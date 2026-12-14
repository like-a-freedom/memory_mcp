//! Stream lifetime, filter validation and authorization for durable HTTP subscriptions.
use super::{MemoryMcp, PROTOCOL_VERSION_2026_07_28, supported_mcp_protocol_versions};
use rmcp::{ErrorData, model::ServerConfig};
use std::sync::Arc;
use std::time::{Duration, Instant};

impl MemoryMcp {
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

    pub(super) async fn listen_durable(
        &self,
        context: rmcp::service::SubscriptionContext,
    ) -> Result<(), ErrorData> {
        let deps = SubscriptionStreamDeps::from_memory_mcp(
            self,
            tokio_util::sync::CancellationToken::new(),
        );
        listen_to_subscriptions(deps, context).await
    }
}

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

pub(super) fn accepted_subscription_filter(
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

#[derive(Clone)]
pub(crate) struct SubscriptionMcp {
    deps: SubscriptionStreamDeps,
}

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
