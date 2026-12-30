//! A Harvester folder with synthetic articles, and what a test can read back from it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;

use harvester_core::morning_archive::target_key;
use harvester_io::{load_briefing_checkpoint, save_briefing_checkpoint};
use serde_json::Value;

use super::{
    Capture, Run, CHECKPOINT, CHILD_MARKER, HISTORY_SEED, OTHER_TARGET, REAPPEARED_HISTORY, SINCE,
    URL,
};

pub struct Fixture {
    root: tempfile::TempDir,
    pub output: PathBuf,
    pub target: PathBuf,
    pub checkpoint: PathBuf,
}

impl Fixture {
    pub fn empty() -> Self {
        let root = tempfile::tempdir().unwrap();
        let output = root.path().join("output");
        let target = root.path().join("archive.md");
        let checkpoint = output.join(CHECKPOINT);
        fs::create_dir(&output).unwrap();
        fs::write(output.join(".sources.ron"), "(sources: [])").unwrap();
        fs::write(
            output.join(".harvester-contract-fixture"),
            "credential-free fixture",
        )
        .unwrap();
        write_prompt_contexts(&root.path().join("contexts"));
        save_briefing_checkpoint(&checkpoint, Some(SINCE)).unwrap();
        Self {
            root,
            output,
            target,
            checkpoint,
        }
    }

