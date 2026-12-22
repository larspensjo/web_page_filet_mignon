use std::path::{Path, PathBuf};

use chrono::Utc;
use serde_json::{json, Value};

use crate::persist::{AtomicFileWriter, PersistError};

pub const CORPUS_MANIFEST_FILENAME: &str = "harvester-corpus.json";
pub const CORPUS_SCHEMA_VERSION: u32 = 1;

pub fn write_corpus_manifest(output_dir: &Path) -> Result<PathBuf, PersistError> {
    let manifest = build_corpus_manifest(&Utc::now().to_rfc3339());
    let content = format!("{manifest}\n");
    AtomicFileWriter::new(output_dir.to_path_buf()).write(CORPUS_MANIFEST_FILENAME, &content)
}

pub fn build_corpus_manifest(written_at_utc: &str) -> Value {
    json!({
        "format": "harvester-corpus",
        "schema_version": CORPUS_SCHEMA_VERSION,
        "written_at_utc": written_at_utc,
        "producer": {
            "name": "harvester",
            "crate": "harvester_engine",
            "crate_version": env!("CARGO_PKG_VERSION")
        },
        "layout": {
            "articles": ["*.md", "linked/*.md"],
            "generated_artifacts": [
                "archive.md",
                "archive-*.md"
            ],
            "internal_state": [
                ".*.ron",
                ".*.jsonl",
                ".archive_history/",
                ".article_links/",
                "llm_results/",
                "logs/"
            ]
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_records_current_schema_version_and_layout() {
        let manifest = build_corpus_manifest("2026-07-09T00:00:00Z");

        assert_eq!(manifest["format"].as_str(), Some("harvester-corpus"));
        assert_eq!(
            manifest["schema_version"].as_u64(),
            Some(CORPUS_SCHEMA_VERSION as u64)
        );
        assert_eq!(
            manifest["layout"]["articles"].as_array().unwrap(),
            &vec![json!("*.md"), json!("linked/*.md")]
        );
        assert_eq!(
            manifest["layout"]["generated_artifacts"],
            json!(["archive.md", "archive-*.md"])
        );
        assert_eq!(CORPUS_SCHEMA_VERSION, 1);
        assert!(manifest["layout"]["internal_state"]
            .as_array()
            .unwrap()
            .contains(&json!(".article_links/")));
        assert!(manifest["layout"]["internal_state"]
            .as_array()
            .unwrap()
            .contains(&json!(".archive_history/")));
        assert!(manifest["layout"]["internal_state"]
            .as_array()
            .unwrap()
            .contains(&json!(".*.ron")));
    }

    #[test]
    fn write_corpus_manifest_creates_output_marker() {
        let dir = tempfile::tempdir().expect("tempdir");

        let path = write_corpus_manifest(dir.path()).expect("write manifest");

        assert_eq!(
            path.file_name().and_then(|name| name.to_str()),
            Some(CORPUS_MANIFEST_FILENAME)
        );
        let content = std::fs::read_to_string(path).expect("read manifest");
        let parsed: Value = serde_json::from_str(&content).expect("valid json");
        assert_eq!(
            parsed["schema_version"].as_u64(),
            Some(CORPUS_SCHEMA_VERSION as u64)
        );
    }

    fn internal_state_matches(name: &str) -> bool {
        build_corpus_manifest("2026-09-28T00:00:00Z")["layout"]["internal_state"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .any(|pattern| {
                pattern.split_once('*').is_some_and(|(prefix, suffix)| {
                    name.starts_with(prefix) && name.ends_with(suffix)
                })
            })
    }

    #[test]
    fn blacklist_backup_names_match_declared_internal_state_pattern() {
        for name in [
            ".domain_blacklist.unreadable-20261218T120000Z.ron",
            ".domain_blacklist.unreadable-20261218T120000Z-2.ron",
        ] {
            assert!(internal_state_matches(name), "{name}");
        }
    }

    #[test]
    fn migration_temp_names_match_declared_internal_state_pattern() {
        for name in [
            ".harvester_state.pre-slim-20261001T120000.000000001-0.ron",
            ".harvester_state.pre-slim-partial-20261001T120000.000000001.ron",
            ".harvester_state.slim-partial-20261001T120000.000000001.ron",
        ] {
            assert!(internal_state_matches(name));
        }
        assert!(internal_state_matches(".source_log-2026-12.jsonl"));
        for kind in ["triage", "summary", "signal_candidate"] {
            assert!(internal_state_matches(&format!(
                ".{kind}_cache.migrating-20260928T120000.000000001.jsonl"
            )));
        }
    }

    #[test]
    fn torn_tail_sidecar_names_match_declared_internal_state_pattern() {
        for kind in ["triage", "summary", "signal_candidate"] {
            assert!(internal_state_matches(&format!(
                ".{kind}_cache.torn-20260928T120000.000000001.jsonl"
            )));
        }
    }
}
