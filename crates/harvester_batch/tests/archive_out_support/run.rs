//! Running the batch program as a child process, and checking what it printed.

use std::fs::File;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

const PREFIX: &str = "HARVESTER_RESULT ";

pub trait Capture {
    fn capture(&mut self) -> Run;
}

impl Capture for Command {
    fn capture(&mut self) -> Run {
        let stdout = tempfile::tempfile().unwrap();
        let stderr = tempfile::tempfile().unwrap();
        let mut child = self
            .stdout(Stdio::from(stdout.try_clone().unwrap()))
            .stderr(Stdio::from(stderr.try_clone().unwrap()))
            .spawn()
            .unwrap();
        let started = Instant::now();
        let code = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status.code();
            }
            if started.elapsed() >= Duration::from_secs(25) {
                let _ = child.kill();
                child.wait().unwrap();
                panic!(
                    "contract host timed out\n{}\n{}",
                    read_stream(stdout),
                    read_stream(stderr)
                );
            }
            thread::sleep(Duration::from_millis(15));
        };
        Run {
            code,
            stdout: read_stream(stdout),
            stderr: read_stream(stderr),
            engine_log: String::new(),
            elapsed: started.elapsed(),
        }
    }
}

fn read_stream(mut file: File) -> String {
    use std::io::{Read, Seek};
    file.rewind().unwrap();
    let mut text = String::new();
    file.read_to_string(&mut text).unwrap();
    text
}

pub struct Run {
    pub(super) code: Option<i32>,
    pub stdout: String,
    pub(super) stderr: String,
    pub(super) engine_log: String,
    pub elapsed: Duration,
}

impl Run {
    pub fn assert_result_key_order(&self, keys: &[&str]) {
        let line = self
            .stdout
            .lines()
            .last()
            .unwrap()
            .strip_prefix(PREFIX)
            .unwrap();
        let value: Value = serde_json::from_str(line).unwrap();
        assert_eq!(value.as_object().unwrap().len(), keys.len());
        let positions: Vec<_> = keys
            .iter()
            .map(|key| line.find(&format!("\"{key}\":")).unwrap())
            .collect();
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]), "{line}");
    }

    pub fn assert_runtime_notices(&self, prefix: &str) {
        let notices: Vec<_> = self
            .stdout
            .lines()
            .filter(|line| line.contains(prefix))
            .collect();
        assert_eq!(notices.len(), 2, "{}", self.stdout);
        assert!(notices[0].starts_with(prefix));
        assert_eq!(notices[1], format!("Final summary: {}", notices[0]));
    }

    pub fn assert_printed_failed_source(&self, id: &str) {
        assert!(
            self.stdout.lines().any(|line| line
                .starts_with(&format!("[morning-archive] failed_source id={id} reason="))),
            "{}",
            self.stdout
        );
    }

    pub fn result(&self, code: i32, status: &str, reason: Option<&str>) -> Value {
        self.assert_exit_code(code);
        assert!(!self.stdout.starts_with('\u{feff}'));
        assert_eq!(
            self.stdout
                .lines()
                .filter(|line| line.starts_with(PREFIX))
                .count(),
            1,
            "{}",
            self.stdout
        );
        let line = self.stdout.lines().last().unwrap();
        assert!(line.is_ascii());
        let result: Value = serde_json::from_str(line.strip_prefix(PREFIX).unwrap()).unwrap();
        assert_eq!(result["v"], 2);
        assert_eq!(result["status"], status);
        assert_eq!(result["reason"].as_str(), reason);
        assert!(result.get("reason").is_some());
        let left_out = result["left_out"].as_array().expect("omissions array");
        assert_eq!(result["left_out_articles"], left_out.len());
        if !matches!(status, "exported" | "nothing_new") {
            assert!(left_out.is_empty());
        }
        result
    }

    pub fn crash(&self, code: i32) {
        self.assert_exit_code(code);
        assert!(
            !self.stdout.lines().any(|line| line.starts_with(PREFIX)),
            "{}",
            self.stdout
        );
    }

    fn assert_exit_code(&self, code: i32) {
        assert_eq!(
            self.code,
            Some(code),
            "{}\n{}\n{}",
            self.stdout,
            self.stderr,
            self.engine_log
        );
    }
}
