//! Public recall behavior over a real isolated store.
use super::Client;
use serde_json::json;

async fn require_last_independent_clue(terms: &str) {
    let mut client = Client::new().await;
    let expected = "Engines near the lighthouse.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":expected},
                {"content":"Engine and engines."},
                {"content":"The lighthouse."}
            ]}),
        )
        .await;

    let response = client.call("recall", json!({"hints":terms})).await;

    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("matching sources");
    assert_eq!(items.len(), 1, "{response}");
    assert_eq!(items[0]["content"], expected);
}

#[tokio::test]
async fn sixteen_hints_count_inflections_once_and_keep_the_final_word() {
    require_last_independent_clue(
        "engine engines orchard spindle crane alloy granite oyster walnut linen canvas pigment basalt ceramic timber lighthouse",
    )
    .await;
}

#[tokio::test]
async fn seventeen_hints_count_inflections_once_and_keep_the_final_word() {
    require_last_independent_clue(
        "engine engines orchard spindle crane alloy granite oyster walnut linen canvas pigment basalt ceramic timber shelter lighthouse",
    )
    .await;
}

#[tokio::test]
async fn recall_hints_find_a_prior_rule_without_confirming_a_proposed_value() {
    let mut client = Client::new().await;
    let prior = "Ceramics workshop reimburses studio rentals up to €80.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":prior},
                {"content":"The ceramics kiln is open until noon."}
            ]}),
        )
        .await;

    let response = client
        .call(
            "recall",
            json!({"hints":"ceramics workshop studio rentals €95 approval"}),
        )
        .await;

    let page = &response["structuredContent"];
    assert_eq!(page["items"][0]["content"], prior, "{response}");
    assert_eq!(page["items"].as_array().expect("leads").len(), 1);
    assert_eq!(page["items"][0]["partial_match"], true);
    assert_eq!(page["coverage"], "partial");
    assert!(
        page["limitations"]
            .as_array()
            .expect("limits")
            .contains(&json!("search_hints"))
    );
    assert!(
        page["guidance"]
            .as_str()
            .expect("verification")
            .contains("hints")
    );
}

#[tokio::test]
async fn recall_hints_preserve_required_subject_and_whole_identifier() {
    let mut client = Client::new().await;
    let target = "Orchid C-8 requires monthly filter cleaning.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":target},
                {"content":"Orchid C-80 requires monthly filter cleaning and a water test."},
                {"content":"Maple C-8 requires monthly filter cleaning and a water test."},
                {"content":"Orchid C 8 requires monthly filter cleaning and a water test."}
            ]}),
        )
        .await;

    let response = client
        .call(
            "recall",
            json!({
                "query":"Orchid C-8", "hints":"filter cleaning and water test"
            }),
        )
        .await;

    let body = &response["structuredContent"];
    assert_eq!(body["items"][0]["content"], target, "{response}");
    assert_eq!(
        body["items"].as_array().expect("constrained leads").len(),
        1
    );
    assert_eq!(body["items"][0]["partial_match"], true);
}

#[tokio::test]
async fn recall_hints_accept_the_declared_alias_without_admitting_a_similar_code() {
    let mut client = Client::new().await;
    let alias = "Observer 47 reviewed wetlands permits.";
    let canonical = "Mara Hale renewed wetlands permits.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":"Roster.","identity":{"name":"Mara Hale","aliases":["Observer 47"]}},
                {"content":alias}, {"content":canonical},
                {"content":"Observer 470 reviewed wetlands permits."},
                {"content":"Another team reviewed wetlands permits."}
            ]}),
        )
        .await;

    let response = client
        .call("recall", json!({"hints":"Observer 47 wetlands permits"}))
        .await;

    let body = &response["structuredContent"];
    assert_eq!(
        body["subject"]["Resolved"]["bindings"][0]["name"],
        "Mara Hale"
    );
    let found = body["items"]
        .as_array()
        .expect("leads")
        .iter()
        .map(|item| item["content"].as_str().expect("text"))
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(found, std::collections::BTreeSet::from([alias, canonical]));
}

#[tokio::test]
async fn recall_hints_rank_distinctive_terms_ahead_of_newer_generic_overlap() {
    let mut client = Client::new().await;
    let specific = "Saffron kiln temperature accepted.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":specific},
                {"content":"Workshop kiln temperature check complete."},
                {"content":"Workshop kiln temperature check pending."},
                {"content":"Workshop kiln temperature check scheduled."}
            ]}),
        )
        .await;

    let response = client
        .call(
            "recall",
            json!({
                "hints":"Saffron workshop kiln temperature check"
            }),
        )
        .await;

    assert_eq!(
        response["structuredContent"]["items"][0]["content"], specific,
        "{response}"
    );
}

#[tokio::test]
async fn adjacent_words_can_win_at_the_last_position_in_the_candidate_pool() {
    let winner = first_of_equal_support(512).await;
    assert_eq!(winner, "Lantern workshop.");
}

#[tokio::test]
async fn adjacent_words_cannot_win_from_outside_the_candidate_pool() {
    let winner = first_of_equal_support(513).await;
    assert_eq!(winner, "Lantern inspection at the workshop, shift 512.");
}

// Each note supplies both words. Recency decides admission, then the
// short adjacent phrase wins if the oldest note made the pool.
async fn first_of_equal_support(count: usize) -> String {
    let mut client = Client::new().await;
    let notes = std::iter::once(json!({"content":"Lantern workshop."}))
        .chain((1..count).map(|i| {
            json!({
                "content":format!("Lantern inspection at the workshop, shift {i}.")
            })
        }))
        .collect::<Vec<_>>();
    let mut stored = 0;
    for batch in notes.chunks(64) {
        let response = client.call("remember", json!({"items": batch})).await;
        stored += response["structuredContent"]["results"]
            .as_array()
            .expect("receipts")
            .iter()
            .filter(|item| item["status"] == "stored")
            .count();
    }
    assert_eq!(stored, count);
    let response = client
        .call(
            "recall",
            json!({"hints":"lantern workshop","detail":"overview"}),
        )
        .await;
    response["structuredContent"]["items"][0]["content"]
        .as_str()
        .expect("winner")
        .to_owned()
}

