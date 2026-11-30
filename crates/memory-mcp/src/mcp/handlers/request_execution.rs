//! Cancellation and ownership of rmcp's detached request-handler futures.

use rmcp::{ErrorData, RoleServer, service::RequestContext};
use tokio_util::sync::CancellationToken;

pub(super) struct RequestExecution {
    cancelled: CancellationToken,
    #[cfg(feature = "streamable-http")]
    work: Option<crate::http::server::RequestWork>,
}

impl RequestExecution {
    pub(super) fn from_context(context: &RequestContext<RoleServer>) -> Self {
        Self {
            cancelled: context.ct.clone(),
            #[cfg(feature = "streamable-http")]
            work: context
                .extensions
                .get::<http::request::Parts>()
                .and_then(|parts| parts.extensions.get::<crate::http::server::RequestWork>())
                .cloned(),
        }
    }

    pub(super) async fn run<T>(
        self,
        operation: impl std::future::Future<Output = Result<T, ErrorData>>,
    ) -> Result<T, ErrorData> {
        let force = async {
            #[cfg(feature = "streamable-http")]
            if let Some(work) = &self.work {
                return work.cancelled().await;
            }
            std::future::pending::<()>().await;
        };
        tokio::select! {
            biased;
            _ = self.cancelled.cancelled() => Err(ErrorData::internal_error("MCP request cancelled", None)),
            _ = force => Err(ErrorData::internal_error("HTTP shutdown deadline exceeded", None)),
            result = operation => result,
        }
    }
}
