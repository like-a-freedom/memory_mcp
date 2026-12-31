//! Observations, structured assertions and the clock selected by a recall window.
use super::{Client, has_limitation, items};
use serde_json::json;

#[tokio::test]
async fn plain_observation_warns_about_valid_from_and_keeps_its_observation_time() {
    let mut client = Client::new().await;
    let observed = "2020-01-10T09:00:00Z";
    let content = "Scaffold north observation.";
    let saved = client
        .call(
            "remember",
            json!({"items": [{
                "content": content, "observed_at": observed, "valid_from": "2030-01-01T00:00:00Z"
            }]}),
        )
        .await;
    let receipt = &saved["structuredContent"]["results"][0];
    assert_eq!(receipt["status"], "stored");
    assert_eq!(receipt["warning"], "ambiguous_valid_from");
    let id = receipt["id"].as_str().expect("source id");

    let before = client
        .recall(json!({"ids":[id], "valid_at":"2020-01-09T00:00:00Z"}))
        .await;
    assert_eq!(before["items"], json!([{"status":"unavailable"}]));
    let at = client
        .recall(json!({"ids":[id], "valid_at": observed}))
        .await;
    assert_eq!(at["items"][0]["content"], content);
    assert_eq!(at["items"][0]["observed_at"], observed);
    let after = client
        .recall(json!({"ids":[id], "valid_at":"2031-01-01T00:00:00Z"}))
        .await;
    assert_eq!(after["items"][0]["id"], id);
    assert_eq!(after["items"][0]["observed_at"], observed);
}

#[tokio::test]
async fn single_structured_assertion_accepts_valid_from_without_warning() {
    let mut client = Client::new().await;
    let stored = client
        .call(
            "remember",
            json!({"items": [{
                "content": "subject: Atlas; dimension: budget; value: 30",
                "observed_at": "2026-01-01T00:00:00Z",
                "valid_from": "2026-03-01T00:00:00Z"
            }]}),
        )
        .await;
    let receipt = &stored["structuredContent"]["results"][0];
    assert_eq!(receipt["status"], "stored");
    assert!(receipt.get("warning").is_none(), "{receipt}");
    let id = receipt["id"].as_str().expect("public source");
    // The date constrains the claim. It does not postpone the observation.
    let by_id = |date: &str| json!({"ids":[id],"valid_at":date});
    let before = client.recall(by_id("2026-02-01T00:00:00Z")).await;
    let at = client.recall(by_id("2026-03-01T00:00:00Z")).await;
    assert_eq!(before["items"][0]["id"], id);
    assert_eq!(at["items"], before["items"]);
    assert_eq!(at["items"][0]["observed_at"], "2026-01-01T00:00:00Z");
}

#[tokio::test]
async fn validity_cutoff_preserves_both_independent_observations_after_the_later_one() {
    let mut client = Client::new().await;
    let [north, south] = client
        .store([
            json!({"content":"Bay safety north inspection.", "observed_at":"2020-01-10T09:00:00Z"}),
            json!({"content":"Bay safety south inspection.", "observed_at":"2020-06-10T09:00:00Z"}),
        ])
        .await;
    let query = |at: &str| json!({"query":"bay safety", "valid_at":at});
    let before = client.recall(query("2020-01-01T00:00:00Z")).await;
    assert!(items(&before).is_empty());
    let between = client.recall(query("2020-03-01T00:00:00Z")).await;
    assert_eq!(items(&between).len(), 1);
    assert_eq!(between["items"][0]["id"], north);
    let after = client.recall(query("2021-01-01T00:00:00Z")).await;
    assert_eq!(items(&after).len(), 2);
    assert!(items(&after).iter().any(|item| item["id"] == north));
    assert!(items(&after).iter().any(|item| item["id"] == south));
    assert!(after.get("conflicts").is_none(), "{after}");
}

#[tokio::test]
async fn recording_keyword_selects_its_clock_but_competing_keywords_leave_the_range_unapplied() {
    let mut client = Client::new().await;
    let [_, south] = client.store([
        json!({"content":"Scaffold recorded north.", "observed_at":"2020-01-10T09:00:00Z"}),
        json!({"content":"Scaffold observed recorded south.", "observed_at":"2020-06-10T09:00:00Z"}),
    ]).await;
    let window = json!({"from":"2019-01-01", "before":"2021-01-01"});
    let recorded = client
        .recall(json!({"query":"scaffold recorded", "window":window}))
        .await;
    assert_eq!(recorded["window"]["axis"], "recording");
    assert_eq!(recorded["window"]["inferred"], true);
    assert!(items(&recorded).is_empty());

    let both = client
        .recall(json!({"query":"scaffold observed recorded", "window":window}))
        .await;
    assert!(both.get("window").is_none());
    assert!(has_limitation(&both, "ambiguous_axis"));
    assert!(items(&both).iter().any(|item| item["id"] == south));
}

async fn assert_hidden(client: &mut Client, id: &str, valid_at: &str, known_at: &str) {
    let query = client
        .recall(json!({
            "query":"scaffold", "valid_at":valid_at, "known_at":known_at
        }))
        .await;
    assert_eq!(
        query["items"],
        json!([]),
        "valid={valid_at} known={known_at}"
    );
    let direct = client
        .recall(json!({
            "ids":[id], "valid_at":valid_at, "known_at":known_at
        }))
        .await;
    assert_eq!(
        direct["items"],
        json!([{"status":"unavailable"}]),
        "valid={valid_at} known={known_at}"
    );
}

#[tokio::test]
async fn search_and_id_reads_require_both_observation_and_recording_cutoffs() {
    let mut client = Client::new().await;
    let [id] = client
        .store([json!({
            "content":"Iveroak scaffold safety note north bay", "observed_at":"2020-01-10T00:00:00Z"
        })])
        .await;
    let page = client.recall(json!({"ids":[id]})).await;
    let recorded = chrono::DateTime::parse_from_rfc3339(
        page["items"][0]["recorded_at"]
            .as_str()
            .expect("recorded_at"),
    )
    .expect("recording time");
    let before = (recorded - chrono::Duration::seconds(1)).to_rfc3339();
    let after = (recorded + chrono::Duration::seconds(1)).to_rfc3339();
    let early = "2020-01-01T00:00:00Z";
    let late = "2020-02-01T00:00:00Z";

    assert_hidden(&mut client, &id, early, &before).await;
    assert_hidden(&mut client, &id, early, &after).await;
    assert_hidden(&mut client, &id, late, &before).await;

    let query = client
        .recall(json!({"query":"scaffold", "valid_at":late, "known_at":after}))
        .await;
    let direct = client
        .recall(json!({"ids":[id], "valid_at":late, "known_at":after}))
        .await;
    assert_eq!(query["items"][0]["id"], id);
    assert_eq!(direct["items"][0]["id"], id);
    assert_eq!(
        direct["items"][0]["content"],
        "Iveroak scaffold safety note north bay"
    );
}