#[tokio::test]
async fn recall_hints_page_a_shortlist_without_skipping_later_sources() {
    let mut client = Client::new().await;
    let items = (0..10)
        .map(|i| json!({"content":format!("Indigo ink mixture sample {i}.")}))
        .collect::<Vec<_>>();
    let saved = client.call("remember", json!({"items":items})).await;
    let first = client
        .call(
            "recall",
            json!({"hints":"Indigo ink mixture estimate","detail":"full"}),
        )
        .await;
    let page = &first["structuredContent"];
    assert_eq!(page["items"].as_array().expect("shortlist").len(), 8);
    assert_eq!(page["next_source_offset"], 0);
    let response = client
        .call("recall", json!({"cursor":page["cursor"]}))
        .await;
    let rest = &response["structuredContent"];
    assert_eq!(rest["start_index"], 8);
    assert_eq!(rest["items"].as_array().expect("remainder").len(), 2);
    assert_eq!(
        rest["items"][0]["id"],
        saved["structuredContent"]["results"][1]["id"]
    );
    assert_eq!(
        rest["items"][1]["id"],
        saved["structuredContent"]["results"][0]["id"]
    );
    assert!(rest.get("cursor").is_none());
}

#[tokio::test]
async fn overview_page_size_is_discoverable_with_its_bounds_and_detail_requirement() {
    let tool = Client::new().await.tool("recall").await;
    let schema = &tool["inputSchema"];
    let size = &schema["properties"]["page_size"];
    assert_eq!(size["type"], "integer");
    assert_eq!(size["minimum"], 1);
    assert_eq!(size["maximum"], 64);
    let dependency = &schema["dependentSchemas"]["page_size"];
    assert_eq!(dependency["required"], json!(["detail"]));
    assert_eq!(dependency["properties"]["detail"]["const"], "overview");
}

#[tokio::test]
async fn overview_page_size_can_combine_shortlists_without_changing_their_order() {
    let mut client = Client::new().await;
    let items = (0..13)
        .map(|i| json!({"content":format!("Cobalt inspection log {i}.")}))
        .collect::<Vec<_>>();
    client.call("remember", json!({"items":items})).await;
    let search = json!({"query":"Cobalt","hints":"inspection log","detail":"overview"});
    let first = client.call("recall", search.clone()).await;
    let a = &first["structuredContent"];
    let second = client.call("recall", json!({"cursor":a["cursor"]})).await;
    let b = &second["structuredContent"];
    assert_eq!(a["items"].as_array().expect("default page").len(), 8);
    let mut expected = a["items"].as_array().expect("default page").clone();
    expected.extend_from_slice(b["items"].as_array().expect("rest"));
    assert_eq!(expected.len(), 13);

    let mut wide = search;
    wide["snapshot"] = a["snapshot"].clone();
    wide["page_size"] = json!(16);
    let response = client.call("recall", wide).await;
    let page = &response["structuredContent"];
    assert_eq!(page["items"], json!(expected), "{page}");
    assert_eq!(page["snapshot"], a["snapshot"]);
    assert!(page.get("cursor").is_none());
    assert_eq!(page["coverage"], "partial");
    assert!(
        page["limitations"]
            .as_array()
            .expect("limits")
            .contains(&json!("search_hints"))
    );
}

#[tokio::test]
async fn overview_page_size_survives_the_cursor_and_keeps_unavailable_positions() {
    let mut client = Client::new().await;
    let saved = client
        .call(
            "remember",
            json!({"items":[{"content":"Wind speed check."}]}),
        )
        .await;
    let id = &saved["structuredContent"]["results"][0]["id"];
    let absent = format!("src_v1_{}", "a".repeat(32));
    let first = client
        .call(
            "recall",
            json!({
                "ids":[id,id,absent,id,id],"detail":"overview","page_size":2
            }),
        )
        .await;
    let a = &first["structuredContent"];
    assert_eq!(a["next_source_offset"], 0);
    let second = client.call("recall", json!({"cursor":a["cursor"]})).await;
    let page = &second["structuredContent"];
    assert_eq!(page["start_index"], 2);
    assert_eq!(page["snapshot"], a["snapshot"]);
    assert_eq!(page["items"].as_array().expect("page").len(), 2);
    assert_eq!(page["items"][0], json!({"status":"unavailable"}));
    assert_eq!(page["items"][1]["id"], *id);
    assert_eq!(page["next_source_offset"], 0);
}

#[tokio::test]
async fn overview_page_size_preserves_the_byte_limit_before_the_requested_count() {
    let mut client = Client::new().await;
    let saved = client
        .call(
            "remember",
            json!({
                "items":[{"content":"🧭".repeat(301)}]
            }),
        )
        .await;
    let id = &saved["structuredContent"]["results"][0]["id"];
    let response = client
        .call(
            "recall",
            json!({
                "ids":vec![id;64], "detail":"overview", "page_size":64
            }),
        )
        .await;
    let page = &response["structuredContent"];
    let shown = page["items"].as_array().expect("bounded page").len();
    assert!((1..64).contains(&shown));
    assert!(page.to_string().len() <= 32 * 1024);
    assert_eq!(page["items"][shown - 1]["preview_offset"], 0);
    assert_eq!(page["next_source_offset"], 0);
    let resumed = client
        .call("recall", json!({"cursor":page["cursor"]}))
        .await;
    assert_eq!(resumed["structuredContent"]["start_index"], shown);
}

#[tokio::test]
async fn overview_page_size_rejects_non_overview_requests() {
    let mut client = Client::new().await;
    let err = client
        .call("recall", json!({"hints":"ice coverage","page_size":12}))
        .await;
    assert_eq!(err["structuredContent"]["field"], "page_size");
}

#[tokio::test]
async fn overview_page_size_cannot_exceed_the_selection_bound() {
    let mut client = Client::new().await;
    let err = client
        .call(
            "recall",
            json!({"query":"ice","detail":"overview","page_size":65}),
        )
        .await;
    assert_eq!(err["structuredContent"]["field"], "page_size");
}

#[tokio::test]
async fn overview_page_size_cannot_issue_a_cursor_without_progress() {
    let mut client = Client::new().await;
    let err = client
        .call(
            "recall",
            json!({"query":"ice","detail":"overview","page_size":0}),
        )
        .await;
    assert_eq!(err["structuredContent"]["field"], "page_size");
}

#[tokio::test]
async fn recall_hints_prefer_a_focused_entry_to_a_long_passing_mention() {
    let mut client = Client::new().await;
    let focused = "Basalt glaze requires slow cooling.";
    let broad = format!(
        "{} Basalt glaze requires slow cooling.",
        "Workshop staff rotas and timetables. ".repeat(24)
    );
    client
        .call(
            "remember",
            json!({"items":[{"content":focused},{"content":broad}]}),
        )
        .await;

    let response = client
        .call("recall", json!({"hints":"basalt glaze cooling schedule"}))
        .await;

    assert_eq!(
        response["structuredContent"]["items"][0]["content"], focused,
        "{response}"
    );
}

