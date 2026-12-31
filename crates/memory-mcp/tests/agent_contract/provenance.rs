//! Provenance is visible in full reads. Withdrawal also applies to pinned reads.
use super::{Client, has_limitation, items};
use serde_json::{Value, json};
use std::collections::BTreeSet;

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

struct UndatedHistory {
    originals: [String; 64],
    update: String,
    page: Value,
    pivot: String,
}

impl UndatedHistory {
    async fn seed(client: &mut Client, content: &str) -> Self {
        let originals = client
            .store(std::array::from_fn(
                |i| json!({"content":format!("Orchard log {i}")}),
            ))
            .await;
        let [update] = client
            .store([json!({"content":content, "based_on":[originals[0]]})])
            .await;
        let page = client
            .recall(json!({"query":"Orchard", "detail":"overview", "page_size":64}))
            .await;
        assert!(has_limitation(&page, "selection_limit"));
        assert_eq!(items(&page).len(), 64);
        assert!(items(&page).iter().all(|i| i["observed_at"].is_null()));
        // Use only visible times to choose a boundary, even when the update is missing.
        let mut times: Vec<_> = items(&page)
            .iter()
            .map(|item| {
                chrono::DateTime::parse_from_rfc3339(
                    item["recorded_at"].as_str().expect("recorded_at"),
                )
                .expect("recording time")
            })
            .collect();
        times.sort_unstable();
        let pivot = times[times.len() / 2].to_rfc3339();
        Self {
            originals,
            update,
            page,
            pivot,
        }
    }

    fn slice(&self, bound: &str) -> Value {
        json!({
            "query":"Orchard", "detail":"overview", "page_size":64,
            "snapshot":self.page["snapshot"], "window":{"axis":"recording", (bound):self.pivot}
        })
    }

    fn full_update(&self) -> Value {
        json!({
            "ids":[self.update], "detail":"full", "snapshot":self.page["snapshot"],
            "window":{"axis":"recording", "from":self.pivot}
        })
    }
}

fn source_ids(page: &Value) -> BTreeSet<&str> {
    items(page)
        .iter()
        .map(|i| i["id"].as_str().expect("source id"))
        .collect()
}

#[tokio::test]
async fn recording_windows_cover_all_undated_sources_at_one_snapshot() {
    let mut client = Client::new().await;
    let history = UndatedHistory::seed(&mut client, "Orchard log 100").await;
    let earlier = client.recall(history.slice("before")).await;
    let later = client.recall(history.slice("from")).await;
    let first = source_ids(&earlier);
    let last = source_ids(&later);
    assert!(first.is_disjoint(&last));
    let expected = history
        .originals
        .iter()
        .chain([&history.update])
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    assert_eq!(&first | &last, expected);
    assert_eq!(items(&earlier).len() + items(&later).len(), expected.len());
    assert!(!has_limitation(&earlier, "selection_limit"));
    assert!(!has_limitation(&later, "selection_limit"));
}

#[tokio::test]
async fn observation_window_discloses_the_exclusion_of_undated_sources() {
    let mut client = Client::new().await;
    let history = UndatedHistory::seed(&mut client, "Orchard log 100").await;
    let page = client
        .recall(json!({
            "query":"Orchard", "snapshot":history.page["snapshot"],
            "window":{"axis":"observation","from":"2000-01-01"}
        }))
        .await;
    assert_eq!(page["items"], json!([]));
    assert!(has_limitation(&page, "dated_observations_only"));
}

#[tokio::test]
async fn clipped_update_retains_the_complete_text_and_basis_on_a_pinned_id_read() {
    let mut client = Client::new().await;
    let text = format!("Orchard {} final destination south", "склад ".repeat(300));
    let history = UndatedHistory::seed(&mut client, &text).await;
    let page = client.recall(history.slice("from")).await;
    let preview = items(&page)
        .iter()
        .find(|i| i["id"] == history.update)
        .expect("linked preview");
    assert!(preview["preview_offset"].is_number());
    assert!(
        !preview["content"]
            .as_str()
            .expect("excerpt")
            .contains("destination south")
    );

    let full = client.recall(history.full_update()).await;
    assert_eq!(full["known_at"], history.page["known_at"]);
    assert_eq!(full["valid_at"], history.page["valid_at"]);
    assert_eq!(full["items"][0]["id"], history.update);
    assert_eq!(full["items"][0]["content"], text);
    assert_eq!(
        full["items"][0]["attribution"]["based_on"],
        json!([history.originals[0]])
    );
}

#[tokio::test]
async fn withdrawal_rechecks_a_basis_outside_the_requested_recording_window() {
    let mut client = Client::new().await;
    let history = UndatedHistory::seed(&mut client, "Orchard log 100").await;
    let before = client.recall(history.slice("from")).await;
    let mut expected = source_ids(&before);
    assert!(!expected.contains(history.originals[0].as_str()));
    assert!(expected.remove(history.update.as_str()));
    assert!(!expected.is_empty());

    client.withdraw(&history.originals[0]).await;
    let after = client.recall(history.slice("from")).await;
    assert_eq!(source_ids(&after), expected);
    let unavailable = client.recall(history.full_update()).await;
    assert_eq!(unavailable["items"], json!([{"status":"unavailable"}]));
}
