use crate::models::AssembledContextItem;
use crate::shared::search::normalize_text;
use std::collections::{BTreeSet, HashMap, HashSet};

/// The reordering input for [`demote_superseded`].
pub(crate) struct DemoteSupersededRequest<'a> {
    pub(crate) items: &'a [AssembledContextItem],
}

/// The fact that replaced `item`, when a relation names one that is present.
///
/// Only `Supersession` and `Correction` name a winner: a `Duplicate` is
/// redundancy rather than staleness, and demoting one can remove the only
/// surviving copy once decay retires its partner. A relation whose target is
/// absent from the pack, or names the item itself, resolves to `None` — the
/// caller then leaves the order alone.
fn supersession_target<'a>(
    item: &'a AssembledContextItem,
    present: &HashSet<&str>,
) -> Option<&'a str> {
    let metadata = item.reconciliation.as_ref()?;
    metadata.relations.iter().find_map(|relation| {
        if !relation.outcome.has_direction() {
            return None;
        }
        let target = relation.superseded_by_fact_id.as_deref()?;
        if target == item.fact_id.as_str() || !present.contains(target) {
            return None;
        }
        Some(target)
    })
}

/// Reorder so a superseded fact sits immediately after its successor, when
/// the successor is present in the same pack. Pure: no I/O, no clock.
///
/// This is a post-assembly reordering, not a scoring term — successor presence
/// is unknowable until candidates are selected, so the rule adds no constant
/// and no second candidate axis (ADR-0074). With no successor in the pack the
/// predecessor keeps its rank: demoted and alone it would be the least-stale
/// value a reader has, and dropping it further can push it out of the budget
/// entirely.
pub(crate) fn demote_superseded(request: DemoteSupersededRequest<'_>) -> Vec<AssembledContextItem> {
    let items = request.items;
    let present: HashSet<&str> = items.iter().map(|item| item.fact_id.as_str()).collect();

    // Successor fact id -> the predecessors to place under it, in pack order.
    let mut targets: Vec<Option<&str>> = Vec::with_capacity(items.len());
    let mut predecessors: HashMap<&str, Vec<usize>> = HashMap::new();
    for (index, item) in items.iter().enumerate() {
        let target = supersession_target(item, &present);
        if let Some(target) = target {
            predecessors.entry(target).or_default().push(index);
        }
        targets.push(target);
    }

    let demoted = |index: usize| targets[index].is_some();
    let mut emitted = vec![false; items.len()];
    let mut out: Vec<AssembledContextItem> = Vec::with_capacity(items.len());

    // Depth-first so a predecessor lands directly under its successor while
    // still collecting anything demoted below *it*. The `emitted` check is
    // what makes the walk terminate on a cycle without a pass bound.
    fn flush(
        index: usize,
        items: &[AssembledContextItem],
        predecessors: &HashMap<&str, Vec<usize>>,
        emitted: &mut [bool],
        out: &mut Vec<AssembledContextItem>,
    ) {
        if emitted[index] {
            return;
        }
        emitted[index] = true;
        out.push(items[index].clone());
        if let Some(indices) = predecessors.get(items[index].fact_id.as_str()) {
            for &next in indices {
                flush(next, items, predecessors, emitted, out);
            }
        }
    }

    for index in 0..items.len() {
        if emitted[index] || demoted(index) {
            // A demoted item is placed by its successor instead.
            continue;
        }
        flush(index, items, &predecessors, &mut emitted, &mut out);
    }

    // Anything still unplaced — only reachable through a cycle among
    // demotions — goes back in pack order rather than being dropped.
    for index in 0..items.len() {
        flush(index, items, &predecessors, &mut emitted, &mut out);
    }

    out
}

/// Collapse exact-content facts only when the relation reader supplied a
/// visible persisted Duplicate group. Response order selects the representative;
/// independent relation summaries are retained on it.
pub(crate) fn deduplicate_admitted_view(
    items: Vec<AssembledContextItem>,
    duplicate_groups: &[BTreeSet<String>],
) -> Vec<AssembledContextItem> {
    let mut parent = HashMap::<String, String>::new();
    for group in duplicate_groups.iter().filter(|group| group.len() > 1) {
        let mut ids = group.iter();
        let Some(first) = ids.next() else { continue };
        parent.entry(first.clone()).or_insert_with(|| first.clone());
        for id in ids {
            parent.entry(id.clone()).or_insert_with(|| id.clone());
            union_duplicate_roots(&mut parent, first, id);
        }
    }

    if parent.is_empty() {
        return items;
    }

    let mut selected = Vec::<AssembledContextItem>::with_capacity(items.len());
    let mut selected_by_identity = HashMap::<(String, String), usize>::new();
    for item in items {
        let Some(root) = duplicate_root(&parent, &item.fact_id) else {
            selected.push(item);
            continue;
        };
        let identity = (root, normalize_text(&item.content));
        if let Some(index) = selected_by_identity.get(&identity).copied() {
            merge_duplicate_reconciliation(&mut selected[index], item);
        } else {
            selected_by_identity.insert(identity, selected.len());
            selected.push(item);
        }
    }

    selected
}

fn duplicate_root(parent: &HashMap<String, String>, id: &str) -> Option<String> {
    let mut root = parent.get(id)?.clone();
    while let Some(next) = parent.get(&root)
        && next != &root
    {
        root = next.clone();
    }
    Some(root)
}

fn union_duplicate_roots(parent: &mut HashMap<String, String>, left: &str, right: &str) {
    let left_root = duplicate_root(parent, left).unwrap_or_else(|| left.to_string());
    let right_root = duplicate_root(parent, right).unwrap_or_else(|| right.to_string());
    if left_root == right_root {
        return;
    }

    let (root, child) = if left_root < right_root {
        (left_root, right_root)
    } else {
        (right_root, left_root)
    };
    parent.insert(child, root);
}

fn merge_duplicate_reconciliation(
    representative: &mut AssembledContextItem,
    duplicate: AssembledContextItem,
) {
    let Some(duplicate_metadata) = duplicate.reconciliation else {
        return;
    };
    let Some(representative_metadata) = representative.reconciliation.as_mut() else {
        representative.reconciliation = Some(duplicate_metadata);
        return;
    };

    for relation in duplicate_metadata.relations {
        if !representative_metadata
            .relations
            .iter()
            .any(|existing| existing.relation_id == relation.relation_id)
        {
            representative_metadata.relations.push(relation);
        }
    }
}
