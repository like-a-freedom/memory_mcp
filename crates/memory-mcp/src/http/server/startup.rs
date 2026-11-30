//! Listener startup and the process supervisor's bound-address handshake.

use std::io::{self, Write};
use std::net::SocketAddr;

use tokio::net::TcpListener;

/// Bind a listener and publish its address to the supervisor and log sink.
///
/// Pass an unlocked output handle, such as [`std::io::stdout`], so no output
/// lock is held while binding awaits the operating system.
///
/// # Errors
/// Returns binding, local-address lookup, or handshake-writing errors.
pub async fn bind_and_report(bind: SocketAddr, output: impl Write) -> io::Result<TcpListener> {
    let listener = TcpListener::bind(bind).await?;
    report_bound(listener.local_addr()?, output)?;
    Ok(listener)
}

/// Publish the supervisor handshake and a structured listener-bound event.
///
/// # Errors
/// Returns the output error if writing or flushing the handshake fails.
pub fn report_bound(address: SocketAddr, mut output: impl Write) -> io::Result<()> {
    writeln!(output, "memory_mcp_http bound={address}")?;
    output.flush()?;
    crate::logging::emit(
        std::collections::HashMap::from([
            ("op".to_string(), serde_json::json!("http.listener_bound")),
            (
                "bound_address".to_string(),
                serde_json::json!(address.to_string()),
            ),
        ]),
        crate::logging::LogLevel::Info,
    );
    Ok(())
}
