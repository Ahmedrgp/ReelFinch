use reelfinch_lib::app_updater::{
    recover_interrupted_portable_tx, sha256_hex, PortableUpdateTxJournal, TouchedFileRecord,
    BACKUP_DIR_NAME, TX_JOURNAL_FILE,
};
use reelfinch_lib::error::AppError;
use reelfinch_lib::models::{
    ConflictPolicy, DownloadFormat, DownloadOptions, TaskRecord, TaskStatus,
};
use reelfinch_lib::monitor::{
    poll_subscription, subscribe_channel, ChannelFeed, ChannelFeedEntry, ChannelFeedFetcher,
};
use reelfinch_lib::store::{now_ms, AppStore};
use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::sync::Mutex;

#[cfg(windows)]
use std::os::windows::fs::OpenOptionsExt;

fn make_task(id: u64, attempt: &str, status: TaskStatus) -> TaskRecord {
    TaskRecord {
        task_id: id,
        attempt_id: attempt.to_string(),
        title: format!("RF08 Task {id}"),
        url: format!("http://127.0.0.1/media_{id}.mp4"),
        format: DownloadFormat::Mp4,
        dest_dir: ".".to_string(),
        status,
        percent: 25.0,
        downloaded_bytes: 250,
        total_bytes: Some(1000),
        speed_bps: None,
        eta_secs: None,
        filepath: None,
        file_size_bytes: None,
        error_detail: None,
        parent_task_id: None,
        is_parent: false,
        child_summary: None,
        use_archive: false,
        conflict_policy: ConflictPolicy::Rename,
        quality_override: None,
        options: DownloadOptions::default(),
        duplicate_key: None,
        updated_at_ms: now_ms(),
    }
}

struct SeqFetcher {
    responses: Mutex<Vec<Result<ChannelFeed, AppError>>>,
}

impl ChannelFeedFetcher for SeqFetcher {
    fn fetch_channel_feed(&self, _channel_url: &str) -> Result<ChannelFeed, AppError> {
        let mut g = self.responses.lock().unwrap();
        if g.len() > 1 {
            g.remove(0)
        } else {
            g[0].clone()
        }
    }
}

