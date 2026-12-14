use crate::error::MemoryError;
use async_trait::async_trait;
use serde_json::Value;
use std::sync::Arc;
use surrealdb::Surreal;
use surrealdb::engine::local::Db;
use surrealdb::engine::remote::ws::Client;

/// Backing connection variant. Both arms hold the already-connected
/// `Surreal<C>` handle. The variant is selected at startup based on
/// `SurrealTargetConfig`.
#[derive(Clone)]
pub enum RegistryDb {
    Remote(Arc<Surreal<Client>>),
    Local(Arc<Surreal<Db>>),
}

impl RegistryDb {
    pub fn as_dyn(&self) -> &dyn SurrealHandle {
        match self {
            RegistryDb::Remote(db) => db.as_ref(),
            RegistryDb::Local(db) => db.as_ref(),
        }
    }

    pub(super) fn is_remote(&self) -> bool {
        matches!(self, Self::Remote(_))
    }
}

/// Abstraction over `Surreal<C>` so a single helper can issue
/// `query()` regardless of the connection variant.
#[async_trait]
pub trait SurrealHandle: Send + Sync {
    async fn use_ns_db(&self, namespace: &str, database: &str) -> Result<(), MemoryError>;
    async fn query_json(&self, sql: &str, vars: Option<Value>) -> Result<Vec<Value>, MemoryError>;
    /// Like `query_json` but extracts the result at the explicit
    /// `result_index` instead of 0. Every statement error is checked
    /// before extraction; a missing or malformed result at the given
    /// index is an error, not an empty success.
    async fn query_json_at(
        &self,
        sql: &str,
        vars: Option<Value>,
        result_index: usize,
    ) -> Result<Vec<Value>, MemoryError>;
    async fn ping(&self) -> bool;
    async fn server_version(&self) -> Result<String, MemoryError>;
}

/// Read one statement's result as a list of rows.
///
/// `Response::take::<serde_json::Value>` refuses a statement that yields
/// more than one record: it reports "Tried to take only a single result
/// from a query that contains multiple". That silently broke every
/// `SELECT` returning two or more rows, including the provisioning
/// scheduler's tenant listing. Reading the untyped value first and
/// converting afterwards keeps the array shape, so both a multi-row read
/// and a scalar read behave correctly.
///
/// Returns `Ok(None)` when the statement index produced no value at all,
/// so callers can distinguish "empty result" from "missing statement".
fn take_statement_rows(
    response: &mut surrealdb::IndexedResults,
    index: usize,
) -> Result<Option<Vec<Value>>, MemoryError> {
    // Take the untyped value directly. `Option<T>` is deliberately avoided:
    // SurrealDB defines `Option<T>` as "at most one row" and errors on a
    // multi-element array, which is exactly what a `SELECT` returns.
    let raw: surrealdb::types::Value = response
        .take::<surrealdb::types::Value>(index)
        .map_err(|err| MemoryError::Storage(format!("take failed: {err}")))?;
    if matches!(raw, surrealdb::types::Value::None) {
        return Ok(None);
    }
    // `into_json_value` is the same flattening `Response::take::<serde_json::Value>`
    // applies; serialising the typed value directly would instead produce the
    // externally-tagged form (`{"Datetime": "..."}`).
    let json: Value = raw.into_json_value();
    Ok(Some(match json {
        Value::Null => Vec::new(),
        Value::Array(values) => values,
        value => vec![value],
    }))
}

