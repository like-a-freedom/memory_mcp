//! Source-role regressions through the public extraction boundary.
use memory_mcp::service::{AnnoEntityExtractor, EntityExtractor};

#[tokio::test]
async fn mixed_case_naming_preserves_the_explicit_company_role() {
    let candidates = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("tHe CoMpAnY NaMeD Wren confirmed the shipment.")
        .await
        .unwrap();
    let actual = candidates
        .iter()
        .map(|candidate| {
            (
                candidate.canonical_name.as_str(),
                candidate.entity_type.as_str(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(actual, [("Wren", "company")]);
}

#[tokio::test]
async fn an_untyped_repeat_does_not_restore_the_naming_keyword_or_erase_its_role() {
    let candidates = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates(
            "tHe CoMpAnY NaMeD Wren confirmed the shipment. Wren signed the contract.",
        )
        .await
        .unwrap();
    let actual = candidates
        .iter()
        .map(|candidate| {
            (
                candidate.canonical_name.as_str(),
                candidate.entity_type.as_str(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(actual, [("Wren", "company")]);
}

#[tokio::test]
async fn unicode_naming_separators_preserve_scalar_source_offsets() {
    let candidates = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("\u{2003}The\u{a0}project\t\nnamed\u{2003}Larch is approved.")
        .await
        .unwrap();
    let identity = candidates
        .iter()
        .find(|candidate| candidate.canonical_name == "Larch")
        .expect("a Unicode-separated naming assertion preserves the identity");
    assert_eq!(identity.entity_type, "project");
}

#[tokio::test]
async fn leading_multibyte_whitespace_preserves_a_full_project_name() {
    let candidates = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("\u{2003}\u{a0}Project Hazel is approved.")
        .await
        .unwrap();
    let identity = candidates
        .iter()
        .find(|candidate| candidate.canonical_name == "Project Hazel")
        .expect("leading whitespace is not part of the project identity");
    assert_eq!(identity.entity_type, "project");
}

#[tokio::test]
async fn a_negated_russian_company_clause_does_not_establish_a_company_role() {
    let candidates = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("Компания Т8 не является организацией.")
        .await
        .unwrap();
    let identity = candidates
        .iter()
        .find(|candidate| candidate.canonical_name == "Компания Т8")
        .expect("a negated descriptor is not a positive role assertion");
    assert_ne!(identity.entity_type, "company");
}

#[tokio::test]
async fn denied_russian_company_interpretation_preserves_the_title() {
    let candidates = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("Компания Т8 — не организация, а название песни.")
        .await
        .unwrap();
    let identity = candidates
        .iter()
        .find(|candidate| candidate.canonical_name == "Компания Т8")
        .expect("an explicitly denied descriptor remains part of the title");
    assert_ne!(identity.entity_type, "company");
}

#[tokio::test]
async fn repeated_russian_company_designator_resolves_to_one_declared_identity() {
    let candidates = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("Компания Т8 подтвердила поставку. Компания Т8 подписала договор.")
        .await
        .unwrap();
    let actual = candidates
        .iter()
        .map(|candidate| {
            (
                candidate.canonical_name.as_str(),
                candidate.entity_type.as_str(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(actual, [("Т8", "company")]);
}

#[tokio::test]
async fn russian_company_designator_is_not_part_of_the_company_name() {
    let candidates = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("Компания Т8 подтвердила поставку.")
        .await
        .unwrap();
    let actual = candidates
        .iter()
        .map(|candidate| {
            (
                candidate.canonical_name.as_str(),
                candidate.entity_type.as_str(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(actual, [("Т8", "company")]);
}

#[tokio::test]
async fn quoted_russian_company_spelling_is_not_a_company_declaration() {
    let candidates = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("\"Компания Т8\" — название песни.")
        .await
        .unwrap();
    let identity = candidates
        .iter()
        .find(|candidate| candidate.canonical_name == "Компания Т8")
        .expect("a quoted title retains its source spelling");
    assert_ne!(identity.entity_type, "company");
}

#[tokio::test]
async fn generic_role_spelling_can_still_be_an_explicit_registered_name() {
    let candidates = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("Firma ist der eingetragene Name einer Firma.")
        .await
        .unwrap();
    let actual = candidates
        .iter()
        .map(|candidate| {
            (
                candidate.canonical_name.as_str(),
                candidate.entity_type.as_str(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        actual,
        [("Firma", "company")],
        "raw stages: {}",
        memory_mcp::eval_support::observe_anno_candidates(
            "Firma ist der eingetragene Name einer Firma."
        )
        .unwrap()
    );
}

#[tokio::test]
async fn negated_registration_does_not_assert_a_company_role() {
    let candidates = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("Das Werkzeug ist nicht der eingetragene Name einer Firma.")
        .await
        .unwrap();
    let identity = candidates
        .iter()
        .find(|candidate| candidate.canonical_name == "Das Werkzeug")
        .expect("source identity remains detectable");
    assert_ne!(identity.entity_type, "company");
}

#[tokio::test]
async fn quoted_company_naming_does_not_assert_a_company_role() {
    let candidates = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("\"The company named Wren\" is a phrase.")
        .await
        .unwrap();
    let identity = candidates
        .iter()
        .find(|candidate| candidate.canonical_name == "Wren")
        .expect("quoted name remains detectable");
    assert_ne!(identity.entity_type, "company");
}

#[tokio::test]
async fn explicit_company_identity_is_not_lost_to_a_percentage_predicate() {
    let candidates = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("The company named KPI is 60% owned by its staff.")
        .await
        .unwrap();
    let identity = candidates
        .iter()
        .find(|candidate| candidate.canonical_name == "KPI")
        .expect("an explicitly named company is not a metric dimension");
    assert_eq!(identity.entity_type, "company");
}

#[tokio::test]
async fn registered_company_name_excludes_the_generic_declaration_noun() {
    let candidates = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("Das Werkzeug ist der eingetragene Name einer Firma.")
        .await
        .unwrap();
    let actual = candidates
        .iter()
        .map(|candidate| {
            (
                candidate.canonical_name.as_str(),
                candidate.entity_type.as_str(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(actual, [("Das Werkzeug", "company")]);
}

#[tokio::test]
async fn explicit_company_naming_preserves_identity_and_its_asserted_role() {
    let candidates = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("The company named Wren confirmed the shipment.")
        .await
        .unwrap();
    let identity = candidates
        .iter()
        .find(|candidate| candidate.canonical_name == "Wren")
        .expect("source identity must survive");
    assert_eq!(identity.entity_type, "company");
}

#[tokio::test]
async fn input_leading_project_designator_preserves_full_name_and_role() {
    let candidates = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("Project Hazel is approved.")
        .await
        .unwrap();
    let identity = candidates
        .iter()
        .find(|candidate| candidate.canonical_name == "Project Hazel")
        .expect("the full source proper name must survive");
    assert_eq!(identity.entity_type, "project");
}

#[tokio::test]
async fn quoted_full_name_does_not_assert_a_project_designator() {
    let candidates = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("\"Project Hazel\" is the title of a song.")
        .await
        .unwrap();
    let identity = candidates
        .iter()
        .find(|candidate| candidate.canonical_name == "Project Hazel")
        .expect("quoted proper name remains detectable");
    assert_ne!(identity.entity_type, "project");
}

#[tokio::test]
async fn explicit_project_naming_preserves_identity_and_its_asserted_role() {
    let candidates = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("The project named Larch is approved.")
        .await
        .unwrap();
    let identity = candidates
        .iter()
        .find(|candidate| candidate.canonical_name == "Larch")
        .expect("explicitly named identity must survive");
    assert_eq!(identity.entity_type, "project");
}

#[tokio::test]
async fn negated_project_description_does_not_assert_a_project_role() {
    let candidates = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("This is not the project named Larch.")
        .await
        .unwrap();
    assert!(!candidates.is_empty());
    assert!(
        candidates
            .iter()
            .all(|candidate| candidate.entity_type != "project")
    );
}

#[tokio::test]
async fn quoted_project_description_does_not_assert_a_project_role() {
    let candidates = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("\"The project named Larch\" is a phrase.")
        .await
        .unwrap();
    assert!(!candidates.is_empty());
    assert!(
        candidates
            .iter()
            .all(|candidate| candidate.entity_type != "project")
    );
}

#[tokio::test]
async fn repeated_untyped_mention_does_not_erase_explicit_source_role() {
    let candidates = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("The project named Larch is approved, and Larch met Mira Bennett.")
        .await
        .unwrap();
    let identity = candidates
        .iter()
        .find(|candidate| candidate.canonical_name == "Larch")
        .unwrap();
    assert_eq!(identity.entity_type, "project");
}

#[tokio::test]
async fn following_evidence_does_not_erase_a_registered_company_declaration() {
    let candidates = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates(
            "Das Werkzeug ist der eingetragene Name einer Firma. Alice Smith confirmed the shipment.",
        )
        .await
        .unwrap();
    let declared = candidates
        .iter()
        .find(|candidate| candidate.canonical_name == "Das Werkzeug")
        .expect("the explicit registered name remains an identity");
    assert_eq!(declared.entity_type, "company");
}

#[tokio::test]
async fn registered_name_predicate_does_not_suppress_a_following_person() {
    let candidates = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates(
            "Das Werkzeug ist der eingetragene Name einer Firma. Alice Smith confirmed the shipment.",
        )
        .await
        .unwrap();
    assert!(candidates.iter().any(|candidate| {
        candidate.canonical_name == "Alice Smith" && candidate.entity_type == "person"
    }));
}

#[tokio::test]
async fn a_dot_inside_a_domain_does_not_complete_a_company_declaration() {
    let candidates = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("Das Werkzeug ist der eingetragene Name einer Firma.de-Domain.")
        .await
        .unwrap();
    let identity = candidates
        .iter()
        .find(|candidate| candidate.canonical_name == "Das Werkzeug")
        .expect("the detected source spelling remains available");
    assert_ne!(identity.entity_type, "company");
}
