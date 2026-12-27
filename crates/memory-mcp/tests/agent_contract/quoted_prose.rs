//! Quoted observation searches through the agent's public tools.
use super::Client;
use serde_json::{Value, json};

async fn search_keeper(args: Value, sources: &[&str]) -> Value {
    let mut client = Client::new().await;
    let mut items =
        vec![json!({"content":"Roster.","identity":{"name":"Cora","aliases":["Keeper 12"]}})];
    items.extend(sources.iter().map(|text| json!({"content":text})));
    client.call("remember", json!({"items":items})).await;
    let mut reply = client.call("recall", args).await;
    let body = reply["structuredContent"].take();
    assert_eq!(
        body["subject"]["Resolved"]["matched"], "keeper 12",
        "{body}"
    );
    body
}

#[tokio::test]
async fn quoting_an_entire_query_prevents_descriptive_fallback_after_alias_resolution() {
    let body = search_keeper(
        json!({"query":r#""Keeper 12 soil moisture drainage""#}),
        &["Cora tracked soil moisture."],
    )
    .await;
    assert_eq!(body["items"], json!([]), "{body}");
}

#[tokio::test]
async fn a_mention_prefix_does_not_weaken_an_entire_quoted_query() {
    let body = search_keeper(
        json!({"query":r#""@Keeper 12 soil moisture drainage""#}),
        &["Cora tracked soil moisture."],
    )
    .await;
    assert_eq!(body["items"], json!([]), "{body}");
}

#[tokio::test]
async fn a_quote_embedded_after_a_mention_marker_is_not_a_prose_delimiter() {
    let body = search_keeper(
        json!({"query":r#"@"Keeper 12 soil moisture" weekly"#}),
        &["Cora tracked soil moisture weekly."],
    )
    .await;
    assert_eq!(body["items"], json!([]), "{body}");
}

#[tokio::test]
async fn a_mention_prefix_keeps_the_literal_code_after_a_quoted_condition() {
    let expected = "Cora tracked soil moisture HX-9／B.";
    let body = search_keeper(
        json!({"query":r#"@Keeper 12 "soil moisture" HX-9／B"#}),
        &[expected, "Cora tracked soil moisture HX-9/B."],
    )
    .await;
    let items = body["items"].as_array().expect("sources");
    assert_eq!(items.len(), 1, "{body}");
    assert_eq!(items[0]["content"], expected);
}

#[tokio::test]
async fn unicode_space_expansion_inside_an_alias_cannot_change_a_quoted_constraint() {
    let mut client = Client::new().await;
    // NFKC expands the spacing diaeresis into a space and combining mark.
    let expected = "Cora tracked soil moisture HX-9／B.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":"Roster.","identity":{"name":"Cora","aliases":["Keeper¨12"]}},
                {"content":expected},
                {"content":"Cora tracked soil moisture HX-9/B."}
            ]}),
        )
        .await;

    let reply = client
        .call(
            "recall",
            json!({"query":r#"Keeper¨12 "soil moisture" HX-9／B"#}),
        )
        .await;
    let items = reply["structuredContent"]["items"]
        .as_array()
        .expect("sources");
    assert_eq!(items.len(), 1, "{reply}");
    assert_eq!(items[0]["content"], expected);
}

#[tokio::test]
async fn quoting_an_entire_hint_keeps_every_clue_after_alias_resolution() {
    let expected = "Cora tracked soil moisture.";
    let body = search_keeper(
        json!({"hints":r#""Keeper 12 soil moisture""#}),
        &[expected, "Cora tracked soil."],
    )
    .await;
    let items = body["items"].as_array().expect("sources");
    assert_eq!(items.len(), 1, "{body}");
    assert_eq!(items[0]["content"], expected);
}

#[tokio::test]
async fn a_stray_quote_after_a_resolved_name_does_not_make_other_marks_optional() {
    let body = search_keeper(
        json!({"query":r#"Keeper 12 "soil moisture" weekly""#}),
        &["Cora tracked soil moisture weekly."],
    )
    .await;
    assert_eq!(body["items"], json!([]), "{body}");
}

#[tokio::test]
async fn a_lone_closing_mark_preserves_the_existing_alias_lookup() {
    let expected = "Cora tracked soil moisture.";
    let body = search_keeper(json!({"query":r#"Keeper 12 soil moisture""#}), &[expected]).await;
    assert_eq!(body["items"][0]["content"], expected, "{body}");
}

#[tokio::test]
async fn name_normalization_preserves_the_literal_separator_inside_a_quoted_code() {
    let expected = "Keeper 12 soil HX-9／B.";
    let body = search_keeper(
        json!({"query":r#"Keeper 12 "soil HX-9／B""#}),
        &[expected, "Cora soil HX-9/B."],
    )
    .await;
    let items = body["items"].as_array().expect("sources");
    assert_eq!(items.len(), 1, "{body}");
    assert_eq!(items[0]["content"], expected);
}

#[tokio::test]
async fn withdrawing_a_quoted_match_invalidates_its_continuation() {
    let mut client = Client::new().await;
    let text = format!("Ferry berth survey. {}", "Detail. ".repeat(55));
    let saved = client
        .call("remember", json!({"items":[{"content":text}]}))
        .await;
    let id = &saved["structuredContent"]["results"][0]["id"];
    let page = client
        .call(
            "recall",
            json!({"query":r#"ferry "berth survey""#,"detail":"brief"}),
        )
        .await;
    let body = &page["structuredContent"];
    assert_eq!(body["items"][0]["id"], *id);
    let cursor = body["cursor"].as_str().expect("next page");
    let removed = client
        .call("retract", json!({"ids":[id],"reason":"superseded"}))
        .await;
    assert_eq!(
        removed["structuredContent"]["results"][0]["status"],
        "retracted"
    );

    let reply = client.call("recall", json!({"cursor":cursor})).await;

    assert_eq!(reply["isError"], true, "{reply}");
    assert_eq!(reply["structuredContent"]["code"], "cursor_invalidated");
}

#[tokio::test]
async fn quotes_require_all_terms_even_when_the_source_reorders_them_without_quotes() {
    let mut client = Client::new().await;
    let expected = "Roster for the mesa service valve.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":expected},
                {"content":"Mesa valve roster."},
                {"content":"Mesa service roster."},
                {"content":"Mesa valve service."}
            ]}),
        )
        .await;

    let reply = client
        .call(
            "recall",
            json!({"query":r#"mesa "valve valve service" roster"#,"include_partial":true}),
        )
        .await;

    let items = reply["structuredContent"]["items"]
        .as_array()
        .expect("sources");
    assert_eq!(items.len(), 1, "{reply}");
    assert_eq!(items[0]["content"], expected);
    assert_ne!(items[0]["partial_match"], true);
}

#[tokio::test]
async fn a_declared_alias_keeps_both_delimiters_of_a_final_quoted_condition() {
    let expected = "Cora tracked soil moisture.";
    let body = search_keeper(
        json!({"query":r#"Keeper 12 "soil moisture""#}),
        &[
            expected,
            "Cora tracked soil.",
            "Keeper 120 tracked soil moisture.",
        ],
    )
    .await;

    let items = body["items"].as_array().expect("sources");
    assert_eq!(items.len(), 1, "{body}");
    assert_eq!(items[0]["content"], expected);
}

#[tokio::test]
async fn quoted_hints_keep_the_negative_marker_and_the_complete_code_in_separate_spans() {
    let mut client = Client::new().await;
    let expected = "Плато клапан не готов реестр PV-6(2).";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":expected},
                {"content":"Плато клапан готов реестр PV-6(2)."},
                {"content":"Плато клапан не готов реестр PV-6(2)/C."},
                {"content":"Плато клапан не готов PV-6(2)."}
            ]}),
        )
        .await;

    let reply = client
        .call(
            "recall",
            json!({"hints":r#"плато клапан "не готов" "реестр PV-6(2)""#}),
        )
        .await;

    let page = &reply["structuredContent"];
    let items = page["items"].as_array().expect("sources");
    assert_eq!(items.len(), 1, "{reply}");
    assert_eq!(items[0]["content"], expected);
    assert!(
        page["limitations"]
            .as_array()
            .expect("limits")
            .contains(&json!("search_hints"))
    );
}

#[tokio::test]
async fn a_quoted_query_does_not_make_plain_hints_mandatory() {
    let mut client = Client::new().await;
    let expected = "Copper switch assembly instructions.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":expected},
                {"content":"Copper assembly inspection."},
                {"content":"Switch assembly inspection."}
            ]}),
        )
        .await;

    let reply = client
        .call(
            "recall",
            json!({"query":r#""copper switch""#,"hints":"assembly inspection"}),
        )
        .await;
    let items = reply["structuredContent"]["items"]
        .as_array()
        .expect("sources");
    assert_eq!(items.len(), 1, "{reply}");
    assert_eq!(items[0]["content"], expected);
    assert_eq!(items[0]["partial_match"], true);
}

#[tokio::test]
async fn quoted_hints_with_a_separate_required_query_keep_both_fields_mandatory() {
    let mut client = Client::new().await;
    let expected = "Pier HX-9 annual hull survey.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":expected},
                {"content":"Pier HX-9 annual hull."},
                {"content":"Pier HX-90 annual hull survey."}
            ]}),
        )
        .await;

    let reply = client
        .call(
            "recall",
            json!({"query":"HX-9","hints":r#"annual "hull survey""#}),
        )
        .await;

    let items = reply["structuredContent"]["items"]
        .as_array()
        .expect("sources");
    assert_eq!(items.len(), 1, "{reply}");
    assert_eq!(items[0]["content"], expected);
}

async fn ambiguous_name_in_prose(query: &str) {
    let mut client = Client::new().await;
    client
        .call(
            "remember",
            json!({"items":[
                {"content":"Morning roster.","identity":{"name":"Mara Hale","aliases":["Scout"]}},
                {"content":"Evening roster.","identity":{"name":"Nora Lane","aliases":["Scout"]}},
                {"content":"Night roster.","identity":{"name":"Lee Evans","aliases":["Scout Gate"]}},
                {"content":"Scout signed the gate log."}
            ]}),
        )
        .await;
    let reply = client.call("recall", json!({"query":query})).await;
    let body = &reply["structuredContent"];
    assert_eq!(body["items"], json!([]), "{body}");
    assert_eq!(
        body["subject"]["Ambiguous"]
            .as_array()
            .expect("names")
            .len(),
        2
    );
}

#[tokio::test]
async fn quoted_subject_cannot_bypass_ambiguity() {
    ambiguous_name_in_prose(r#""Scout" gate log"#).await;
}

#[tokio::test]
async fn guillemets_cannot_bypass_ambiguity() {
    ambiguous_name_in_prose("«Scout» gate log").await;
}

#[tokio::test]
async fn quoted_alias_matches_the_named_person_and_preserves_a_quoted_constraint() {
    let expected = "Cora mapped site HX-9／B.";
    let body = search_keeper(
        json!({"query":r#""Keeper 12" site "HX-9／B""#}),
        &[expected, "Cora mapped site HX-9/B."],
    )
    .await;
    assert_eq!(body["items"].as_array().unwrap().len(), 1, "{body}");
    assert_eq!(body["items"][0]["content"], expected);
}

#[tokio::test]
async fn split_name_hits_cannot_crowd_out_an_older_whole_name() {
    let mut client = Client::new().await;
    let expected = "Alice Smith signed the gate log.";
    client.call("remember", json!({"items":[
        {"content":"Morning roster.","identity":{"name":"Alice Smith","aliases":["Warden"]}},
        {"content":expected},
        {"content":"Smith signed the gate log with Alice."}
    ]})).await;
    let noise = (1..=64)
        .map(|n| json!({"content":format!("Smith signed the gate log with Alice on day {n}.")}))
        .collect::<Vec<_>>();
    let stored = client.call("remember", json!({"items":noise})).await;
    assert_eq!(
        stored["structuredContent"]["results"][63]["status"],
        "stored"
    );
    let reply = client
        .call("recall", json!({"query":"Alice Smith gate log"}))
        .await;
    let body = &reply["structuredContent"];
    assert_eq!(body["items"][0]["content"], expected, "{body}");
    assert_eq!(body["items"].as_array().unwrap().len(), 1);
}