#[tokio::test]
async fn recall_hints_can_find_a_dated_note_without_a_date_in_its_text() {
    let mut client = Client::new().await;
    let original = "Climbing gym waiver renewed.";
    let other = "Climbing gym waiver filed.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":original,"observed_at":"2020-06-11T19:00:00Z"},
                {"content":other,"observed_at":"2021-06-11T19:00:00Z"}
            ]}),
        )
        .await;

    let response = client
        .call(
            "recall",
            json!({"hints":"June 11, 2020 climbing gym waiver"}),
        )
        .await;

    let page = &response["structuredContent"];
    assert_eq!(page["items"][0]["content"], original, "{response}");
    assert_eq!(page["items"][1]["content"], other);
    assert!(page.get("window").is_none());
    assert_eq!(page["items"][0]["partial_match"], true);
}

#[tokio::test]
async fn recall_hints_handle_a_lone_code_without_matching_its_parts() {
    let mut client = Client::new().await;
    let note = "Reserve enclosure K-71 for the transfer.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":note},
                {"content":"Reserve enclosure K 71 for the transfer."},
                {"content":"Reserve enclosure K-710 for the transfer."}
            ]}),
        )
        .await;

    let response = client.call("recall", json!({"hints":"K-71"})).await;

    let page = &response["structuredContent"];
    assert_eq!(page["items"][0]["content"], note, "{response}");
    assert_eq!(page["items"].as_array().expect("leads").len(), 1);
    assert_eq!(page["items"][0]["partial_match"], true);
}

#[tokio::test]
async fn recall_hints_literal_does_not_count_parts_of_one_identifier_as_two_words() {
    let mut client = Client::new().await;
    let source = "Pallet EAST-BAY-17 arrived.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":source},
                {"content":"Pallet EAST-BAY-170 arrived."},
                {"content":"East bay has 17 pallets."}
            ]}),
        )
        .await;

    let response = client.call("recall", json!({"hints":"EAST-BAY-17"})).await;

    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("leads");
    assert_eq!(items.len(), 1, "{response}");
    assert_eq!(items[0]["content"], source);
}

#[tokio::test]
async fn recall_hints_composite_code_and_one_word_find_a_note_before_an_amount_changed() {
    let mut client = Client::new().await;
    let source = "Rental (EU-7A) cost £42.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":source},
                {"content":"Rental EU-7A0 cost £42."},
                {"content":"Rental EU 7A cost £42."},
                {"content":"Rental cost £68."},
                {"content":"EU-7A cleared the queue."}
            ]}),
        )
        .await;

    let response = client
        .call("recall", json!({"hints":"rental eu-7a £68"}))
        .await;

    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("leads");
    assert_eq!(items.len(), 1, "{response}");
    assert_eq!(items[0]["content"], source);
    assert_eq!(items[0]["partial_match"], true);
}

#[tokio::test]
async fn recall_hints_composite_code_supports_one_of_several_words_but_not_its_own_parts() {
    let mut client = Client::new().await;
    let source = "Двигатель СК-7/4 передан в цех.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":source},
                {"content":"Двигатель СК-7/40 отправлен."},
                {"content":"Двигатель СК 7/4 установлен."},
                {"content":"СК-7/4 в резерве."}
            ]}),
        )
        .await;

    let response = client
        .call("recall", json!({"hints":"двигатель ск-7/4 замена"}))
        .await;

    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("leads");
    assert_eq!(items.len(), 1, "{response}");
    assert_eq!(items[0]["content"], source);
}

#[tokio::test]
async fn recall_hints_composite_code_cannot_supply_a_word_by_repeating_it() {
    let mut client = Client::new().await;
    client
        .call(
            "remember",
            json!({"items":[{"content":"Part K7 retained."}]}),
        )
        .await;

    let response = client
        .call("recall", json!({"hints":"K7 K7 invoice"}))
        .await;

    assert_eq!(
        response["structuredContent"]["items"],
        json!([]),
        "{response}"
    );
}

#[tokio::test]
async fn recall_hints_composite_rule_does_not_elevate_plain_values_or_dates_to_words() {
    let mut client = Client::new().await;
    client
        .call(
            "remember",
            json!({"items":[
                {"content":"Turbine inspection 2024-07-26."},
                {"content":"Turbine output +15%."}
            ]}),
        )
        .await;

    let response = client
        .call(
            "recall",
            json!({"hints":"turbine +15% 2024-07-26 warranty"}),
        )
        .await;

    assert_eq!(
        response["structuredContent"]["items"],
        json!([]),
        "{response}"
    );
}

#[tokio::test]
async fn recall_hints_literal_keeps_a_known_code_when_a_proposed_amount_is_new() {
    let mut client = Client::new().await;
    let source = "West workshop K-12 reimbursement €70.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":source},
                {"content":"West workshop K-13 reimbursement €70."},
                {"content":"West workshop K-120 reimbursement €70."}
            ]}),
        )
        .await;

    let response = client
        .call(
            "recall",
            json!({"hints":"west workshop K-12 reimbursement €95"}),
        )
        .await;

    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("leads");
    assert_eq!(items[0]["content"], source, "{response}");
    assert_eq!(items[0]["partial_match"], true);
    assert_eq!(items.len(), 3);
}

#[tokio::test]
async fn recall_hints_literal_still_distinguishes_records_in_the_same_period() {
    let mut client = Client::new().await;
    let source = "Проверка насоса Т-7 завершена.";
    let when = "2021-06-11T19:00:00Z";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":source, "observed_at":when},
                {"content":"Проверка насоса Т-8 завершена.", "observed_at":when}
            ]}),
        )
        .await;

    let response = client
        .call("recall", json!({"hints":"проверка насоса Т-7 2021-06-11"}))
        .await;

    assert_eq!(
        response["structuredContent"]["items"][0]["content"], source,
        "{response}"
    );
}

#[tokio::test]
async fn recall_hints_reward_the_whole_value_and_keep_other_amounts_as_leads() {
    let mut client = Client::new().await;
    let original = "Chamber humidity reading 45%.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":original},
                {"content":"Chamber humidity reading 145%."},
                {"content":"Chamber humidity reading 45."},
                {"content":"Chamber humidity reading -45%."}
            ]}),
        )
        .await;

    let response = client
        .call("recall", json!({"hints":"chamber humidity 45%"}))
        .await;

    let page = &response["structuredContent"];
    assert_eq!(page["items"][0]["content"], original, "{response}");
    assert_eq!(page["items"].as_array().expect("leads").len(), 4);
    assert_eq!(page["coverage"], "partial");
}