#[test]
fn rf08_queue_save_recovery_merges_without_duplicates_and_clears() {
    let root = std::env::temp_dir().join(format!("rf08_qrec_{}", uuid::Uuid::new_v4().simple()));
    let store = AppStore::open_at(root.clone()).unwrap();

    let t1 = make_task(1, "rf08_att_1", TaskStatus::Paused);
    let t2 = make_task(2, "rf08_att_2", TaskStatus::Downloading);
    store.save_queue(2, std::slice::from_ref(&t1)).unwrap();

    // Write emergency recovery snapshot containing both t1 (already saved) and t2 (unsaved).
    store
        .save_queue_recovery(3, &[t1.clone(), t2.clone()])
        .unwrap();
    assert!(store.queue_recovery_path.is_file());

    // Reload merges t2 without duplicating t1, normalizes active -> paused, clears recovery file.
    let (next_id, loaded) = store.load_queue().unwrap();
    assert_eq!(next_id, 3);
    assert_eq!(loaded.len(), 2);
    assert_eq!(
        loaded.iter().filter(|t| t.attempt_id == "rf08_att_1").count(),
        1
    );
    assert_eq!(
        loaded
            .iter()
            .find(|t| t.attempt_id == "rf08_att_2")
            .unwrap()
            .status,
        TaskStatus::Paused
    );
    assert!(!store.queue_recovery_path.exists());

    // Persist and reload again to confirm idempotency.
    store.save_queue(next_id, &loaded).unwrap();
    let (_, reloaded) = store.load_queue().unwrap();
    assert_eq!(reloaded.len(), 2);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn rf08_monitor_partial_enqueue_error_retains_last_error_and_retries_only_failed_entry() {
    let root = std::env::temp_dir().join(format!("rf08_mon_{}", uuid::Uuid::new_v4().simple()));
    let dl = root.join("dl");
    fs::create_dir_all(&dl).unwrap();
    let store = AppStore::open_at(root.join("store")).unwrap();

    let feed_base = ChannelFeed {
        title: Some("RF08 Partial Channel".to_string()),
        entries: vec![],
    };
    let feed_batch = ChannelFeed {
        title: Some("RF08 Partial Channel".to_string()),
        entries: vec![
            ChannelFeedEntry {
                id: "entry_ok_1".into(),
                title: "Entry OK 1".into(),
                url: "http://127.0.0.1/entry_ok_1.mp4".into(),
            },
            ChannelFeedEntry {
                id: "entry_fail_2".into(),
                title: "Entry Fail 2".into(),
                url: "http://127.0.0.1/entry_fail_2.mp4".into(),
            },
        ],
    };

    let fetcher = SeqFetcher {
        responses: Mutex::new(vec![
            Ok(feed_base),
            Ok(feed_batch.clone()),
            Ok(feed_batch),
        ]),
    };

    let sub = subscribe_channel(
        &store,
        &fetcher,
        "https://example.com/@rf08partial",
        None,
        15,
        "1080",
        DownloadFormat::Mp4,
        &dl.to_string_lossy(),
    )
    .unwrap();

    // Poll 1: entry 1 succeeds, entry 2 fails.
    let mut enqueued_poll1 = Vec::new();
    let res1 = poll_subscription(
        &store,
        &fetcher,
        &sub.id,
        &HashSet::new(),
        &HashSet::new(),
        |_, entry| {
            if entry.id == "entry_fail_2" {
                Err(AppError::io("simulated transient queue error"))
            } else {
                enqueued_poll1.push(entry.id.clone());
                Ok(101)
            }
        },
    )
    .unwrap();

    assert_eq!(res1.new_enqueued, 1);
    assert_eq!(res1.failed_entries, 1);
    assert_eq!(enqueued_poll1, vec!["entry_ok_1".to_string()]);
    let err1 = res1.error.expect("last_error must remain populated on partial failure");
    assert!(err1.contains("1 failed while 1 succeeded"), "unexpected error: {err1}");

    let stored_after_1 = store.load_subscriptions().unwrap();
    let s1 = &stored_after_1[0];
    assert!(s1.seen_ids.contains(&"entry_ok_1".to_string()));
    assert!(
        !s1.seen_ids.contains(&"entry_fail_2".to_string()),
        "failed entry MUST NOT be added to seen_ids"
    );
    assert_eq!(s1.last_error.as_deref(), Some(err1.as_str()));

    // Poll 2: entry 2 now succeeds; entry 1 is skipped as already seen; last_error clears.
    let mut enqueued_poll2 = Vec::new();
    let res2 = poll_subscription(
        &store,
        &fetcher,
        &sub.id,
        &HashSet::new(),
        &HashSet::new(),
        |_, entry| {
            enqueued_poll2.push(entry.id.clone());
            Ok(102)
        },
    )
    .unwrap();

    assert_eq!(res2.new_enqueued, 1);
    assert_eq!(res2.failed_entries, 0);
    assert_eq!(res2.skipped_existing, 1);
    assert!(res2.error.is_none());
    assert_eq!(enqueued_poll2, vec!["entry_fail_2".to_string()]);
    assert!(store.load_subscriptions().unwrap()[0].last_error.is_none());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn rf08_portable_journal_retains_backup_on_restore_failure_and_cleans_after_recovery() {
    let root = std::env::temp_dir().join(format!("rf08_tx_{}", uuid::Uuid::new_v4().simple()));
    let app_dir = root.join("portable_app");
    let bak_dir = app_dir.join(BACKUP_DIR_NAME);
    let data_dir = app_dir.join("data");
    fs::create_dir_all(&bak_dir).unwrap();
    fs::create_dir_all(&data_dir).unwrap();

    let orig_bytes = b"ORIGINAL_V100_BINARY_BYTES".to_vec();
    let orig_sha = sha256_hex(&orig_bytes);
    fs::write(app_dir.join("reelfinch.exe"), b"PARTIAL_V101_BYTES").unwrap();
    fs::write(data_dir.join("history.json"), b"{\"keep\":true}").unwrap();

    // Write journal pointing to missing backup file -> recovery MUST fail and retain backup + journal!
    let journal = PortableUpdateTxJournal {
        state: "swapping".to_string(),
        from_version: "1.0.0".to_string(),
        to_version: "1.0.1".to_string(),
        backup_dir: BACKUP_DIR_NAME.to_string(),
        touched_files: vec![TouchedFileRecord {
            rel_path: "reelfinch.exe".to_string(),
            had_backup: true,
            backup_rel: Some("reelfinch.exe".to_string()),
            old_sha256: Some(orig_sha),
        }],
        restore_errors: Vec::new(),
        updated_at_ms: now_ms(),
    };
    let jpath = app_dir.join(TX_JOURNAL_FILE);
    fs::write(&jpath, serde_json::to_string_pretty(&journal).unwrap()).unwrap();

    let err = recover_interrupted_portable_tx(&app_dir);
    assert!(err.is_err(), "missing backup must surface error");
    assert!(bak_dir.exists(), ".rf_update_backup must be retained on restore failure");
    assert!(jpath.exists(), ".rf_update_tx.json must be retained on restore failure");
    assert_eq!(
        fs::read(data_dir.join("history.json")).unwrap(),
        b"{\"keep\":true}"
    );

    // Restore intact backup file -> recovery now succeeds, verifies SHA-256, and cleans up metadata!
    fs::write(bak_dir.join("reelfinch.exe"), &orig_bytes).unwrap();
    let ok = recover_interrupted_portable_tx(&app_dir).unwrap();
    assert!(ok.is_some());
    assert_eq!(fs::read(app_dir.join("reelfinch.exe")).unwrap(), orig_bytes);
    assert!(!bak_dir.exists());
    assert!(!jpath.exists());
    assert_eq!(
        fs::read(data_dir.join("history.json")).unwrap(),
        b"{\"keep\":true}"
    );

    let _ = fs::remove_dir_all(&root);
}

#[cfg(windows)]
#[test]
fn rf08_real_locked_queue_json_preserves_prior_bytes_and_recovers_on_retry() {
    let root = std::env::temp_dir().join(format!("rf08_lock_{}", uuid::Uuid::new_v4().simple()));
    let store = AppStore::open_at(root.clone()).unwrap();

    let t1 = make_task(1, "lock_att_1", TaskStatus::Paused);
    let t2 = make_task(2, "lock_att_2", TaskStatus::Paused);
    store.save_queue(2, std::slice::from_ref(&t1)).unwrap();
    let prior_bytes = fs::read(&store.queue_path).unwrap();

    // Acquire real Windows exclusive handle (FILE_SHARE_NONE = share_mode(0)) on queue.json.
    let lock_handle = OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(0)
        .open(&store.queue_path)
        .unwrap();

    // AppStore::save_queue MUST fail cleanly while locked!
    let save_err = store.save_queue(3, &[t1.clone(), t2.clone()]);
    assert!(save_err.is_err(), "locked queue.json must surface IO error");

    // Emergency recovery snapshot still succeeds inside the same folder!
    store
        .save_queue_recovery(3, &[t1.clone(), t2.clone()])
        .unwrap();
    assert!(store.queue_recovery_path.is_file());

    // Release exclusive OS lock -> verify prior queue.json bytes were NEVER truncated/corrupted!
    drop(lock_handle);
    assert_eq!(
        fs::read(&store.queue_path).unwrap(),
        prior_bytes,
        "prior queue.json bytes must remain intact after failed atomic replace"
    );

    // Retry succeeds cleanly and removes queue.recovery.json!
    store.save_queue(3, &[t1, t2]).unwrap();
    assert!(!store.queue_recovery_path.exists());
    let (_, loaded) = store.load_queue().unwrap();
    assert_eq!(loaded.len(), 2);

    let _ = fs::remove_dir_all(&root);
}
