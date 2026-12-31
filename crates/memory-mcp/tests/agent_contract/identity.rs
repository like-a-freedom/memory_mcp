//! An alias is resolved against the bindings visible on both clocks and in the window.
use super::{Client, has_limitation, items};
use serde_json::{Value, json};

const ALIAS: &str = "Observer 47";
const JAN: &str = "2020-01-01T00:00:00Z";
const FEB: &str = "2020-02-01T00:00:00Z";
const MAR: &str = "2020-03-01T00:00:00Z";

fn binding(name: &str, observed: &str) -> Value {
    json!({"content":name, "observed_at":observed, "identity":{"name":name, "aliases":[ALIAS]}})
}

fn sole_binding(page: &Value) -> &Value {
    let bindings = page["subject"]["Resolved"]["bindings"]
        .as_array()
        .expect("resolved subject");
    assert_eq!(bindings.len(), 1);
    &bindings[0]
}

fn assert_ambiguous(page: &Value) {
    assert_eq!(page["items"], json!([]));
    let choices = page["subject"]["Ambiguous"].as_array().expect("identities");
    assert_eq!(choices.len(), 2);
    assert!(has_limitation(page, "ambiguous_subject"));
    let guidance = page["guidance"].as_str().expect("identity guidance");
    assert!(
        guidance.contains("identity")
            && guidance.contains("unique name")
            && guidance.contains("snapshot"),
        "{guidance}"
    );
}

#[tokio::test]
async fn literal_alias_and_hints_cannot_override_a_subject_collision() {
    let mut client = Client::new().await;
    let [mara, _, _, north] = client
        .store([
            binding("Mara Hale", JAN),
            binding("Nora Lane", FEB),
            json!({"content":"Observer 47 signed the gate log."}),
            json!({"content":"Mara Hale signed the north gate log."}),
        ])
        .await;
    let query = client.recall(json!({"query":ALIAS})).await;
    assert_ambiguous(&query);
    assert_ambiguous(
        &client
            .recall(json!({"query":ALIAS, "hints":"gate log"}))
            .await,
    );
    assert_ambiguous(&client.recall(json!({"hints":"Observer 47 gate log"})).await);

    let confirmed = client
        .recall(json!({"query":"Mara Hale", "snapshot":query["snapshot"]}))
        .await;
    assert_eq!(sole_binding(&confirmed)["source_id"], mara);
    assert!(items(&confirmed).iter().any(|item| item["id"] == north));
}

#[tokio::test]
async fn late_binding_changes_the_alias_only_when_both_clocks_include_it() {
    let mut client = Client::new().await;
    let [mara] = client.store([binding("Mara Hale", JAN)]).await;
    let args = json!({"query":ALIAS, "valid_at":MAR});
    let pinned = client.recall(args.clone()).await;
    assert_eq!(sole_binding(&pinned)["source_id"], mara);
    client.store([binding("Nora Lane", FEB)]).await;

    assert_ambiguous(&client.recall(args).await);
    let earlier = client.recall(json!({"query":ALIAS, "valid_at":JAN})).await;
    assert_eq!(earlier["subject"], pinned["subject"]);
    let replay = client
        .recall(json!({
            "query":ALIAS, "valid_at":MAR, "known_at":pinned["known_at"]
        }))
        .await;
    assert_eq!(replay["subject"], pinned["subject"]);
}

#[tokio::test]
async fn observation_window_can_exclude_the_binding_while_keeping_the_report() {
    let mut client = Client::new().await;
    let [mara, report] = client
        .store([
            binding("Mara Hale", JAN),
            json!({"content":"Mara Hale inspected the orchard", "observed_at":FEB}),
        ])
        .await;
    let page = client.recall(json!({"query":ALIAS})).await;
    assert_eq!(sole_binding(&page)["source_id"], mara);
    assert!(items(&page).iter().any(|item| item["id"] == report));
    let window = |query: &str| {
        json!({
            "query":query, "snapshot":page["snapshot"], "window":{"axis":"observation","from":FEB}
        })
    };
    let canonical = client.recall(window("Mara Hale")).await;
    assert_eq!(canonical["items"][0]["id"], report);
    let alias = client.recall(window(ALIAS)).await;
    assert!(items(&alias).is_empty());
    assert!(alias.get("subject").is_none());
}

