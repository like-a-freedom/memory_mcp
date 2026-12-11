//! Source-declared identity boundaries through the public extraction API.
use memory_mcp::service::{AnnoEntityExtractor, EntityExtractor};

#[tokio::test]
async fn a_quoted_declared_name_keeps_its_numeric_component() {
    let candidates = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("The company named \"Harbor 73\" confirmed the shipment.")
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
    assert_eq!(actual, [("Harbor 73", "company")]);
}

#[tokio::test]
async fn a_registered_digit_leading_name_does_not_require_a_ner_detection() {
    let candidates = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("7Q is the registered name of a company.")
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
    assert_eq!(actual, [("7Q", "company")]);
}

macro_rules! exact_identities {
    ($test:ident, $source:expr, $expected:expr) => {
        #[tokio::test]
        async fn $test() {
            let candidates = AnnoEntityExtractor::new()
                .unwrap()
                .extract_candidates($source)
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
            assert_eq!(actual, $expected);
        }
    };
}

exact_identities!(
    registered_spaced_name_preserves_numbers,
    "Studio 54 is the registered name of a company.",
    [("Studio 54", "company")]
);
exact_identities!(
    quoted_name_preserves_unicode_and_unrelated_identity,
    "\u{2003}The project named \"Élan 92\" is approved. Nora Ellis signed.",
    [("Nora Ellis", "person"), ("Élan 92", "project")]
);
exact_identities!(
    quantity_after_declaration_does_not_extend_name,
    "The company named \"Harbor 73\" shipped 42 crates.",
    [("Harbor 73", "company")]
);
exact_identities!(
    a_repeated_name_does_not_add_a_fragment,
    "The company named \"Harbor 73\" shipped crates. Harbor 73 signed.",
    [("Harbor 73", "company")]
);

macro_rules! no_declared_company {
    ($test:ident, $source:expr) => {
        #[tokio::test]
        async fn $test() {
            let candidates = AnnoEntityExtractor::new()
                .unwrap()
                .extract_candidates($source)
                .await
                .unwrap();
            assert!(
                !candidates
                    .iter()
                    .any(|candidate| candidate.entity_type == "company")
            );
        }
    };
}
no_declared_company!(
    negation_is_not_a_registration,
    "7Q is not the registered name of a company."
);
no_declared_company!(
    embedded_report_is_not_a_leading_registration,
    "The report says 7Q is the registered name of a company."
);
no_declared_company!(
    a_quoted_example_is_not_a_registration,
    "\"7Q is the registered name of a company.\" is an example."
);
no_declared_company!(
    an_open_quote_is_not_a_name_boundary,
    "The company named \"Harbor 73 confirmed the shipment."
);
no_declared_company!(
    a_role_prefix_is_not_a_closed_role,
    "7Q is the registered name of a companywide policy."
);
no_declared_company!(
    a_quoted_named_example_is_not_a_declaration,
    "\"The company named Harbor 73\" is an example."
);
no_declared_company!(
    capitalized_report_is_not_a_name,
    "The Report Says 7Q is the registered name of a company."
);
#[tokio::test]
async fn a_capitalized_negating_prefix_is_not_combined_with_the_subject() {
    let candidates = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("NOT 7Q is the registered name of a company.")
        .await
        .unwrap();
    // The backend can independently interpret NOT as an acronym. This
    // contract rejects the invented combined identity, not that ambiguity.
    assert!(
        !candidates
            .iter()
            .any(|candidate| candidate.canonical_name == "NOT 7Q")
    );
}
no_declared_company!(
    paragraphs_do_not_form_one_registered_identity,
    "Alice Smith\n\n7Q is the registered name of a company."
);