    pub fn with_article() -> Self {
        let fixture = Self::empty();
        fs::write(
            fixture.output.join("article-0.md"),
            include_str!("../fixtures/carry_over/article-0.md"),
        )
        .unwrap();
        fs::write(
            fixture.output.join(".harvester_state.ron"),
            format!(r#"(completed: [(url: "{URL}", tokens: Some(417), bytes: None, fetched_utc: Some("2026-09-20T09:15:00Z"))])"#),
        ).unwrap();
        fixture
    }

    pub fn with_two_articles() -> Self {
        let fixture = Self::with_article();
        fs::write(
            fixture.output.join("article-1.md"),
            include_str!("../fixtures/carry_over/article-1.md"),
        )
        .unwrap();
        fs::write(
            fixture.output.join(".harvester_state.ron"),
            include_str!("../fixtures/carry_over/.harvester_state.ron"),
        )
        .unwrap();
        fixture
    }

    pub fn with_outage_articles(count: usize) -> Self {
        let fixture = Self::empty();
        let mut jobs = Vec::new();
        for i in 0..count {
            let url = format!("https://carry-over.synthetic/article-{i}");
            let article = include_str!("../fixtures/carry_over/article-1.md")
                .replace("article-1", &format!("article-{i}"))
                .replace("article 1", &format!("article {i}"));
            fs::write(fixture.output.join(format!("article-{i}.md")), article).unwrap();
            jobs.push(format!(r#"(url: "{url}", tokens: Some(417), bytes: None, fetched_utc: Some("2026-09-20T09:15:00Z"))"#));
        }
        fs::write(
            fixture.output.join(".harvester_state.ron"),
            format!("(completed: [{}])", jobs.join(",")),
        )
        .unwrap();
        fixture
    }

    pub fn with_untitled_article(survivor: bool) -> Self {
        let fixture = if survivor {
            Self::with_two_articles()
        } else {
            Self::with_article()
        };
        let article = include_str!("../fixtures/carry_over/article-0.md");
        fs::write(
            fixture.output.join("article-0.md"),
            article.replace("title: \"Synthetic carry-over article 0\"", ""),
        )
        .unwrap();
        fixture
    }

    pub fn portfolio(&self) -> harvester_core::morning_archive::PortfolioRecord {
        let harvester_io::CheckpointRead::Loaded { mut checkpoint, .. } =
            harvester_io::load_checkpoint_record(&self.checkpoint)
        else {
            panic!("expected a readable checkpoint");
        };
        checkpoint
            .portfolio
            .remove(&target_key(&self.target))
            .unwrap()
    }

    pub fn with_missing_history_and_article() -> Self {
        let fixture = Self::with_article();
        fs::rename(
            fixture.output.join(".harvester_state.ron"),
            fixture.output.join(HISTORY_SEED),
        )
        .unwrap();
        fixture
    }

    pub fn assert_runtime_state_reappearance_untouched(&self) {
        assert_eq!(
            fs::read(self.output.join(".harvester_state.ron")).unwrap(),
            REAPPEARED_HISTORY
        );
    }

    pub fn seed_target(&self, since: &str, until: &str) -> String {
        let old = format!(
            "===== DOC START =====\nexport_schema: 2\nfetched_utc: 2026-09-18T10:00:00Z\n\nPrevious archive\n===== DOC END =====\n\n\
             ===== ARCHIVE INDEX =====\nexport_schema: 2\ndoc_count: 1\nwindow_since_utc: {since}\nwindow_until_utc: {until}\n\
             doc | line | fetched_utc | priority | signal_key | title\n1 | 1 | 2026-09-18T10:00:00Z | 5 | old | Previous archive\n===== INDEX END =====\n"
        );
        fs::write(&self.target, &old).unwrap();
        old
    }

    pub fn seed_record(&self, last_archive: &str) {
        let key = target_key(&self.target);
        fs::write(
            &self.checkpoint,
            format!(
                r#"(since_utc: Some("{SINCE}"), portfolio: {{{key:?}: (confirmed_until_utc: Some("{SINCE}"), last_archive_until_utc: Some("{last_archive}"), pending_until_utc: None, confirmation_tracked: true)}})"#,
            ),
        ).unwrap();
    }

    pub fn seed_two_records(&self, last_archive: &str) {
        self.seed_record(last_archive);
        let current = self.record();
        let records = current.strip_suffix("})").unwrap();
        fs::write(
            &self.checkpoint,
            format!(
                r#"{records}, "{OTHER_TARGET}": (confirmed_until_utc: Some("{SINCE}"), last_archive_until_utc: Some("{last_archive}"), pending_until_utc: None)}})"#
            ),
        )
        .unwrap();
    }

    pub fn damage_checkpoint(&self) -> Vec<u8> {
        damage_checkpoint(&self.checkpoint)
    }

    pub fn assert_damaged_checkpoint_untouched(&self, expected: &[u8]) {
        assert_eq!(fs::read(&self.checkpoint).unwrap(), expected);
        assert!(fs::read_dir(&self.output).unwrap().all(|entry| {
            !entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".briefing_checkpoint.unreadable-")
        }));
    }

    pub fn sidecar(&self) -> PathBuf {
        self.target.with_file_name("archive.md.processed")
    }

    pub fn confirm(&self, until: &str) {
        let bound: chrono::DateTime<chrono::Utc> = until.parse().unwrap();
        // A newly published upper bound can still be in the fractional second
        // that rounded up to it. The consumer can confirm it once it has passed.
        while let Ok(remaining) = (bound - chrono::Utc::now()).to_std() {
            if remaining.is_zero() {
                break;
            }
            assert!(remaining <= Duration::from_secs(1));
            thread::sleep(remaining);
        }
        fs::write(
            self.sidecar(),
            format!(r#"{{"until_utc":"{until}","doc_count":1,"commit":"fixture"}}"#),
        )
        .unwrap();
    }

    pub fn brave_sources(&self, has_success: bool) {
        let curated = if has_success {
            r#",(id: "curated", source_type: CuratedList(urls: []), enabled: true, description: "")"#
        } else {
            ""
        };
        fs::write(
            self.output.join(".sources.ron"),
            format!(r#"(sources: [(id: "brave", source_type: BraveNews((query: "fixture")), enabled: true, description: ""){curated}])"#),
        ).unwrap();
    }

    pub fn kept(&self) -> Vec<PathBuf> {
        fs::read_dir(self.root.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("archive-unprocessed-")
            })
            .collect()
    }

    /// Every line of the private source record, oldest first.
    pub fn source_record(&self) -> Vec<Value> {
        let mut files: Vec<_> = fs::read_dir(&self.output)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                name.starts_with(".source_log-")
            })
            .collect();
        files.sort();
        files
            .iter()
            .flat_map(|path| {
                fs::read_to_string(path)
                    .unwrap()
                    .lines()
                    .map(|line| serde_json::from_str(line).unwrap())
                    .collect::<Vec<Value>>()
            })
            .collect()
    }

    pub fn history(&self) -> Vec<PathBuf> {
        let mut copies: Vec<_> = fs::read_dir(self.output.join(".archive_history"))
            .map(|entries| entries.map(|entry| entry.unwrap().path()).collect())
            .unwrap_or_default();
        copies.sort();
        copies
    }

    pub fn archive(&self) -> String {
        fs::read_to_string(&self.target).unwrap()
    }

    pub fn record(&self) -> String {
        fs::read_to_string(&self.checkpoint).unwrap()
    }

    pub fn checkpoint_since(&self) -> Option<String> {
        load_briefing_checkpoint(&self.checkpoint)
    }

    pub fn log(&self) -> String {
        fs::read_to_string(self.root.path().join("engine.log")).unwrap()
    }

    pub fn assert_no_poll(&self) {
        assert!(!self.log().contains("[source-poll] polling requested"));
    }

    pub fn remove_required_context(&self) {
        fs::remove_file(self.root.path().join("contexts/article_triage.toml")).unwrap();
    }

    pub fn state_exists(&self) -> bool {
        self.output.join(".harvester_state.ron").is_file()
    }

    #[cfg(not(windows))]
    pub fn clear_crash_lock(&self) {
        // The non-Windows create-new fallback has no delete-on-close handle.
        fs::remove_file(self.output.join(".harvester.lock")).unwrap();
    }

    pub fn binary(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_harvester_batch"));
        command
            .current_dir(self.root.path())
            .arg("--output-dir")
            .arg(&self.output);
        command
    }

    pub fn run(&self, mode: &str) -> Run {
        let argv = [
            "harvester_batch",
            "--output-dir",
            self.output.to_str().unwrap(),
            "--archive-out",
            self.target.to_str().unwrap(),
            "--signal-candidate-threshold",
            "0",
        ];
        let mut run = Command::new(std::env::current_exe().unwrap())
            .current_dir(self.root.path())
            .args(["--exact", "archive_contract_child", "--nocapture"])
            .env_remove("HARVESTER_MORNING_COMMIT")
            .env(CHILD_MARKER, serde_json::to_string(&argv).unwrap())
            .env("HARVESTER_ARCHIVE_CONTRACT_MODE", mode)
            .capture();
        run.engine_log =
            fs::read_to_string(self.root.path().join("engine.log")).unwrap_or_default();
        run
    }
}

pub(super) fn damage_checkpoint(path: &Path) -> Vec<u8> {
    let mut damaged = fs::read(path).unwrap();
    damaged.extend_from_slice(b"\n)");
    fs::write(path, &damaged).unwrap();
    damaged
}

fn write_prompt_contexts(dir: &Path) {
    fs::create_dir(dir).unwrap();
    for (filename, prompt_id, variable) in [
        (
            "article_triage.toml",
            "ArticleTriage",
            "triage_instructions",
        ),
        (
            "article_summary.toml",
            "ArticleSummary",
            "summary_instructions",
        ),
        (
            "article_signal_candidate.toml",
            "ArticleSignalCandidate",
            "context",
        ),
    ] {
        fs::write(
            dir.join(filename),
            format!(
                "[meta]\nprompt_id = \"{prompt_id}\"\nschema_version = 1\nversion = 1\nupdated = \"2026-09-18\"\n\n[variables]\n{variable} = \"Synthetic business signal fixture\"\n"
            ),
        )
        .unwrap();
    }
}
