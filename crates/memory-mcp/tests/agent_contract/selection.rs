//! Partial matches, text continuations and the bounded selection of sources.
use super::{Client, has_limitation, items};
use serde_json::{Value, json};
use std::collections::BTreeSet;

fn assert_prefix(page: &Value, text: &str, chars: usize) {
    assert_eq!(
        page["items"][0]["content"],
        text.chars().take(chars).collect::<String>()
    );
    assert_eq!(page["source_offset"], 0);
    assert_eq!(page["next_source_offset"], chars);
    assert!(page["cursor"].is_string());
    assert!(has_limitation(page, "truncated"));
    assert!(page["items"][0].get("preview_offset").is_none());
    assert!(page["items"][0].get("partial_match").is_none());
}

#[tokio::test]
async fn clipped_strict_match_resumes_at_the_next_character_without_losing_text() {
    let mut client = Client::new().await;
    let text = format!(
        "MARKER-LONG {}{}needle",
        "склад ".repeat(65),
        "gate ".repeat(280)
    );
    client.store([json!({"content":text})]).await;
    let search = |detail: &str| json!({"query":"MARKER-LONG", "detail":detail});
    let brief = client.recall(search("brief")).await;
    assert_prefix(&brief, &text, 300);
    assert!(
        brief["guidance"]
            .as_str()
            .expect("guidance")
            .contains("cursor alone")
    );

    let next = client.recall(json!({"cursor":brief["cursor"]})).await;
    assert_eq!(next["source_offset"], 300);
    assert_eq!(next["next_source_offset"], 600);
    assert_eq!(
        next["items"][0]["content"],
        text.chars().skip(300).take(300).collect::<String>()
    );
    assert!(has_limitation(&next, "truncated"));

    assert_prefix(&client.recall(search("standard")).await, &text, 1200);
    let full = client.recall(search("full")).await;
    assert_eq!(full["items"][0]["content"], text);
    assert!(!has_limitation(&full, "truncated"));
    assert!(full.get("next_source_offset").is_none());
    assert!(full.get("cursor").is_none());
}

#[tokio::test]
async fn clipped_overview_starting_at_zero_is_still_a_preview() {
    let mut client = Client::new().await;
    let text = format!("MARKER-LONG {}needle", "word ".repeat(400));
    client.store([json!({"content":text})]).await;
    let page = client
        .recall(json!({"query":"MARKER-LONG", "detail":"overview"}))
        .await;
    assert_eq!(page["items"][0]["preview_offset"], 0);
    assert!(has_limitation(&page, "source_preview"));
    assert!(
        page["guidance"]
            .as_str()
            .expect("guidance")
            .contains("preview_offset")
    );
}

async fn inspections(client: &mut Client) -> [String; 3] {
    client
        .store([
            json!({"content":"Scaffold inspection report north tower complete."}),
            json!({"content":"Scaffold inspection report south tower."}),
            json!({"content":"Scaffold inspection notes east."}),
        ])
        .await
}

#[tokio::test]
async fn include_partial_appends_a_disclosed_lead_after_a_strict_match() {
    let mut client = Client::new().await;
    let [north, south, _] = inspections(&mut client).await;
    let query = "Scaffold inspection report north";
    let omitted = client.recall(json!({"query":query})).await;
    assert_eq!(items(&omitted).len(), 1);
    assert_eq!(omitted["items"][0]["id"], north);
    assert_ne!(omitted["items"][0]["partial_match"], true);
    let suppressed = client
        .recall(json!({"query":query, "include_partial":false}))
        .await;
    assert_eq!(suppressed["items"], omitted["items"]);

    let extra = client
        .recall(json!({"query":query, "include_partial":true}))
        .await;
    assert_eq!(items(&extra).len(), 2);
    assert_eq!(extra["items"][0], omitted["items"][0]);
    assert_eq!(extra["items"][1]["id"], south);
    assert_eq!(extra["items"][1]["partial_match"], true);
    assert!(
        extra["guidance"]
            .as_str()
            .expect("disclosure")
            .contains("partial_match")
    );
}

