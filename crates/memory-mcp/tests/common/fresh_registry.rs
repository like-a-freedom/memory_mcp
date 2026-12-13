use memory_mcp::http::config::HttpConfig;

pub async fn fresh_remote_target() -> (String, memory_mcp::http::registry::PrivilegedEngine) {
    use memory_mcp::http::registry::SurrealRegistryStore;
    let url = std::env::var("MEMORY_TEST_FRESH_WS").unwrap();
    let port = url
        .strip_prefix("ws://127.0.0.1:")
        .unwrap()
        .parse::<u16>()
        .unwrap();
    assert!(port > 0);
    let mut target = HttpConfig::default_for_test().control_db;
    target.url = url.clone();
    target.username = "root".into();
    target.password = "root".into();
    target.namespace = "main".into();
    target.database = "main".into();
    let engine = SurrealRegistryStore::connect_engine(&target).await.unwrap();
    assert_eq!(engine.list_namespaces().await.unwrap(), ["main"]);
    (url, engine)
}