#[tokio::test]
async fn recall_hints_hide_a_summary_if_an_ancestor_is_withdrawn_after_the_snapshot() {
    let mut client = Client::new().await;
    let original = client
        .call("remember", json!({"items":[{"content":"Log entry."}]}))
        .await;
    let id = &original["structuredContent"]["results"][0]["id"];
    let copied = client
        .call(
            "remember",
            json!({"items":[{"content":"Reviewed log.","based_on":[id]}]}),
        )
        .await;
    let copy_id = &copied["structuredContent"]["results"][0]["id"];
    let summary = "Toolroom sawdust collection instructions.";
    client
        .call(
            "remember",
            json!({"items":[{"content":summary,"based_on":[copy_id]}]}),
        )
        .await;
    let hints = "toolroom sawdust disposal";
    let initial = client.call("recall", json!({"hints":hints})).await;
    assert_eq!(
        initial["structuredContent"]["items"][0]["content"], summary,
        "{initial}"
    );
    client
        .call("retract", json!({"ids":[id],"reason":"superseded"}))
        .await;

    let response = client
        .call(
            "recall",
            json!({
                "hints":hints,"snapshot":initial["structuredContent"]["snapshot"]
            }),
        )
        .await;

    assert_eq!(
        response["structuredContent"]["items"],
        json!([]),
        "{response}"
    );
}

#[tokio::test]
async fn recall_hints_do_not_drop_a_negation_to_match_an_affirmation() {
    let mut client = Client::new().await;
    client
        .call(
            "remember",
            json!({"items":[
                {"content":"Visitors may feed otters."},
                {"content":"Visitors may not feed otters."}
            ]}),
        )
        .await;

    let response = client
        .call("recall", json!({"hints":"visitors not feed otters"}))
        .await;

    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("leads");
    assert_eq!(items.len(), 1, "{response}");
    assert_eq!(items[0]["content"], "Visitors may not feed otters.");
}

#[tokio::test]
async fn recall_hints_keep_constraints_when_only_a_code_is_supplied_as_a_clue() {
    let mut client = Client::new().await;
    let note = "Reserve enclosure K-71 for the transfer.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":note},
                {"content":"Reserve enclosure K-710 for the transfer."},
                {"content":"Close gate K-71."}
            ]}),
        )
        .await;

    let response = client
        .call("recall", json!({"query":"enclosure","hints":"K-71"}))
        .await;

    let page = &response["structuredContent"];
    assert_eq!(
        page["items"].as_array().expect("leads").len(),
        1,
        "{response}"
    );
    assert_eq!(page["items"][0]["content"], note);
}

#[tokio::test]
async fn recall_hints_rank_only_with_evidence_visible_on_the_requested_snapshot() {
    let mut client = Client::new().await;
    client
        .call(
            "remember",
            json!({"items":[
                {"content":"Topaz plinth near gallery."},
                {"content":"Sandalwood plinth near gallery."}
            ]}),
        )
        .await;
    let hints = "topaz sandalwood plinth gallery";
    let initial = client.call("recall", json!({"hints":hints})).await;
    let page = &initial["structuredContent"];
    assert_eq!(page["items"].as_array().expect("leads").len(), 2);
    client
        .call(
            "remember",
            json!({"items":[
                {"content":"Sandalwood plinth material in gallery."},
                {"content":"Sandalwood plinth design in gallery."}
            ]}),
        )
        .await;

    let response = client
        .call("recall", json!({"hints":hints,"snapshot":page["snapshot"]}))
        .await;

    assert_eq!(
        response["structuredContent"]["items"], page["items"],
        "{response}"
    );
}

#[tokio::test]
async fn recall_hints_with_one_analyzed_word_fall_back_to_the_full_numeric_match() {
    let mut client = Client::new().await;
    let target = "Recycling target set at 60%.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":target},
                {"content":"We recycle 70%."},
                {"content":"Recycling targets affect 60 buildings."}
            ]}),
        )
        .await;

    let response = client
        .call("recall", json!({"hints":"recycle recycling 60%"}))
        .await;

    assert_ne!(response["isError"], true, "{response}");
    let page = &response["structuredContent"];
    let [hit] = page["items"].as_array().expect("leads").as_slice() else {
        panic!("one match expected: {response}")
    };
    assert_eq!(hit["content"], target);
    assert_eq!(hit["partial_match"], true);
}

#[tokio::test]
async fn recall_hints_do_not_turn_a_place_name_into_a_conjunction() {
    let mut client = Client::new().await;
    let target = "Andes expedition guide.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":target},
                {"content":"Polar expedition clothing and provisions."}
            ]}),
        )
        .await;

    let response = client
        .call("recall", json!({"hints":"Andes expedition"}))
        .await;

    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("leads");
    assert_eq!(items.len(), 1, "{response}");
    assert_eq!(items[0]["content"], target, "{response}");
}

#[tokio::test]
async fn recall_hints_use_the_same_stem_as_the_index_for_a_title_ending_in_s() {
    let mut client = Client::new().await;
    let target = "Cosmos archive.";
    client
        .call(
            "remember",
            json!({"items":[{"content":target},{"content":"Cosmo archive."}]}),
        )
        .await;

    let response = client
        .call("recall", json!({"query":"archive","hints":"Cosmos"}))
        .await;

    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("leads");
    assert_eq!(items.len(), 1, "{response}");
    assert_eq!(items[0]["content"], target, "{response}");
}

#[tokio::test]
async fn recall_hints_check_the_full_text_when_russian_forms_share_a_stem() {
    let mut client = Client::new().await;
    let target = "Осмотр насосов назначен на 12 марта.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":target},
                {"content":"Насос заменили 14 марта."}
            ]}),
        )
        .await;

    let response = client
        .call("recall", json!({"hints":"насос насосов 12"}))
        .await;

    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("leads");
    assert_eq!(items.len(), 1, "{response}");
    assert_eq!(items[0]["content"], target);
}

#[tokio::test]
async fn recall_hints_allow_a_whole_code_to_support_one_stem_with_two_spellings() {
    let mut client = Client::new().await;
    let target = "Насос ДТ-12 установлен.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":target},
                {"content":"Для насосов ДТ-123 требуется осмотр."}
            ]}),
        )
        .await;

    let response = client
        .call("recall", json!({"hints":"насос насосов ДТ-12 75%"}))
        .await;

    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("leads");
    assert_eq!(items.len(), 1, "{response}");
    assert_eq!(items[0]["content"], target);
}

#[tokio::test]
async fn recall_hints_do_not_count_an_inflection_as_a_second_clue() {
    let mut client = Client::new().await;
    client
        .call(
            "remember",
            json!({"items":[{"content":"Planter stored in the barn."}]}),
        )
        .await;

    let response = client
        .call("recall", json!({"hints":"planter planter planters basalt"}))
        .await;

    assert_eq!(
        response["structuredContent"]["items"],
        json!([]),
        "{response}"
    );
}

#[tokio::test]
async fn recall_hints_do_not_mix_with_query_expansion() {
    let mut client = Client::new().await;

    let response = client
        .call(
            "recall",
            json!({
                "query":"station","hints":"rainfall meter","include_partial":false
            }),
        )
        .await;

    assert_eq!(
        response["structuredContent"]["field"], "include_partial",
        "{response}"
    );
}

