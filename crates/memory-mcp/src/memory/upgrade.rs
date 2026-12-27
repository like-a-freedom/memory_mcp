//! Read through the application with an in-memory cursor. Sample original
//! episode rows independently of the serving selector, including unversioned
//! history and a caller with no policy grants.
use super::api::{
    PolicyTagVisibility, RecallBoundary, RecallDetail, RecallPages, RecallRequest, RecallSelector,
};
use super::episode_store::RAW_VISIBLE;
use crate::{
    MemoryError,
    knowledge::queries::BASIS_VISIBLE,
    storage::{BoundDbClient, EpisodeStoreClient},
};
use serde_json::json;

pub(crate) async fn verify_upgraded_recall(db: BoundDbClient) -> Result<usize, MemoryError> {
    let pages = RecallPages::new(EpisodeStoreClient::from_bound(db.clone()));
    let access = PolicyTagVisibility::new(vec![]);
    let at = chrono::Utc::now();
    let mut checked = 0;
    let invalid = || {
        crate::logging::upgrade::reason("recall_mismatch");
        MemoryError::Unavailable("upgraded recall differs from stored evidence".into())
    };
    // Use sources valid under both t_ref and any correction hint. A partial
    // withdrawal may legitimately hide the original text, so never require it.
    let sql = format!(
            "SELECT VALUE (SELECT content, known_revision, $parent.public_id AS public_id FROM ONLY $parent.id)
            FROM (SELECT id,
            (SELECT VALUE public_id FROM agent_source_identity WHERE episode_id=$parent.episode_id
            AND withdrawal_revision IS NONE AND {} LIMIT 1)[0] AS public_id
            FROM episode WHERE {RAW_VISIBLE}
            AND (t_ref IS NONE OR t_ref <= type::datetime($at))
            AND (valid_from_hint IS NONE OR valid_from_hint <= type::datetime($at))
            AND (array::len(policy_tags ?? []) > 0) = $restricted
            ) WHERE public_id IS NOT NONE ORDER BY id LIMIT 8",
            BASIS_VISIBLE.as_str()
        );
    for restricted in [false, true] {
        let rows = db
            .query(
                &sql,
                Some(json!({"at":at,"restricted":restricted,"allowed_tags":[]})),
            )
            .await?;
        for row in rows.as_array().ok_or_else(invalid)? {
            let id = row["public_id"].as_str().ok_or_else(invalid)?;
            let text = row["content"].as_str().ok_or_else(invalid)?;
            let ids = vec![id.to_owned()];
            let current = pages
                .addressed("offline", &access, &ids, RecallDetail::Brief)
                .await?;
            let matches = |item: &super::api::RecalledObservation| {
                item.source_id == id
                    && text.starts_with(&item.content)
                    && (text.is_empty() || !item.content.is_empty())
                    && (!row["known_revision"].is_null() || item.recorded_at.is_none())
            };
            let [item] = current.read.selection.as_slice() else {
                return Err(invalid());
            };
            if restricted {
                if item.is_some() {
                    return Err(invalid());
                }
            } else if !item.as_ref().is_some_and(matches) {
                return Err(invalid());
            }
            let historical = pages
                .recall(
                    "offline",
                    &access,
                    RecallRequest::Select {
                        selector: RecallSelector::Ids(ids),
                        detail: RecallDetail::Brief,
                        page_size: None,
                        boundary: RecallBoundary::Times {
                            valid_at: Some(at),
                            known_at: Some(at),
                        },
                        window: None,
                    },
                )
                .await?;
            let [past] = historical.read.selection.as_slice() else {
                return Err(invalid());
            };
            if restricted || row["known_revision"].is_null() {
                if past.is_some() {
                    return Err(invalid());
                }
            } else if !past.as_ref().is_some_and(matches) {
                return Err(invalid());
            }
            checked += 1;
        }
    }
    Ok(checked)
}