#[async_trait]
impl SurrealHandle for Surreal<Client> {
    async fn use_ns_db(&self, namespace: &str, database: &str) -> Result<(), MemoryError> {
        self.use_ns(namespace)
            .use_db(database)
            .await
            .map_err(|err| MemoryError::Storage(format!("bind failed: {err}")))?;
        Ok(())
    }
    async fn query_json(&self, sql: &str, vars: Option<Value>) -> Result<Vec<Value>, MemoryError> {
        let mut q = self.query(sql);
        if let Some(v) = vars {
            q = q.bind(v);
        }
        let mut response = q
            .await
            .map_err(|err| MemoryError::Storage(format!("query failed: {err}")))?;
        let statement_errors = response.take_errors();
        if !statement_errors.is_empty() {
            let details = statement_errors
                .into_iter()
                .map(|(index, error)| format!("statement {index}: {error}"))
                .collect::<Vec<_>>()
                .join("; ");
            return Err(MemoryError::Storage(format!(
                "query statement errors: {details}"
            )));
        }
        let rows = take_statement_rows(&mut response, 0)
            .map_err(|err| MemoryError::Storage(format!("take failed: {err}")))?;
        Ok(rows.unwrap_or_default())
    }
    async fn query_json_at(
        &self,
        sql: &str,
        vars: Option<Value>,
        result_index: usize,
    ) -> Result<Vec<Value>, MemoryError> {
        let mut q = self.query(sql);
        if let Some(v) = vars {
            q = q.bind(v);
        }
        let mut response = q
            .await
            .map_err(|err| MemoryError::Storage(format!("query failed: {err}")))?;
        let statement_errors = response.take_errors();
        if !statement_errors.is_empty() {
            let details = statement_errors
                .into_iter()
                .map(|(index, error)| format!("statement {index}: {error}"))
                .collect::<Vec<_>>()
                .join("; ");
            return Err(MemoryError::Storage(format!(
                "query statement errors: {details}"
            )));
        }
        let rows = take_statement_rows(&mut response, result_index).map_err(|err| {
            MemoryError::Storage(format!("take index {result_index} failed: {err}"))
        })?;
        rows.ok_or_else(|| {
            MemoryError::Storage(format!("query returned no result at index {result_index}"))
        })
    }
    async fn ping(&self) -> bool {
        match self.query("INFO FOR DB").await {
            Ok(mut response) => response.take_errors().is_empty(),
            Err(_) => false,
        }
    }
    async fn server_version(&self) -> Result<String, MemoryError> {
        self.version()
            .await
            .map(|version| version.to_string())
            .map_err(|error| {
                MemoryError::Storage(format!("SurrealDB version lookup failed: {error}"))
            })
    }
}

#[async_trait]
impl SurrealHandle for Surreal<Db> {
    async fn use_ns_db(&self, namespace: &str, database: &str) -> Result<(), MemoryError> {
        self.use_ns(namespace)
            .use_db(database)
            .await
            .map_err(|err| MemoryError::Storage(format!("bind failed: {err}")))?;
        Ok(())
    }
    async fn query_json(&self, sql: &str, vars: Option<Value>) -> Result<Vec<Value>, MemoryError> {
        let mut q = self.query(sql);
        if let Some(v) = vars {
            q = q.bind(v);
        }
        let mut response = q
            .await
            .map_err(|err| MemoryError::Storage(format!("query failed: {err}")))?;
        let statement_errors = response.take_errors();
        if !statement_errors.is_empty() {
            let details = statement_errors
                .into_iter()
                .map(|(index, error)| format!("statement {index}: {error}"))
                .collect::<Vec<_>>()
                .join("; ");
            return Err(MemoryError::Storage(format!(
                "query statement errors: {details}"
            )));
        }
        let rows = take_statement_rows(&mut response, 0)
            .map_err(|err| MemoryError::Storage(format!("take failed: {err}")))?;
        Ok(rows.unwrap_or_default())
    }
    async fn query_json_at(
        &self,
        sql: &str,
        vars: Option<Value>,
        result_index: usize,
    ) -> Result<Vec<Value>, MemoryError> {
        let mut q = self.query(sql);
        if let Some(v) = vars {
            q = q.bind(v);
        }
        let mut response = q
            .await
            .map_err(|err| MemoryError::Storage(format!("query failed: {err}")))?;
        let statement_errors = response.take_errors();
        if !statement_errors.is_empty() {
            let details = statement_errors
                .into_iter()
                .map(|(index, error)| format!("statement {index}: {error}"))
                .collect::<Vec<_>>()
                .join("; ");
            return Err(MemoryError::Storage(format!(
                "query statement errors: {details}"
            )));
        }
        let rows = take_statement_rows(&mut response, result_index).map_err(|err| {
            MemoryError::Storage(format!("take index {result_index} failed: {err}"))
        })?;
        rows.ok_or_else(|| {
            MemoryError::Storage(format!("query returned no result at index {result_index}"))
        })
    }
    async fn ping(&self) -> bool {
        match self.query("INFO FOR DB").await {
            Ok(mut response) => response.take_errors().is_empty(),
            Err(_) => false,
        }
    }
    async fn server_version(&self) -> Result<String, MemoryError> {
        self.version()
            .await
            .map(|version| version.to_string())
            .map_err(|error| {
                MemoryError::Storage(format!("SurrealDB version lookup failed: {error}"))
            })
    }
}