#[tokio::test]
async fn recall_hints_share_one_byte_budget_with_mandatory_terms() {
    let mut client = Client::new().await;

    let response = client
        .call(
            "recall",
            json!({
                "query":"маршрут","hints":"я".repeat(2048)
            }),
        )
        .await;

    assert_eq!(response["isError"], true, "{response}");
}

#[tokio::test]
async fn recall_hints_overview_keeps_the_required_identifier_in_view() {
    let mut client = Client::new().await;
    let note = format!(
        "Toolbox inspection field logs from 1987. {} Station V-37 inspection complete.",
        "Other work. ".repeat(90)
    );
    client
        .call("remember", json!({"items":[{"content":note}]}))
        .await;

    let response = client
        .call(
            "recall",
            json!({
                "query":"V-37","hints":"toolbox inspection field logs 1987","detail":"overview"
            }),
        )
        .await;

    let item = &response["structuredContent"]["items"][0];
    assert!(
        item["content"].as_str().expect("excerpt").contains("V-37"),
        "{response}"
    );
    assert!(item["preview_offset"].as_u64().expect("offset") > 0);
}

#[tokio::test]
async fn recall_hints_need_independent_support_beyond_the_required_term() {
    let mut client = Client::new().await;
    let valid = "Botanist runs the seed archive.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":valid},{"content":"Botanist gave a talk."}
            ]}),
        )
        .await;

    let response = client
        .call(
            "recall",
            json!({"query":"botanist","hints":"botanists archive shelves"}),
        )
        .await;

    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("leads");
    assert_eq!(items.len(), 1, "{response}");
    assert_eq!(items[0]["content"], valid);
}

#[tokio::test]
async fn recall_hints_with_a_required_subject_need_a_word_outside_the_optional_code() {
    let mut client = Client::new().await;
    let independent = "Склад. Проверка контуров:(КОНТУР-112),готово.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":"Склад Контур-112 Контур-112."},
                {"content":"Склад. Тип:(Контур-112),получен."},
                {"content":independent},
                {"content":"План осмотра контура."}
            ]}),
        )
        .await;

    let response = client
        .call(
            "recall",
            json!({"query":"склад","hints":"контур Контур-112 план"}),
        )
        .await;

    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("constrained leads");
    assert_eq!(items.len(), 1, "{response}");
    assert_eq!(items[0]["content"], independent);
    assert_eq!(items[0]["partial_match"], true);
}

#[tokio::test]
async fn recall_hints_with_a_resolved_subject_need_a_word_outside_the_optional_code() {
    let mut client = Client::new().await;
    let invoice = "Mara Hale NORTH-A1 invoice.";
    let direction = "Keeper north terminal.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":"Roster.","identity":{"name":"Mara Hale","aliases":["Keeper"]}},
                {"content":"Keeper NORTH-A1."},
                {"content":"Mara Hale NORTH-A1 NORTH-A1."},
                {"content":invoice},
                {"content":direction},
                {"content":"Another team filed the NORTH-A1 invoice."}
            ]}),
        )
        .await;

    let response = client
        .call("recall", json!({"hints":"Keeper north NORTH-A1 invoice"}))
        .await;

    let body = &response["structuredContent"];
    assert_eq!(
        body["subject"]["Resolved"]["bindings"][0]["name"],
        "Mara Hale"
    );
    let found = body["items"]
        .as_array()
        .expect("named leads")
        .iter()
        .map(|item| item["content"].as_str().expect("text"))
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        found,
        std::collections::BTreeSet::from([invoice, direction])
    );
}

#[tokio::test]
async fn recall_hints_compare_adjacent_words_at_the_end_of_long_sources() {
    let mut client = Client::new().await;
    // Same words, length and frequencies. Only the older source has the
    // requested phrase, after many thousands of unrelated tokens.
    let prefix = "elm ".repeat(10_000);
    let saved = client
        .call(
            "remember",
            json!({"items":[
                {"content":format!("{prefix}Birch Harbor closes.")},
                {"content":format!("{prefix}Harbor closes Birch.")}
            ]}),
        )
        .await;
    let receipts = &saved["structuredContent"]["results"];
    assert_eq!(receipts[0]["status"], "stored");
    assert_eq!(receipts[1]["status"], "stored");

    let response = client
        .call(
            "recall",
            json!({"hints":"Birch Harbor","detail":"overview"}),
        )
        .await;

    let items = response["structuredContent"]["items"]
        .as_array()
        .unwrap_or_else(|| panic!("expected a page, got {response}"));
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["id"], receipts[0]["id"]);
    assert_eq!(items[1]["id"], receipts[1]["id"]);
}

// Equal term frequencies and lengths. Only a genuine pair should put
// the older record ahead of the newer one.
async fn assert_phrase_first(args: serde_json::Value, earlier: &str, later: &str) {
    let mut client = Client::new().await;
    client
        .call(
            "remember",
            json!({"items":[{"content":earlier}, {"content":later}]}),
        )
        .await;

    let response = client.call("recall", args).await;

    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("search results");
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["content"], earlier);
    assert_eq!(items[1]["content"], later);
}

#[tokio::test]
async fn recall_hints_phrase_preserves_a_repeated_word_in_a_second_pair() {
    assert_phrase_first(
        json!({"hints":"garden gate garden hose"}),
        "Gate metal garden hose.",
        "Garden metal gate hose.",
    )
    .await;
}

#[tokio::test]
async fn recall_hints_phrase_keeps_the_positions_of_inflected_words() {
    assert_phrase_first(
        json!({"hints":"маршрут поезд маршрута график"}),
        "Поезд новый маршрут график.",
        "Маршрут новый поезд график.",
    )
    .await;
}

#[tokio::test]
async fn recall_hints_phrase_cannot_bridge_a_required_term() {
    assert_phrase_first(
        json!({"query":"pier", "hints":"wave pier height alert"}),
        "Pier height alert spare wave.",
        "Pier wave height spare alert.",
    )
    .await;
}

#[tokio::test]
async fn recall_hints_phrase_cannot_bridge_a_numeric_value() {
    assert_phrase_first(
        json!({"hints":"cabin 1985 heating repair"}),
        "Heating repair wood cabin.",
        "Cabin heating wood repair.",
    )
    .await;
}

#[tokio::test]
async fn recall_hints_phrase_counts_a_repeated_pair_once() {
    assert_phrase_first(
        json!({"hints":"red mill red mill red mill red mill pine crane"}),
        "Mill pine crane dry red.",
        "Red mill crane pine dry.",
    )
    .await;
}

