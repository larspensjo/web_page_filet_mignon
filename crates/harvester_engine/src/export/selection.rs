//! Which of the articles in the window go into the archive.

use std::collections::{HashMap, HashSet};

use engine_logging::engine_warn;

use super::articles::DocMeta;
use super::window::MorningMembership;
use super::{ArchiveFoldReason, ArchiveFoldReport, ArchiveFoldedArticle};
use crate::archive_url_key;

fn unexported_priority_counts(
    docs_by_url: &HashMap<String, DocMeta>,
    priority_snapshot: &HashMap<String, u8>,
) -> [usize; 6] {
    let mut counts = [0; 6];
    for url in docs_by_url.keys() {
        match priority_snapshot.get(url).copied() {
            Some(5) => counts[0] += 1,
            Some(4) => counts[1] += 1,
            Some(3) => counts[2] += 1,
            Some(2) => counts[3] += 1,
            Some(1) => counts[4] += 1,
            Some(priority) => {
                engine_warn!(
                    "[archive-export] out-of-range triage priority url={} priority={}",
                    url,
                    priority
                );
                counts[5] += 1;
            }
            None => counts[5] += 1,
        }
    }
    counts
}

/// The articles an archive contains, and what it leaves out.
pub(super) struct SelectedDocuments<'a> {
    pub(super) docs: Vec<DocMeta>,
    /// For each document, the articles it stands for.
    pub(super) document_folds: Vec<Vec<&'a ArchiveFoldedArticle>>,
    pub(super) window_titles: HashMap<String, String>,
    pub(super) window_count: usize,
    pub(super) unavailable: Vec<String>,
    pub(super) unexported_folded: [usize; 2],
    pub(super) unexported_by_priority: [usize; 6],
}

/// Picks the requested articles, promoting a folded one when its representative is gone.
pub(super) fn select_documents<'a>(
    mut docs_by_url: HashMap<String, DocMeta>,
    ordered_urls: &[String],
    membership: &MorningMembership,
    priority_snapshot: &HashMap<String, u8>,
    folds: Option<&'a ArchiveFoldReport>,
    has_lower_bound: bool,
) -> SelectedDocuments<'a> {
    let window_count = docs_by_url.len();
    let window_titles: HashMap<_, _> = docs_by_url
        .iter()
        .map(|(url, doc)| (url.clone(), doc.title.clone()))
        .collect();
    let mut docs = Vec::new();
    let mut document_folds = Vec::new();
    let mut selected = HashSet::new();
    let mut requested = HashSet::new();
    let mut unavailable = Vec::new();
    for url in ordered_urls {
        let normalized = archive_url_key(url);
        if !requested.insert(normalized.clone()) || selected.contains(&normalized) {
            continue;
        }
        let members = folds.and_then(|report| report.get(&normalized));
        for member in members.into_iter().flatten() {
            if !window_titles.contains_key(&archive_url_key(&member.url)) {
                engine_warn!(
                    "[archive-export] folded article missing from window kept_url={} folded_url={}",
                    normalized,
                    member.url
                );
            }
        }
        let surviving_url = if docs_by_url.contains_key(&normalized) {
            Some(normalized.clone())
        } else {
            let promoted = members.and_then(|members| {
                members
                    .iter()
                    .map(|member| archive_url_key(&member.url))
                    .find(|key| docs_by_url.contains_key(key) && !selected.contains(key))
            });
            if let Some(promoted) = &promoted {
                // Promotion represents the group, but the missing representative's
                // URL is absent. A carry needs an explicit disposition of its own.
                if membership.carried.contains_key(&normalized) {
                    unavailable.push(url.clone());
                }
                engine_warn!(
                    "[archive-export] promoting folded article lost_url={} promoted_url={}",
                    normalized,
                    promoted
                );
            } else {
                unavailable.push(url.clone());
                unavailable.extend(
                    members
                        .into_iter()
                        .flatten()
                        .filter(|member| {
                            membership
                                .carried
                                .contains_key(&archive_url_key(&member.url))
                        })
                        .map(|member| member.url.clone()),
                );
                engine_warn!(
                    "[archive-export] no surviving article for selected url={}",
                    normalized
                );
            }
            promoted
        };
        if let Some(key) = surviving_url {
            selected.insert(key.clone());
            docs.push(
                docs_by_url
                    .remove(&key)
                    .expect("surviving document is in window"),
            );
            document_folds.push(
                members
                    .into_iter()
                    .flatten()
                    .filter(|member| archive_url_key(&member.url) != key)
                    .collect::<Vec<_>>(),
            );
        }
    }
    // Count only listed URLs still withheld after every selected document is removed.
    let mut counted_folded = HashSet::new();
    let mut unexported_folded = [0; 2];
    for member in document_folds.iter().flatten() {
        let key = archive_url_key(&member.url);
        if docs_by_url.contains_key(&key) && counted_folded.insert(key) {
            unexported_folded[match member.reason {
                ArchiveFoldReason::SameEvent => 0,
                ArchiveFoldReason::IdenticalContent => 1,
            }] += 1;
        }
    }
    let unexported_by_priority = if has_lower_bound {
        unexported_priority_counts(&docs_by_url, priority_snapshot)
    } else {
        [0; 6]
    };
    SelectedDocuments {
        docs,
        document_folds,
        window_titles,
        window_count,
        unavailable,
        unexported_folded,
        unexported_by_priority,
    }
}
