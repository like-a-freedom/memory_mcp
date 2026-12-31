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
    assert!(!has_limitation(&after, "superseded"));
    assert!(!has_limitation(&after, "conflict"));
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