#[tokio::test]
async fn recall_hints_prefer_an_intact_name_over_the_same_words_apart() {
    let mut client = Client::new().await;
    let original = "Willow Bend trail closes today.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":original},
                {"content":"Bend closes Willow trail today."}
            ]}),
        )
        .await;

    let response = client
        .call("recall", json!({"hints":"Willow Bend trail"}))
        .await;

    let page = &response["structuredContent"];
    assert_eq!(page["items"][0]["content"], original, "{response}");
    assert_eq!(page["items"].as_array().expect("leads").len(), 2);
}

#[tokio::test]
async fn recall_hints_literal_preserves_signs_and_units_in_surrounding_punctuation() {
    let mut client = Client::new().await;
    let source = "Samples lab reading (-8°C).";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":source},
                {"content":"Samples lab reading 8°C."},
                {"content":"Samples lab reading -8°F."},
                {"content":"Samples lab reading -8°C/kg."}
            ]}),
        )
        .await;

    let response = client
        .call("recall", json!({"hints":"samples lab reading -8°c +2°C"}))
        .await;

    let first = &response["structuredContent"]["items"][0];
    assert_eq!(first["content"], source, "{response}");
    assert_eq!(first["partial_match"], true);
}

#[tokio::test]
async fn recall_hints_literal_values_cannot_replace_the_required_subject() {
    let mut client = Client::new().await;
    let source = "Marsh sensor M-42 reads 28%.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":source},
                {"content":"Marsh sensor M-420 reads 46%."},
                {"content":"Estuary sensor M-42 reads 46%."}
            ]}),
        )
        .await;

    let response = client
        .call("recall", json!({"query":"Marsh M-42","hints":"sensor 46%"}))
        .await;

    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("leads");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["content"], source);
}

#[tokio::test]
async fn recall_hints_after_partial_results_keep_the_original_constraints_explicit() {
    let mut client = Client::new().await;
    client.call(
        "remember",
        json!({"items":[{"content":"Courtyard garden irrigation follows the seasonal schedule."}]}),
    ).await;

    let response = client
        .call(
            "recall",
            json!({"query":"Courtyard garden irrigation maintenance exception"}),
        )
        .await;

    let body = &response["structuredContent"];
    assert_eq!(body["items"][0]["partial_match"], true, "{response}");
    let advice = body["guidance"].as_str().expect("partial-match guidance");
    assert!(
        advice.contains("hints alone")
            && advice.contains("optional")
            && advice.contains("required")
            && advice.contains("query"),
        "{advice}"
    );
    assert!(
        advice.contains("snapshot") && advice.contains("window"),
        "{advice}"
    );
}

#[tokio::test]
async fn recall_hints_are_discoverable_after_an_overconstrained_search() {
    let mut client = Client::new().await;
    let tool = client.tool("recall").await;
    let input = &tool["inputSchema"];
    assert_eq!(input["properties"]["hints"]["type"], "string");
    assert_eq!(
        input["dependentSchemas"]["include_partial"]["not"]["required"],
        json!(["hints"])
    );
    assert!(
        tool["description"]
            .as_str()
            .expect("recall description")
            .contains("hints")
    );

    let response = client
        .call("recall", json!({"query":"foundry transit cost 83"}))
        .await;

    let guidance = response["structuredContent"]["guidance"]
        .as_str()
        .expect("next steps");
    assert!(
        guidance.contains("hints") && guidance.contains("required"),
        "{guidance}"
    );
}

#[tokio::test]
async fn recall_hints_recognize_a_whole_code_inside_attached_brackets() {
    let mut client = Client::new().await;
    let source = "Pump type:(MX-81),position:right.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":source},
                {"content":"Pump type:(MX-811),position:left."},
                {"content":"Pump type:(MX-81/A),position:left."},
                {"content":"Pump type:(-MX-81),position:left."},
                {"content":"Pump type:MX-81,position:left."},
                {"content":"Pump suffix)MX-81 disconnected."},
                {"content":"Pump MX-81(extension) disconnected."}
            ]}),
        )
        .await;

    let response = client
        .call("recall", json!({"hints":"pump MX-81 transport"}))
        .await;

    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("items");
    assert_eq!(items.len(), 1, "{response}");
    assert_eq!(items[0]["content"], source);
    assert_eq!(items[0]["partial_match"], true);
}

#[tokio::test]
async fn recall_hints_respect_an_internal_quote_in_a_delimited_identifier() {
    let mut client = Client::new().await;
    let source = "Двигатель артикул=«КБ'7»,проверен.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":source},
                {"content":"Двигатель артикул=«КБ'70»,исправен."},
                {"content":"Двигатель артикул=«КБ 7»,исправен."}
            ]}),
        )
        .await;

    let response = client
        .call("recall", json!({"hints":"двигатель кб'7 гарантия"}))
        .await;

    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("items");
    assert_eq!(items.len(), 1, "{response}");
    assert_eq!(items[0]["content"], source);
}

#[tokio::test]
async fn recall_hints_rank_a_quoted_measurement_without_losing_its_sign_or_unit() {
    let mut client = Client::new().await;
    let source = "Laboratory freezer log reading=\"-8°C\",valid.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":source},
                {"content":"Laboratory freezer log reading=\"8°C\",valid."},
                {"content":"Laboratory freezer log reading=\"-8°C/h\",valid."}
            ]}),
        )
        .await;

    let response = client
        .call("recall", json!({"hints":"laboratory freezer reading -8°c"}))
        .await;

    assert_eq!(
        response["structuredContent"]["items"][0]["content"], source,
        "{response}"
    );
}

#[tokio::test]
async fn recall_hints_find_independent_words_across_uneven_groups_and_reject_one_stem() {
    let mut client = Client::new().await;
    client
        .call(
            "remember",
            json!({"items":[
                {"content":"Lantern workshop."},
                {"content":"Lantern copper."},
                {"content":"Lantern boxes."},
                {"content":"Lantern autumn."},
                {"content":"Workshop boxes."},
                {"content":"Box boxes."},
                {"content":"Unlit lantern."}
            ]}),
        )
        .await;

    let response = client
        .call(
            "recall",
            json!({"hints":"lantern workshop copper autumn box boxes"}),
        )
        .await;

    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("items");
    let found = items
        .iter()
        .map(|item| item["content"].as_str().expect("source"))
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        found,
        std::collections::BTreeSet::from([
            "Lantern workshop.",
            "Lantern copper.",
            "Lantern boxes.",
            "Lantern autumn.",
            "Workshop boxes."
        ])
    );
}

#[tokio::test]
async fn recall_hints_read_a_code_in_unicode_brackets_from_the_search_text() {
    let mut client = Client::new().await;
    let source = "Compressor HX-51 serviced.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":source},
                {"content":"Compressor HX-510 serviced."},
                {"content":"Compressor HX-51/A serviced."},
                {"content":"Compressor HX 51 serviced."}
            ]}),
        )
        .await;

    let response = client
        .call("recall", json!({"hints":"Compressor 「HX-51」 adjustment"}))
        .await;

    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("items");
    assert_eq!(items.len(), 1, "{response}");
    assert_eq!(items[0]["content"], source);
    assert_eq!(items[0]["partial_match"], true);
}

