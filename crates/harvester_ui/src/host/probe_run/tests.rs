//! Window labels, page deadlines and results from the main thread.

use super::*;

fn main_thread_result_deadline() -> Instant {
    Instant::now() + Duration::from_secs(1)
}

#[test]
fn main_thread_result_returns_the_inner_operation_result() {
    let (sender, receiver) = mpsc::sync_channel::<Result<(), String>>(1);
    sender
        .send(Err("webview operation failed".to_string()))
        .unwrap();

    assert_eq!(
        await_main_thread_result(
            Ok(()),
            receiver,
            harvester_ui_bridge::probe::ProbeCase::TypicalScope,
            "window replacement",
            main_thread_result_deadline(),
        ),
        Err("webview operation failed".to_string())
    );
}

#[test]
fn main_thread_result_returns_successful_operation_value() {
    let (sender, receiver) = mpsc::sync_channel(1);
    sender.send(Ok(42)).unwrap();

    assert_eq!(
        await_main_thread_result(
            Ok(()),
            receiver,
            harvester_ui_bridge::probe::ProbeCase::TypicalScope,
            "window replacement",
            main_thread_result_deadline(),
        ),
        Ok(42)
    );
}

#[test]
fn main_thread_result_propagates_queue_failure() {
    let (_sender, receiver) = mpsc::sync_channel::<Result<(), String>>(1);

    assert_eq!(
        await_main_thread_result(
            Err("main-thread queue unavailable".to_string()),
            receiver,
            harvester_ui_bridge::probe::ProbeCase::TypicalScope,
            "window replacement",
            main_thread_result_deadline(),
        ),
        Err("main-thread queue unavailable".to_string())
    );
}

#[test]
fn main_thread_result_reports_a_disconnected_result_channel() {
    let (sender, receiver) = mpsc::sync_channel::<Result<(), String>>(1);
    drop(sender);

    let error = await_main_thread_result(
        Ok(()),
        receiver,
        harvester_ui_bridge::probe::ProbeCase::TypicalScope,
        "window replacement",
        main_thread_result_deadline(),
    )
    .expect_err("a disconnected main-thread result channel must fail");

    assert!(error.starts_with("main-thread window replacement did not return a result:"));
}

#[test]
fn main_thread_result_times_out_at_the_page_deadline() {
    let (_sender, receiver) = mpsc::sync_channel::<Result<(), String>>(1);

    let error = await_main_thread_result(
        Ok(()),
        receiver,
        harvester_ui_bridge::probe::ProbeCase::TypicalScope,
        "window replacement",
        Instant::now(),
    )
    .expect_err("a stalled main-thread operation must time out");

    assert!(error.starts_with("main-thread window replacement timed out after"));
}

#[test]
fn probe_window_labels_are_distinct_and_derived_from_case_slugs() {
    let labels = harvester_ui_bridge::probe::ProbeCase::ALL.map(probe_window_label);

    for (case, label) in harvester_ui_bridge::probe::ProbeCase::ALL
        .into_iter()
        .zip(&labels)
    {
        assert_eq!(label, &format!("probe-{}", case.slug()));
    }
    for (index, label) in labels.iter().enumerate() {
        assert!(!labels[..index].contains(label));
    }
}

#[test]
fn probe_page_deadline_uses_the_per_step_timeout_when_it_expires_first() {
    let now = Instant::now();
    let watchdog_deadline = now + harvester_ui_bridge::probe::PROBE_HOST_WATCHDOG;

    assert_eq!(
        probe_page_deadline(now, watchdog_deadline),
        now + harvester_ui_bridge::probe::PROBE_PAGE_RESPONSE_TIMEOUT
    );
}

#[test]
fn probe_page_deadline_uses_the_overall_watchdog_when_it_expires_first() {
    let now = Instant::now();
    let watchdog_deadline = now + Duration::from_secs(1);

    assert_eq!(
        probe_page_deadline(now, watchdog_deadline),
        watchdog_deadline
    );
}
