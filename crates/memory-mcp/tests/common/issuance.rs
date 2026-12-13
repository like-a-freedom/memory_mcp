use surrealdb::{Surreal, engine::local::Db};

pub async fn seed(db: &Surreal<Db>) {
    let limits = memory_mcp::http::registry::models::PlanLimits {
        max_active_api_keys: 2,
        ..Default::default()
    };
    db.query(
        "CREATE account:account SET tenant_id='tenant1', status='active';
              CREATE account:other SET tenant_id='tenant2', status='active';
              CREATE tenant:tenant2 SET plan_version=1, schema_version=1, version=1, status='ready', namespace_binding={namespace:'tns_two',database:'memory'};
              CREATE tenant:tenant1 SET plan_version=1, schema_version=1, version=1, status='ready',
                namespace_binding={namespace:'tns_one',database:'memory'};
              CREATE plan:free SET version=1, limits=$limits;",
    )
    .bind(("limits", serde_json::json!(limits)))
    .await
    .expect("seed")
    .check()
    .expect("owner and plan");
}
