//! Provenance is visible in full reads. Withdrawal also applies to pinned reads.
use super::{Client, has_limitation, items};
use serde_json::json;

#[tokio::test]
async fn citation_preserves_attribution_without_expanding_a_literal_search() {
    let mut client = Client::new().await;
    let [code] = client
        .store([json!({"content":"Harbor gate code K-7."})])
        .await;
    let [inspection] = client
        .store([json!({
            "content":"Harbor gate inspection signed.", "based_on":[code]
        })])
        .await;
    let detail = client
        .recall(json!({"ids":[inspection], "detail":"full"}))
        .await;
    assert_eq!(detail["items"][0]["id"], inspection);
    assert_eq!(detail["items"][0]["attribution"]["based_on"], json!([code]));
    assert!(has_limitation(&detail, "unverified_basis"));

    let signed = client.recall(json!({"query":"inspection signed"})).await;
    assert_eq!(items(&signed).len(), 1);
    assert_eq!(signed["items"][0]["id"], inspection);
    let gate = client.recall(json!({"query":"code K-7"})).await;
    assert_eq!(items(&gate).len(), 1);
    assert_eq!(gate["items"][0]["id"], code);
    let shared = client.recall(json!({"query":"harbor gate"})).await;
    assert_eq!(items(&shared).len(), 2);
}

#[tokio::test]
async fn withdrawn_basis_and_unknown_id_have_the_same_citation_error() {
    let mut client = Client::new().await;
    let [root] = client
        .store([json!({"content":"Harbor calibration log."})])
        .await;
    client.withdraw(&root).await;
    let cite = |id: &str| {
        json!({"items":[{
            "content":"Harbor follow-up.", "based_on":[id]
        }]})
    };
    let withdrawn = client.call("remember", cite(&root)).await;
    let error = &withdrawn["structuredContent"]["results"][0]["error"];
    assert_eq!(error["code"], "reference_unavailable");
    assert_eq!(error["field"], "based_on");
    assert_eq!(error["retryable"], false);
    let unknown = client
        .call("remember", cite("src_v1_00000000000000000000000000000000"))
        .await;
    assert_eq!(&unknown["structuredContent"]["results"][0]["error"], error);
}

#[tokio::test]
async fn withdrawal_hides_transitive_dependents_even_on_a_snapshot_but_spares_the_other_basis() {
    let mut client = Client::new().await;
    let [root, witness] = client
        .store([
            json!({"content":"Orchard original", "observed_at":"2020-01-01T00:00:00Z"}),
            json!({"content":"Orchard witness", "observed_at":"2020-01-02T00:00:00Z"}),
        ])
        .await;
    let [report] = client.store([json!({
        "content":"Orchard report", "based_on":[root, witness], "observed_at":"2020-01-03T00:00:00Z"
    })]).await;
    let [summary] = client
        .store([json!({
            "content":"Orchard summary", "based_on":[report], "observed_at":"2020-01-04T00:00:00Z"
        })])
        .await;
    let ids = [root.as_str(), &report, &summary, &witness];
    let before = client
        .recall(json!({
            "ids":ids, "valid_at":"2020-02-01T00:00:00Z", "detail":"full"
        }))
        .await;
    assert_eq!(
        items(&before)
            .iter()
            .map(|i| i["id"].as_str().expect("available id"))
            .collect::<Vec<_>>(),
        ids
    );
    assert_eq!(
        before["items"][2]["attribution"]["based_on"],
        json!([report])
    );

    client.withdraw(&root).await;
    let after = client
        .recall(json!({
            "ids":ids, "snapshot":before["snapshot"], "detail":"full"
        }))
        .await;
    assert_eq!(items(&after).len(), 4);
    assert_eq!(
        &items(&after)[..3],
        vec![json!({"status":"unavailable"}); 3]
    );
    assert_eq!(after["items"][3]["id"], witness);
    assert_eq!(after["items"][3]["content"], "Orchard witness");

    let search = client.recall(json!({"query":"Orchard"})).await;
    assert_eq!(items(&search).len(), 1);
    assert_eq!(search["items"][0]["id"], witness);
    // Loss of the basis hides the report but preserves its own withdrawal right.
    client.withdraw(&report).await;
}

#[tokio::test]
async fn withdrawal_rechecks_a_basis_outside_the_requested_recording_window() {
    let mut client = Client::new().await;
    let initial = client
        .store(std::array::from_fn::<_, 64, _>(
            |i| json!({"content":format!("Orchard log {i}")}),
        ))
        .await;
    let [update] = client
        .store([json!({"content":"Orchard log 100", "based_on":[initial[0]]})])
        .await;
    let first = client
        .recall(json!({"query":"Orchard", "detail":"overview", "page_size":64}))
        .await;
    assert!(has_limitation(&first, "selection_limit"));
    let direct = client
        .recall(json!({"ids":[update], "snapshot":first["snapshot"]}))
        .await;
    let start = direct["items"][0]["recorded_at"]
        .as_str()
        .expect("update recording time");
    let window = json!({"axis":"recording", "from":start});
    let args = json!({"query":"Orchard", "window":window, "snapshot":first["snapshot"]});
    let before = client.recall(args.clone()).await;
    assert_eq!(items(&before).len(), 1);
    assert_eq!(before["items"][0]["id"], update);

    client.withdraw(&initial[0]).await;
    let after = client.recall(args).await;
    assert_eq!(after["items"], json!([]));
    let unavailable = client
        .recall(json!({
            "ids":[update], "detail":"full", "window":window, "snapshot":first["snapshot"]
        }))
        .await;
    assert_eq!(unavailable["items"], json!([{"status":"unavailable"}]));
}