#[tokio::test]
async fn recall_hints_keep_alternative_code_spellings_or_two_independent_words() {
    let mut client = Client::new().await;
    let first = "Cable model:(K7٢),ready.";
    let second = "Cable model:(Q-446/2),ready.";
    let words = "Cable assembly confirmed.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":first},
                {"content":second},
                {"content":words},
                {"content":"Cable model:(K72),ready."},
                {"content":"Cable model:(Q-446/20),ready."},
                {"content":"K7٢ Q-446/2 shipment."}
            ]}),
        )
        .await;
    let response = client
        .call("recall", json!({"hints":"cable assembly K7٢ Q-446/2"}))
        .await;
    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("items");
    let mut texts: Vec<_> = items
        .iter()
        .map(|item| item["content"].as_str().expect("text"))
        .collect();
    texts.sort_unstable();
    let mut expected = [first, second, words];
    expected.sort_unstable();
    assert_eq!(texts, expected);
}

#[tokio::test]
async fn topical_code_delimiters_keep_the_full_suffix_in_an_attached_field() {
    let mut client = Client::new().await;
    let source = "Coupler model:(TS-9(4)),closed.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":source},
                {"content":"Coupler model:(TS-9(4)0),closed."},
                {"content":"Coupler model:(TS-9(4)/B),closed."}
            ]}),
        )
        .await;

    let response = client
        .call("recall", json!({"hints":"coupler TS-9(4) inspection"}))
        .await;

    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("items");
    assert_eq!(items.len(), 1, "{response}");
    assert_eq!(items[0]["content"], source);
    assert_eq!(items[0]["partial_match"], true);
}

#[tokio::test]
async fn topical_code_delimiters_keep_a_bracketed_prefix_with_its_identifier() {
    let mut client = Client::new().await;
    let source = "Relay [AC]M-7 connected.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":source},
                {"content":"Relay (AC]M-7 connected."},
                {"content":"Relay AC]M-7 connected."},
                {"content":"Relay (X[AC]M-7) connected."}
            ]}),
        )
        .await;

    let response = client
        .call("recall", json!({"hints":"relay 【[AC]M-7】 voltage"}))
        .await;

    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("items");
    assert_eq!(items.len(), 1, "{response}");
    assert_eq!(items[0]["content"], source);
}

#[tokio::test]
async fn recall_hints_need_a_word_outside_the_matching_code() {
    let mut client = Client::new().await;
    let independent = "East terminal handles EAST-BAY-17.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":"EAST-BAY-17 in storage."},
                {"content":independent},
                {"content":"EAST-BAY-17 EAST-BAY-17 repeated."}
            ]}),
        )
        .await;

    let response = client
        .call("recall", json!({"hints":"east EAST-BAY-17 invoice"}))
        .await;

    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("leads");
    assert_eq!(items.len(), 1, "{response}");
    assert_eq!(items[0]["content"], independent);
}

#[tokio::test]
async fn recall_hints_do_not_count_both_halves_of_the_matching_code() {
    let mut client = Client::new().await;
    let independent = "East bay is closed.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":"Model:(EAST-BAY-17),ready."},
                {"content":independent}
            ]}),
        )
        .await;

    let response = client
        .call("recall", json!({"hints":"east bay EAST-BAY-17"}))
        .await;

    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("leads");
    assert_eq!(items.len(), 1, "{response}");
    assert_eq!(items[0]["content"], independent);
}

#[tokio::test]
async fn recall_hints_keep_an_independent_inflection_beside_the_matching_code() {
    let mut client = Client::new().await;
    let independent = "Проверка контуров:(КОНТУР-112),готово.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":"Объект:(Контур-112),готово."},
                {"content":independent}
            ]}),
        )
        .await;

    let response = client
        .call("recall", json!({"hints":"контур Контур-112 план"}))
        .await;

    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("leads");
    assert_eq!(items.len(), 1, "{response}");
    assert_eq!(items[0]["content"], independent);
}

#[tokio::test]
async fn recall_hints_strip_overlapping_codes_without_leaving_a_fragment_as_a_word() {
    let mut client = Client::new().await;
    let independent = "North platform with A1, later NORTH-A1.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":"A1 and NORTH-A1."},
                {"content":"NORTH-A1 and A1."},
                {"content":independent}
            ]}),
        )
        .await;

    let response = client
        .call("recall", json!({"hints":"north A1 NORTH-A1 train"}))
        .await;

    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("leads");
    assert_eq!(items.len(), 1, "{response}");
    assert_eq!(items[0]["content"], independent);
}

#[tokio::test]
async fn recall_hints_do_not_split_a_longer_code_to_manufacture_a_word() {
    let mut client = Client::new().await;
    let independent = "North platform has A1, NORTH-A1 and NORTHA1.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":"In stock: NORTH-A1 A1 NORTHA1."},
                {"content":independent}
            ]}),
        )
        .await;

    let response = client
        .call("recall", json!({"hints":"north A1 NORTH-A1 train"}))
        .await;

    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("leads");
    assert_eq!(items.len(), 1, "{response}");
    assert_eq!(items[0]["content"], independent);
}

#[tokio::test]
async fn recall_hints_repeated_adjacent_codes_cannot_supply_a_separate_word() {
    let mut client = Client::new().await;
    client
        .call(
            "remember",
            json!({"items":[{"content":"EAST-BAY-17 EAST-BAY-17 EAST-BAY-17 EAST-BAY-17."}]}),
        )
        .await;

    let response = client
        .call("recall", json!({"hints":"east EAST-BAY-17 invoice"}))
        .await;

    assert_eq!(
        response["structuredContent"]["items"],
        json!([]),
        "{response}"
    );
}

#[tokio::test]
async fn ambiguous_discovery_asks_which_identity_before_changing_the_clues() {
    let mut client = Client::new().await;
    client.call("remember", json!({"items":[
        {"content":"Morning roster.","identity":{"name":"Mara Hale","aliases":["Keeper 12"]}},
        {"content":"Evening roster.","identity":{"name":"Nora Lane","aliases":["Keeper 12"]}},
        {"content":"Keeper 12 signed the gate log."}
    ]})).await;

    let response = client
        .call("recall", json!({"query":"Keeper 12","hints":"gate log"}))
        .await;

    let body = &response["structuredContent"];
    assert_eq!(body["items"], json!([]), "{body}");
    assert_eq!(
        body["subject"]["Ambiguous"]
            .as_array()
            .expect("identities")
            .len(),
        2
    );
    let guidance = body["guidance"].as_str().expect("disambiguation");
    assert!(guidance.contains("identity"), "{guidance}");
    assert!(!guidance.contains("query alone"), "{guidance}");
}

