//! Test-only barriers and fault injection around real tenant database calls.
use crate::error::MemoryError;
use crate::storage::client::{BoundDbClient, DbClient};
use serde_json::Value;
use std::sync::Arc;

#[async_trait::async_trait]
pub(crate) trait QueryHook: Send + Sync {
    async fn before(&self, _db: &dyn DbClient, _sql: &str, _ns: &str) -> Result<(), MemoryError> {
        Ok(())
    }

    async fn after(&self, _sql: &str) {}
}

pub(crate) fn with_hook(db: &BoundDbClient, hook: Arc<dyn QueryHook>) -> Arc<BoundDbClient> {
    let mut controlled = db.clone();
    controlled.db = Arc::new(ControlledDb {
        inner: db.db.clone(),
        hook,
    });
    Arc::new(controlled)
}

struct ControlledDb {
    inner: Arc<dyn DbClient>,
    hook: Arc<dyn QueryHook>,
}

#[async_trait::async_trait]
impl DbClient for ControlledDb {
    async fn select_one(&self, id: &str, ns: &str) -> Result<Option<Value>, MemoryError> {
        self.inner.select_one(id, ns).await
    }
    async fn select_table(
        &self,
        table: crate::storage::table_scope::OwnedTable,
        ns: &str,
    ) -> Result<Vec<Value>, MemoryError> {
        self.inner.select_table(table, ns).await
    }
    async fn create(
        &self,
        id: &str,
        value: Value,
        ns: &str,
        fields: &[&str],
    ) -> Result<Value, MemoryError> {
        self.inner.create(id, value, ns, fields).await
    }
    async fn update(
        &self,
        id: &str,
        value: Value,
        ns: &str,
        fields: &[&str],
    ) -> Result<Value, MemoryError> {
        self.inner.update(id, value, ns, fields).await
    }

    async fn query(&self, sql: &str, vars: Option<Value>, ns: &str) -> Result<Value, MemoryError> {
        self.hook.before(self.inner.as_ref(), sql, ns).await?;
        let result = self.inner.query(sql, vars, ns).await?;
        self.hook.after(sql).await;
        Ok(result)
    }

    async fn transaction_query(
        &self,
        sql: &str,
        vars: Option<Value>,
        ns: &str,
    ) -> Result<(), MemoryError> {
        self.hook.before(self.inner.as_ref(), sql, ns).await?;
        self.inner.transaction_query(sql, vars, ns).await?;
        self.hook.after(sql).await;
        Ok(())
    }

    async fn apply_migrations(&self, ns: &str) -> Result<(), MemoryError> {
        self.inner.apply_migrations(ns).await
    }
}
