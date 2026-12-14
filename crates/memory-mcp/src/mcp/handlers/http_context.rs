//! Runtime policy is shared across requests. Credential-bound state never is.
use super::MemoryMcp;
use crate::http::{
    principal::{AuthenticatedPrincipal, auth::Authenticator},
    tasks::state::TaskStore,
};
use crate::{MemoryError, operations::quota::QuotaPlan, service::MemoryService};
use std::{sync::Arc, time::Duration};
use tokio::sync::Semaphore;

pub(super) struct TenantContext {
    tasks: Arc<dyn TaskStore>,
    pub(super) id: String,
    #[cfg(feature = "mcp-apps")]
    pub(super) max_open_app_sessions: u32,
    pub(super) extraction_semaphore: Arc<Semaphore>,
}

#[derive(Clone, Copy)]
pub(super) struct SubscriptionLimits {
    pub(super) queue_capacity: usize,
    pub(super) auth_recheck: Duration,
}

pub(super) struct RequestAccess {
    principal: AuthenticatedPrincipal,
    authenticator: Arc<Authenticator>,
    pub(super) owner: String,
}

impl RequestAccess {
    pub(super) fn permits(&self, tool: &str) -> bool {
        crate::mcp::access::tool_scope(tool).is_some_and(|scope| self.principal.permits(scope))
    }

    pub(super) async fn is_current(&self) -> bool {
        self.authenticator.is_current(&self.principal).await
    }
}

impl MemoryMcp {
    /// Build one tenant runtime with a shared extraction budget.
    pub fn new_http(
        service: MemoryService,
        id: impl Into<String>,
        plan: QuotaPlan,
        tasks: Arc<dyn TaskStore>,
        operator_catalog: bool,
    ) -> Self {
        let id = id.into();
        let permits = usize::try_from(plan.extraction_concurrency)
            .unwrap_or(Semaphore::MAX_PERMITS)
            .clamp(1, Semaphore::MAX_PERMITS);
        let mut handler = Self::new(service);
        if operator_catalog {
            handler = handler.with_operator_catalog();
        }
        handler.modern_protocol_only = true;
        handler.recall = Arc::new(crate::memory::api::RecallPages::for_tenant(
            handler.service.as_ref().into(),
            &id,
        ));
        handler.tenant = Some(Arc::new(TenantContext {
            id,
            tasks,
            #[cfg(feature = "mcp-apps")]
            max_open_app_sessions: plan.max_open_app_sessions,
            extraction_semaphore: Arc::new(Semaphore::new(permits)),
        }));
        handler
    }

    pub(super) fn tenant_id(&self) -> Option<&str> {
        self.tenant.as_ref().map(|tenant| tenant.id.as_str())
    }

    /// Derive every request-scoped capability from the same credential.
    pub fn for_http_request(
        &self,
        principal: AuthenticatedPrincipal,
        authenticator: Arc<Authenticator>,
        identity_index: &[u8; 32],
    ) -> Result<Self, MemoryError> {
        let tenant = self
            .tenant
            .as_ref()
            .filter(|tenant| self.request.is_none() && tenant.id == principal.account().tenant_id)
            .ok_or_else(|| MemoryError::Auth("Invalid tenant binding".into()))?;
        let owner = principal.memory_actor(identity_index)?;
        let mut handler = self.clone();
        let tasks = crate::bootstrap::integration::durable_tasks::DurableTaskAdapter::new(
            tenant.tasks.clone(),
            owner.clone(),
        );
        let tasks = tasks.for_remember(&principal);
        handler = handler.with_durable_tasks(Arc::new(tasks));
        #[cfg(feature = "mcp-apps")]
        if handler.operator_catalog()
            && let Some(store) = &handler.durable_app_sessions
        {
            handler.durable_app_sessions = Some(Arc::new(store.for_operator(&owner)));
        }
        let access = Arc::new(RequestAccess {
            principal,
            authenticator,
            owner,
        });
        if !handler.operator_catalog() {
            handler.retain_tools(|name| access.permits(name));
        }
        handler.request = Some(access);
        Ok(handler)
    }
}
