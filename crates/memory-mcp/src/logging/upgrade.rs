//! Only static labels, random run IDs and aggregate counters cross the log boundary.
//! The offline command runs sequentially. Task scope keeps separate runs isolated.
use super::{LogLevel, emit};
use crate::MemoryError;
use serde_json::{Value, json};
use std::{cell::RefCell, future::Future, time::Instant};

tokio::task_local! { static RUN: RefCell<Progress>; }

struct Progress {
    id: uuid::Uuid,
    action: &'static str,
    step: &'static str,
    phase: &'static str,
    start: Instant,
    changed: Instant,
    tenant: usize,
    tenants: usize,
    pages: usize,
    rows: usize,
    previous: Option<(&'static str, u128)>,
    reason: Option<&'static str>,
}

impl Progress {
    fn event(&self, status: &str, failure: Option<&MemoryError>) {
        let mut fields = json!({
            "op":"schema.agent_upgrade","run_id":self.id.to_string(),"action":self.action,
            "step":self.step,"phase":self.phase,"status":status,
            "tenant_index":self.tenant,"tenant_count":self.tenants,
            "checkpoint":self.pages,"mapped_rows":self.rows,
            "phase_ms":self.changed.elapsed().as_millis(),"duration_ms":self.start.elapsed().as_millis()
        });
        if status == "STARTED"
            && let Some((phase, elapsed)) = self.previous
        {
            fields["previous_phase"] = json!(phase);
            fields["previous_phase_ms"] = json!(elapsed);
        }
        if let Some(err) = failure {
            fields["reason"] = json!(self.reason.unwrap_or(err.code()));
            fields["error_code"] = json!(err.code());
            fields["guidance"] = json!(if status == "RESUMABLE" {
                "Keep writers stopped. Correct the fault and run resume with the unchanged input, manifest and destination."
            } else {
                "Keep writers stopped. Preserve the original and backup. Investigate this phase before preparing a fresh destination."
            });
        }
        if let Value::Object(map) = fields {
            emit(
                map.into_iter().collect(),
                failure.map_or(LogLevel::Info, MemoryError::log_level),
            );
        }
    }
}

/// Log one terminal result even when configuration or report delivery fails.
pub async fn run<T>(
    action: &'static str,
    work: impl Future<Output = Result<T, MemoryError>>,
) -> Result<T, MemoryError> {
    let now = Instant::now();
    let state = Progress {
        id: uuid::Uuid::new_v4(),
        action,
        step: action,
        phase: "configuration",
        start: now,
        changed: now,
        tenant: 0,
        tenants: 0,
        pages: 0,
        rows: 0,
        previous: None,
        reason: None,
    };
    RUN.scope(RefCell::new(state), async {
        RUN.with(|state| {
            let progress = state.borrow();
            progress.event("STARTED", None);
        });
        let result = work.await;
        RUN.with(|s| {
            let p = s.borrow();
            let status = match &result {
                Ok(_) if action == "prepare" => "READY",
                Ok(_) => "COMPLETED",
                Err(_)
                    if p.reason == Some("mapping_transaction_failed")
                        && matches!(p.step, "convert" | "resume") =>
                {
                    "RESUMABLE"
                }
                Err(_) => "BLOCKED",
            };
            p.event(status, result.as_ref().err());
        });
        result
    })
    .await
}

pub(crate) fn step(name: &'static str) {
    let _ = RUN.try_with(|s| {
        let mut p = s.borrow_mut();
        p.step = name;
        p.tenant = 0;
        p.tenants = 0;
    });
    phase(name);
}

pub fn phase(name: &'static str) {
    let _ = RUN.try_with(|s| {
        let mut p = s.borrow_mut();
        p.previous = Some((p.phase, p.changed.elapsed().as_millis()));
        p.changed = Instant::now();
        p.phase = name;
        p.reason = None;
        p.event("STARTED", None);
    });
}

pub(crate) fn run_id() -> Option<uuid::Uuid> {
    RUN.try_with(|s| s.borrow().id).ok()
}

pub(crate) fn reason(code: &'static str) {
    let _ = RUN.try_with(|s| s.borrow_mut().reason = Some(code));
}

#[cfg(feature = "streamable-http")]
pub(crate) fn tenant(index: usize, count: usize) {
    let _ = RUN.try_with(|s| {
        let mut p = s.borrow_mut();
        p.tenant = index;
        p.tenants = count;
    });
}

pub(crate) fn checkpoint(rows: usize) {
    let _ = RUN.try_with(|s| {
        let mut p = s.borrow_mut();
        p.pages += 1;
        p.rows += rows;
        p.event("COMMITTED", None);
    });
}