#[tokio::test]
async fn splitting_crowded_alias_results_by_recording_time_can_lose_visible_reports() {
    let mut client = Client::new().await;
    let [basis] = client.store([binding("Mara Hale", JAN)]).await;
    let reports = |i| json!({"content":format!("Mara Hale inspected orchard {i}")});
    client.store(std::array::from_fn::<_, 31, _>(reports)).await;
    let mut newer = std::array::from_fn::<_, 33, _>(|i| reports(i + 31));
    newer[32]["based_on"] = json!([basis]);
    let later_ids = client.store(newer).await;

    let page = client
        .recall(json!({"query":ALIAS, "detail":"overview", "page_size":64}))
        .await;
    assert_eq!(sole_binding(&page)["source_id"], basis);
    assert_eq!(items(&page).len(), 64);
    assert!(has_limitation(&page, "selection_limit"));
    assert!(
        items(&page)
            .iter()
            .any(|item| later_ids.iter().any(|id| item["id"] == *id))
    );

    let pivot = client
        .recall(json!({"ids":[later_ids[0]], "snapshot":page["snapshot"]}))
        .await;
    let start = pivot["items"][0]["recorded_at"].as_str().expect("recorded");
    let window = |bound: &str| {
        json!({
            "query":ALIAS, "detail":"overview", "page_size":64, "snapshot":page["snapshot"],
            "window":{"axis":"recording", (bound):start}
        })
    };
    let older = client.recall(window("before")).await;
    assert_eq!(sole_binding(&older)["source_id"], basis);
    assert_eq!(items(&older).len(), 32);
    let newer = client.recall(window("from")).await;
    assert!(newer.get("subject").is_none());
    assert!(items(&newer).is_empty());
}

#[tokio::test]
async fn conflicting_bindings_resolve_to_different_people_across_windows_on_one_snapshot() {
    let mut client = Client::new().await;
    let [mara, nora] = client
        .store([binding("Mara Hale", JAN), binding("Nora Lane", FEB)])
        .await;
    let page = client.recall(json!({"query":ALIAS, "valid_at":MAR})).await;
    assert_ambiguous(&page);
    let query = |bound: &str| {
        json!({
            "query":ALIAS, "snapshot":page["snapshot"], "window":{"axis":"observation", (bound):FEB}
        })
    };
    let earlier = client.recall(query("before")).await;
    let later = client.recall(query("from")).await;
    assert_eq!(sole_binding(&earlier)["source_id"], mara);
    assert_eq!(sole_binding(&later)["source_id"], nora);
    assert_ne!(mara, nora);
}

#[tokio::test]
async fn canonical_name_can_retrieve_a_namesake_with_a_different_basis() {
    let mut client = Client::new().await;
    let [north, south] = client
        .store([
            binding("Mara Hale", JAN),
            json!({"content":"Mara Hale at South depot is a different person", "observed_at":JAN}),
        ])
        .await;
    let [approved, rejected] = client.store([
        json!({"content":"Mara Hale approved the North shipment","observed_at":FEB,"based_on":[north]}),
        json!({"content":"Mara Hale rejected the South shipment","observed_at":FEB,"based_on":[south]}),
    ]).await;
    let page = client.recall(json!({"query":ALIAS})).await;
    let binding = sole_binding(&page);
    assert_eq!(binding["source_id"], north);
    let results = client
        .recall(json!({
            "query":binding["name"], "detail":"full", "snapshot":page["snapshot"],
            "window":{"axis":"observation", "from":FEB}
        }))
        .await;
    assert_eq!(items(&results).len(), 2);
    let basis_for = |id: &str| {
        let report = items(&results)
            .iter()
            .find(|item| item["id"] == id)
            .expect("report");
        &report["attribution"]["based_on"]
    };
    assert_eq!(basis_for(&approved), &json!([north]));
    assert_eq!(basis_for(&rejected), &json!([south]));
}