fn assert_partial_only(page: &Value, expected: &[String; 2]) {
    assert_eq!(items(page).len(), 2);
    assert!(items(page).iter().all(|i| i["partial_match"] == true));
    let ids = items(page)
        .iter()
        .map(|i| i["id"].as_str().expect("lead"))
        .collect::<BTreeSet<_>>();
    assert_eq!(
        ids,
        BTreeSet::from([expected[0].as_str(), expected[1].as_str()])
    );
    assert!(has_limitation(page, "partial_matches_only"));
    assert!(
        page["guidance"]
            .as_str()
            .expect("disclosure")
            .contains("partial_match")
    );
}

#[tokio::test]
async fn missing_strict_match_discloses_partial_only_results_for_all_flag_states() {
    let mut client = Client::new().await;
    let [north, south, _] = inspections(&mut client).await;
    let query = "Scaffold inspection report west";
    let expected = [north, south];
    assert_partial_only(&client.recall(json!({"query":query})).await, &expected);
    assert_partial_only(
        &client
            .recall(json!({"query":query,"include_partial":true}))
            .await,
        &expected,
    );
    assert_partial_only(
        &client
            .recall(json!({"query":query,"include_partial":false}))
            .await,
        &expected,
    );
}

// Compare identical histories with and without a citation. The selected 64 may
// differ. Either way a pinned id read must retrieve the update and its basis.
async fn check_admission(selector: &str, linked: bool) {
    let mut client = Client::new().await;
    let [basis] = client
        .store([json!({
            "content":"Orchard log 100", "observed_at":"2020-01-01T00:00:00Z"
        })])
        .await;
    let mut rows = std::array::from_fn::<_, 64, _>(|i| {
        json!({
            "content":format!("Orchard log {i}"), "observed_at":"2020-01-01T00:00:00Z"
        })
    });
    rows[63] = json!({"content":"Orchard log 101", "observed_at":"2020-01-03T00:00:00Z"});
    if linked {
        rows[63]["based_on"] = json!([basis]);
    }
    let ids = client.store(rows).await;
    let update = &ids[63];
    let page = client.recall(json!({
        (selector):"Orchard", "page_size":64, "detail":"overview", "valid_at":"2020-01-04T00:00:00Z"
    })).await;
    assert!(has_limitation(&page, "selection_limit"));
    assert_eq!(page["coverage"], "partial");
    let selected = items(&page)
        .iter()
        .map(|item| item["id"].as_str().expect("match"))
        .collect::<BTreeSet<_>>();
    assert_eq!(items(&page).len(), 64);
    assert_eq!(selected.len(), 64);
    let missing: Vec<_> = ids
        .iter()
        .chain([&basis])
        .filter(|id| !selected.contains(id.as_str()))
        .collect();
    assert_eq!(missing.len(), 1);

    let detail = client
        .recall(json!({"ids":[update], "snapshot":page["snapshot"], "detail":"full"}))
        .await;
    assert_eq!(detail["items"][0]["id"], *update);
    let expected = linked.then(|| json!([basis])).unwrap_or(Value::Null);
    assert_eq!(detail["items"][0]["attribution"]["based_on"], expected);
    let omitted = client
        .recall(json!({"ids":missing, "snapshot":page["snapshot"]}))
        .await;
    assert_eq!(omitted["items"][0]["id"], *missing[0]);
}

#[tokio::test]
async fn query_overflow_keeps_direct_access_with_and_without_a_citation() {
    check_admission("query", false).await;
    check_admission("query", true).await;
}

#[tokio::test]
async fn hints_overflow_keeps_direct_access_with_and_without_a_citation() {
    check_admission("hints", false).await;
    check_admission("hints", true).await;
}