#[tokio::test]
async fn empty_discovery_explains_how_to_retry_a_required_subject_without_optional_clues() {
    let mut client = Client::new().await;
    let rule = "Meridian W-73 now routes outages to the mobile crew.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":rule,"observed_at":"2025-08-03T10:00:00Z"},
                {"content":"Meridian W-73 previously used dispatch.","observed_at":"2025-05-01T10:00:00Z"},
                {"content":"Meridian W-730 escalation policy.","observed_at":"2025-08-05T10:00:00Z"}
            ]}),
        )
        .await;
    let window = json!({"axis":"observation","from":"2025-08-01","before":"2025-09-01"});
    let subject = "Meridian W-73";
    let miss = client
        .call(
            "recall",
            json!({
                "query":subject,"hints":"escalation policy","window":window
            }),
        )
        .await;
    let page = &miss["structuredContent"];
    assert_eq!(page["items"], json!([]));
    let advice = page["guidance"].as_str().expect("recovery");
    assert!(
        advice.contains("optional") && advice.contains("query alone"),
        "{advice}"
    );
    assert!(
        advice.contains("snapshot") && advice.contains("window"),
        "{advice}"
    );

    let retry = client
        .call(
            "recall",
            json!({
                "query":subject,"snapshot":page["snapshot"],"window":window
            }),
        )
        .await;
    let retry_page = &retry["structuredContent"];
    assert_eq!(retry_page["items"].as_array().expect("matches").len(), 1);
    assert_eq!(retry_page["items"][0]["content"], rule);
}

#[tokio::test]
async fn recall_hints_can_reuse_optional_clues_after_an_empty_unbound_query() {
    let mut client = Client::new().await;
    let clue = "Kiln cooling follows a slow schedule.";
    let text = "Workshop cooling kiln maintenance glaze";
    let window = json!({"axis":"observation","from":"2024-05-01","before":"2024-06-01"});
    client
        .call(
            "remember",
            json!({"items":[
                {"content":clue,"observed_at":"2024-05-12T10:00:00Z"},
                {"content":"Kiln cooling is automatic.","observed_at":"2024-08-03T10:00:00Z"}
            ]}),
        )
        .await;

    let response = client
        .call("recall", json!({"query":text,"window":window}))
        .await;
    let page = &response["structuredContent"];
    assert_eq!(page["items"], json!([]));
    let guidance = page["guidance"].as_str().expect("next search");
    assert!(
        guidance.contains("hints alone") && guidance.contains("optional"),
        "{guidance}"
    );

    let next = client
        .call(
            "recall",
            json!({"hints":text,"snapshot":page["snapshot"],"window":window}),
        )
        .await;
    let items = next["structuredContent"]["items"]
        .as_array()
        .expect("leads");
    assert_eq!(items.len(), 1, "{next}");
    assert_eq!(items[0]["content"], clue);
    assert_eq!(items[0]["partial_match"], true);
}

#[tokio::test]
async fn recall_hints_do_not_suggest_dropping_a_resolved_subject_on_a_partial_match() {
    let mut client = Client::new().await;
    client
        .call(
            "remember",
            json!({"items":[
                {"content":"Roster.","identity":{"name":"Mara Hale","aliases":["Keeper"]}},
                {"content":"Mara Hale reviewed wetlands permits."}
            ]}),
        )
        .await;

    let response = client
        .call(
            "recall",
            json!({"query":"Keeper wetlands permits conservation followup"}),
        )
        .await;

    let page = &response["structuredContent"];
    assert_eq!(
        page["subject"]["Resolved"]["bindings"][0]["name"],
        "Mara Hale"
    );
    assert_eq!(page["items"][0]["partial_match"], true, "{response}");
    let guidance = page["guidance"].as_str().expect("retain subject");
    assert!(guidance.contains("required") && guidance.contains("query"));
    assert!(!guidance.contains("hints alone"), "{guidance}");
}

#[tokio::test]
async fn recall_identifies_an_array_instead_of_a_hint_string() {
    let mut client = Client::new().await;
    let response = client
        .call("recall", json!({"hints":["orchard irrigation"]}))
        .await;
    let error = &response["structuredContent"];
    assert_eq!(error["code"], "invalid_arguments");
    assert_eq!(error["field"], "hints");
    assert_eq!(error["message"], "Supply hints as one non-empty string.");
}

#[tokio::test]
async fn required_topic_keeps_last_hint_and_ranks_only_a_whole_number() {
    let mut client = Client::new().await;
    let exact = "Juniper ventilation 37.";
    let near = "Juniper ventilation 370.";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":exact},
                {"content":near},
                {"content":"Juniper 37."},
                {"content":"Maple ventilation 37."}
            ]}),
        )
        .await;
    let response = client
        .call(
            "recall",
            json!({
                "query":"Juniper",
                "hints":"junipers timing garden schedule summer shade frost ventilation 37"
            }),
        )
        .await;
    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("leads");
    assert_eq!(items.len(), 2, "{response}");
    assert_eq!(items[0]["content"], exact);
    assert_eq!(items[1]["content"], near);
}

#[tokio::test]
async fn single_decimal_hint_rewards_exact_spelling_inside_unicode_brackets() {
    let mut client = Client::new().await;
    let exact = "Chamber calibration «-2.5».";
    client
        .call(
            "remember",
            json!({"items":[
                {"content":exact},
                {"content":"Chamber calibration -2.50."},
                {"content":"Chamber calibration 2.5."},
                {"content":"Chamber calibration -2.5%."}
            ]}),
        )
        .await;

    let response = client
        .call("recall", json!({"hints":"chamber calibration -2.5"}))
        .await;
    let items = response["structuredContent"]["items"]
        .as_array()
        .expect("leads");
    assert_eq!(items.len(), 4, "{response}");
    assert_eq!(items[0]["content"], exact, "{response}");
}

#[tokio::test]
async fn overview_page_size_accepts_integral_json_numbers() {
    let mut client = Client::new().await;
    let page = client
        .call(
            "recall",
            json!({"query":"Tide","detail":"overview","page_size":1.0}),
        )
        .await;
    assert_eq!(page["structuredContent"]["items"], json!([]), "{page}");
}

#[tokio::test]
async fn overview_page_size_rejects_fractional_json_numbers() {
    let mut client = Client::new().await;
    let page = client
        .call(
            "recall",
            json!({"query":"Tide","detail":"overview","page_size":1.5}),
        )
        .await;
    assert_eq!(page["structuredContent"]["field"], "page_size");
}
