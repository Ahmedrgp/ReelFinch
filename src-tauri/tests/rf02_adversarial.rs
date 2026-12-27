use reelfinch_lib::backup::{export_backup_zip, import_backup_zip, import_backup_zip_with_hook, sha256_hex_lower};
use reelfinch_lib::dpapi::{protect_secret, unprotect_secret, DPAPI_PREFIX};
use reelfinch_lib::error::AppError;
use reelfinch_lib::migration::{
    detect_legacy_byload_data, migrate_from_legacy_byload, preview_legacy_migration,
    rollback_legacy_migration,
};
use reelfinch_lib::models::{
    ConflictPolicy, DownloadFormat, HistoryEntry, Language, PostQueueAction, SettingsPatch,
    TaskRecord, TaskStatus,
};
use reelfinch_lib::queue::{evaluate_power_action, PowerActionExecutor, QueueIndex};
use reelfinch_lib::store::{AppStore, ERROR_LOG_MAX_BYTES};
use reelfinch_lib::verify::{
    attempt_stage_dir, commit_staged_file, path_looks_outside_dir, resolve_conflict_plan,
    sanitize_filename_segment, ConflictPlan,
};
use serde_json::json;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

fn temp_dir(label: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("rf02_{label}_{}", uuid::Uuid::new_v4().simple()));
    let _ = fs::create_dir_all(&p);
    p
}

fn dir_hashes(dir: &Path) -> Result<BTreeMap<String, String>, Box<dyn std::error::Error>> {
    let mut map = BTreeMap::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_file() {
            let name = entry.file_name().to_string_lossy().to_string();
            map.insert(name, sha256_hex_lower(&fs::read(&path)?));
        }
    }
    Ok(map)
}

fn write_custom_backup_zip(
    out: &Path,
    format: &str,
    settings: &[u8],
    history: &[u8],
    archive: &[u8],
    extra_entry: Option<(&str, &[u8])>,
    corrupt_hash_of: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut hashes = BTreeMap::new();
    hashes.insert("settings.json".to_string(), sha256_hex_lower(settings));
    hashes.insert("history.json".to_string(), sha256_hex_lower(history));
    hashes.insert("archive.txt".to_string(), sha256_hex_lower(archive));
    if let Some(target) = corrupt_hash_of {
        hashes.insert(target.to_string(), "0".repeat(64));
    }
    let manifest = serde_json::to_vec(&json!({
        "format": format,
        "created_at": "2026-12-27T00:00:00Z",
        "hashes": hashes
    }))?;

    let f = File::create(out)?;
    let mut w = ZipWriter::new(f);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, data) in [
        ("manifest.json", manifest.as_slice()),
        ("settings.json", settings),
        ("history.json", history),
        ("archive.txt", archive),
    ] {
        w.start_file(name, opts)?;
        w.write_all(data)?;
    }
    if let Some((ename, edata)) = extra_entry {
        w.start_file(ename, opts)?;
        w.write_all(edata)?;
    }
    w.finish()?;
    Ok(())
}

struct MockExec(Arc<AtomicUsize>);
impl PowerActionExecutor for MockExec {
    fn execute(&self, action: PostQueueAction) -> Result<String, AppError> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(format!("executed:{action:?}"))
    }
}

#[test]
fn backup_export_strips_proxy_and_import_rolls_back_byte_for_byte() -> Result<(), Box<dyn std::error::Error>> {
    let root = temp_dir("backup_tx");
    let src_dir = root.join("src_store");
    let dst_dir = root.join("dst_store");
    let zip_path = root.join("rf_backup.zip");

    let src = AppStore::open_at(src_dir.clone())?;
    let secret_proxy = "http://user:s3cr3t@127.0.0.1:8080";
    src.update_settings(SettingsPatch {
        language: Some(Language::En),
        concurrent_downloads: Some(3),
        proxy_url: Some(secret_proxy.to_string()),
        ..Default::default()
    })?;

    // Verify on-disk settings.json uses DPAPI and never stores plaintext password.
    let on_disk_src = fs::read_to_string(&src.settings_path)?;
    assert!(on_disk_src.contains(DPAPI_PREFIX));
    assert!(!on_disk_src.contains("s3cr3t"));
    assert_eq!(src.load_decrypted_proxy()?, secret_proxy);

    src.add_history_entry(HistoryEntry {
        entry_id: "new_h1".to_string(),
        task_id: 10,
        attempt_id: "att10".to_string(),
        title: "NewVideo.mp4".to_string(),
        url: "http://127.0.0.1/new.mp4".to_string(),
        format: DownloadFormat::Mp4,
        dest_dir: root.to_string_lossy().to_string(),
        filepath: root.join("NewVideo.mp4").to_string_lossy().to_string(),
        file_size_bytes: 1234,
        completed_at: "2026-12-27 00:00:00".to_string(),
        sidecar_paths: Vec::new(),
    })?;
    src.save_archive_entries(&["youtube new_arc_1".to_string()])?;

    let exp = export_backup_zip(&src, &zip_path)?;
    assert!(exp.proxy_stripped);

    // Ensure exported ZIP contains NO proxy password or DPAPI blob.
    {
        let mut za = zip::ZipArchive::new(File::open(&zip_path)?)?;
        let mut s_txt = String::new();
        std::io::Read::read_to_string(&mut za.by_name("settings.json")?, &mut s_txt)?;
        assert!(!s_txt.contains("s3cr3t"));
        assert!(!s_txt.contains(DPAPI_PREFIX));
    }

    // Seed destination with OLD distinct state across all 3 files.
    let dst = AppStore::open_at(dst_dir.clone())?;
    dst.update_settings(SettingsPatch {
        language: Some(Language::Ar),
        concurrent_downloads: Some(1),
        ..Default::default()
    })?;
    dst.add_history_entry(HistoryEntry {
        entry_id: "old_h1".to_string(),
        task_id: 1,
        attempt_id: "att1".to_string(),
        title: "OldVideo.mp4".to_string(),
        url: "http://127.0.0.1/old.mp4".to_string(),
        format: DownloadFormat::Mp4,
        dest_dir: root.to_string_lossy().to_string(),
        filepath: root.join("OldVideo.mp4").to_string_lossy().to_string(),
        file_size_bytes: 99,
        completed_at: "2026-12-26 12:00:00".to_string(),
        sidecar_paths: Vec::new(),
    })?;
    dst.save_archive_entries(&["youtube old_arc_1".to_string()])?;

    let pre_settings = fs::read(&dst.settings_path)?;
    let pre_history = fs::read(&dst.history_path)?;
    let pre_archive = fs::read(&dst.archive_path)?;

    // Inject failure right after step 1 (settings.json replaced, before history.json).
    let r1 = import_backup_zip_with_hook(&dst, &zip_path, |step| {
        if step == 1 {
            Err(AppError::io("injected crash after settings replace"))
        } else {
            Ok(())
        }
    });
    assert!(r1.is_err());
    assert_eq!(fs::read(&dst.settings_path)?, pre_settings);
    assert_eq!(fs::read(&dst.history_path)?, pre_history);
    assert_eq!(fs::read(&dst.archive_path)?, pre_archive);

    // Inject failure right after step 2 (settings + history replaced, before archive.txt).
    let r2 = import_backup_zip_with_hook(&dst, &zip_path, |step| {
        if step == 2 {
            Err(AppError::io("injected crash after history replace"))
        } else {
            Ok(())
        }
    });
    assert!(r2.is_err());
    assert_eq!(fs::read(&dst.settings_path)?, pre_settings);
    assert_eq!(fs::read(&dst.history_path)?, pre_history);
    assert_eq!(fs::read(&dst.archive_path)?, pre_archive);

    // Succeed cleanly when no error occurs.
    let ok = import_backup_zip(&dst, &zip_path)?;
    assert_eq!(ok.format, "reelfinch_backup_v1");
    assert_eq!(dst.load_settings()?.language, Language::En);
    assert_eq!(dst.load_history()?.len(), 1);
    assert_eq!(dst.load_history()?[0].entry_id, "new_h1");
    assert_eq!(dst.load_archive_entries()?, vec!["youtube new_arc_1"]);

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

#[test]
fn backup_rejects_tampered_traversal_nonzip_and_accepts_legacy_formats() -> Result<(), Box<dyn std::error::Error>> {
    let root = temp_dir("backup_adv");
    let store = AppStore::open_at(root.join("store"))?;
    store.save_archive_entries(&["youtube intact".to_string()])?;
    let before = fs::read(&store.archive_path)?;

    let s = br#"{"language":"en","default_quality":"720"}"#;
    let h = br#"{"version":1,"entries":[{"entry_id":"l1","title":"Leg","url":"http://127.0.0.1/a.mp4","download_type":"video","filepath":"D:\\a.mp4"}]}"#;
    let a = b"youtube legacy_id_1\nyoutube legacy_id_1\n# comment\nyoutube legacy_id_2\n";

    // Non-ZIP
    let non_zip = root.join("not.zip");
    fs::write(&non_zip, b"not a zip archive")?;
    assert!(import_backup_zip(&store, &non_zip).is_err());

    // Tampered SHA-256
    let tampered = root.join("tampered.zip");
    write_custom_backup_zip(&tampered, "byload_backup_v1", s, h, a, None, Some("archive.txt"))?;
    assert!(import_backup_zip(&store, &tampered).is_err());

    // Path traversal entry
    let trav = root.join("traversal.zip");
    write_custom_backup_zip(&trav, "byload_backup_v1", s, h, a, Some(("../evil.txt", b"x")), None)?;
    assert!(import_backup_zip(&store, &trav).is_err());

    // Verify live file stayed completely untouched after all 3 rejected imports.
    assert_eq!(fs::read(&store.archive_path)?, before);

    // Accept legacy byload_backup_v1
    let leg1 = root.join("byload_v1.zip");
    write_custom_backup_zip(&leg1, "byload_backup_v1", s, h, a, None, None)?;
    let r1 = import_backup_zip(&store, &leg1)?;
    assert_eq!(r1.format, "byload_backup_v1");
    assert_eq!(r1.archive_count, 2);

    // Accept legacy ytdn_backup_v1
    let leg2 = root.join("ytdn_v1.zip");
    write_custom_backup_zip(&leg2, "ytdn_backup_v1", s, h, b"youtube ytdn_id\n", None, None)?;
    let r2 = import_backup_zip(&store, &leg2)?;
    assert_eq!(r2.format, "ytdn_backup_v1");
    assert_eq!(store.load_archive_entries()?, vec!["youtube ytdn_id"]);

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

#[test]
fn legacy_migration_is_nondestructive_handles_dpapi_and_rolls_back() -> Result<(), Box<dyn std::error::Error>> {
    let root = temp_dir("migration");
    let legacy_dir = root.join("legacy_byload");
    let rf_dir = root.join("reelfinch_store");
    fs::create_dir_all(&legacy_dir)?;

    let plain_proxy = "http://miguser:migpass@127.0.0.1:8888";
    let enc_proxy = protect_secret(plain_proxy)?;
    fs::write(
        legacy_dir.join("settings.json"),
        serde_json::to_vec_pretty(&json!({
            "version": 1,
            "language": "en",
            "default_dir": root.to_string_lossy(),
            "default_quality": "720",
            "conflict_policy": "overwrite",
            "concurrent_downloads": 3,
            "rate_limit_kbps": 2048,
            "proxy_url": enc_proxy
        }))?,
    )?;
    fs::write(
        legacy_dir.join("queue.json"),
        serde_json::to_vec_pretty(&json!({
            "version": 1,
            "next_task_id": 20,
            "tasks": [
                {"task_id": 1, "title": "ActiveTask", "url": "http://127.0.0.1/a.mp4", "status_key": "downloading", "download_type": "video", "percent": 42},
                {"task_id": 2, "title": "OrphanChild", "url": "http://127.0.0.1/b.mp4", "status_key": "queued", "download_type": "audio", "parent_task_id": 999}
            ]
        }))?,
    )?;
    fs::write(
        legacy_dir.join("history.json"),
        serde_json::to_vec_pretty(&json!({
            "version": 1,
            "entries": [
                {"entry_id": "lh1", "title": "LegacyDone", "url": "http://127.0.0.1/d.mp4", "download_type": "video", "filepath": "D:\\x.mp4"}
            ]
        }))?,
    )?;
    fs::write(legacy_dir.join("archive.txt"), "youtube abc123\nyoutube def456\n")?;

    let legacy_hashes_before = dir_hashes(&legacy_dir)?;

    // Seed ReelFinch store with distinct pre-migration state.
    let store = AppStore::open_at(rf_dir.clone())?;
    store.update_settings(SettingsPatch {
        language: Some(Language::Ar),
        concurrent_downloads: Some(1),
        ..Default::default()
    })?;
    store.save_archive_entries(&["youtube rf_orig".to_string()])?;
    let rf_settings_before = fs::read(&store.settings_path)?;
    let rf_archive_before = fs::read(&store.archive_path)?;

    let det = detect_legacy_byload_data(Some(&legacy_dir));
    assert!(det.exists && det.has_settings && det.has_queue && det.has_history && det.has_archive);

    let prev = preview_legacy_migration(&legacy_dir)?;
    assert!(prev.dpapi_proxy_present && prev.dpapi_proxy_decryptable);
    assert_eq!(prev.queue_total, 2);
    assert_eq!(prev.queue_active_to_paused, 2);
    assert_eq!(prev.queue_orphaned_parents_cleared, 1);

    let mig = migrate_from_legacy_byload(&store, &legacy_dir)?;
    assert!(mig.migrated_settings && mig.dpapi_proxy_migrated && mig.rollback_available);
    assert_eq!(mig.queue_imported, 2);
    assert_eq!(mig.queue_normalized_paused, 2);
    assert_eq!(mig.orphaned_parents_cleared, 1);
    assert_eq!(mig.history_imported, 1);
    assert_eq!(mig.archive_imported, 2);

    // Assert migrated state and DPAPI decryption.
    let after_settings = store.load_settings()?;
    assert_eq!(after_settings.language, Language::En);
    assert_eq!(after_settings.concurrent_downloads, 3);
    assert_eq!(after_settings.conflict_policy, ConflictPolicy::Overwrite);
    assert!(after_settings.proxy_configured);
    assert_eq!(store.load_decrypted_proxy()?, plain_proxy);

    let (_, q_tasks) = store.load_queue()?;
    assert_eq!(q_tasks.len(), 2);
    assert!(q_tasks.iter().all(|t| t.status == TaskStatus::Paused));
    assert!(q_tasks.iter().all(|t| t.parent_task_id.is_none()));

    // Legacy source directory MUST be byte-for-byte unchanged!
    assert_eq!(dir_hashes(&legacy_dir)?, legacy_hashes_before);

    // Rollback must restore ReelFinch's exact pre-migration state.
    let rb = rollback_legacy_migration(&store)?;
    assert!(rb.restored);
    assert_eq!(fs::read(&store.settings_path)?, rf_settings_before);
    assert_eq!(fs::read(&store.archive_path)?, rf_archive_before);
    assert!(!store.queue_path.exists());
    assert!(!store.history_path.exists());

    // Source directory still byte-for-byte unchanged.
    assert_eq!(dir_hashes(&legacy_dir)?, legacy_hashes_before);
    assert!(unprotect_secret(&enc_proxy).is_ok());

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

#[test]
fn partial_failure_queue_staging_and_log_rotation() -> Result<(), Box<dyn std::error::Error>> {
    // 1. Partial failure 1/99 never marks finished or executes shutdown power action.
    let mut tasks = vec![TaskRecord {
        task_id: 1,
        attempt_id: "g".to_string(),
        title: "Playlist".to_string(),
        url: String::new(),
        format: DownloadFormat::Mp4,
        dest_dir: "D:\\x".to_string(),
        status: TaskStatus::Queued,
        percent: 0.0,
        downloaded_bytes: 0,
        total_bytes: None,
        speed_bps: None,
        eta_secs: None,
        filepath: None,
        file_size_bytes: None,
        error_detail: None,
        parent_task_id: None,
        is_parent: true,
        child_summary: None,
        use_archive: false,
        conflict_policy: ConflictPolicy::Rename,
        quality_override: None,
        options: reelfinch_lib::models::DownloadOptions::default(),
        duplicate_key: None,
        updated_at_ms: 0,
    }];
    for i in 2..=101u64 {
        tasks.push(TaskRecord {
            task_id: i,
            attempt_id: format!("a{i}"),
            title: format!("V{i}"),
            url: format!("http://127.0.0.1/{i}.mp4"),
            format: DownloadFormat::Mp4,
            dest_dir: "D:\\x".to_string(),
            status: if i == 2 { TaskStatus::Finished } else { TaskStatus::Error },
            percent: if i == 2 { 100.0 } else { 0.0 },
            downloaded_bytes: 0,
            total_bytes: None,
            speed_bps: None,
            eta_secs: None,
            filepath: None,
            file_size_bytes: None,
            error_detail: None,
            parent_task_id: Some(1),
            is_parent: false,
            child_summary: None,
            use_archive: false,
            conflict_policy: ConflictPolicy::Rename,
            quality_override: None,
            options: reelfinch_lib::models::DownloadOptions::default(),
            duplicate_key: None,
            updated_at_ms: 0,
        });
    }
    let q = QueueIndex::from_tasks(1, tasks);
    assert_eq!(q.get(1).map(|p| p.status), Some(TaskStatus::PartialFailure));
    let calls = Arc::new(AtomicUsize::new(0));
    let exec = MockExec(Arc::clone(&calls));
    let pa = evaluate_power_action(PostQueueAction::Shutdown, &q.summary(), false, &exec);
    assert!(pa.as_ref().map(|p| !p.executed).unwrap_or(false));
    assert_eq!(calls.load(Ordering::SeqCst), 0);

    // 2. Clean staged commit & conflict policy & sibling prefix security.
    let root = temp_dir("stage_commit");
    let dest = root.join("dl");
    fs::create_dir_all(&dest)?;
    let stage = attempt_stage_dir(&dest, "abc123");
    fs::create_dir_all(&stage)?;
    let staged_file = stage.join("clip.mp4");
    fs::write(&staged_file, b"hello media")?;

    let plan = resolve_conflict_plan(&dest, "clip.mp4", ConflictPolicy::Rename)?;
    let target = match plan {
        ConflictPlan::MoveTo { target, .. } => target,
        _ => return Err("expected MoveTo".into()),
    };
    let committed = commit_staged_file(&staged_file, &dest, &target, false, &stage)?;
    assert_eq!(committed.file_name().and_then(|n| n.to_str()), Some("clip.mp4"));
    assert!(!stage.exists());
    assert!(path_looks_outside_dir(&dest, &root.join("dl2").join("evil.mp4")));
    assert_eq!(sanitize_filename_segment("CON.txt", "f", 50), "_CON.txt");

    // 3. Rotating sanitized error.log
    let store = AppStore::open_at(root.join("logs"))?;
    let big = "x".repeat(ERROR_LOG_MAX_BYTES as usize + 128);
    store.append_error_log("t", &format!("http://a:pw@127.0.0.1/ {big}"))?;
    store.append_error_log("t2", "after rotation token=secret999")?;
    assert!(store.data_dir().join("error.log.1").is_file());
    let tail = store.read_error_log_tail(10)?;
    assert!(!tail.contains("secret999"));
    assert!(tail.contains("token=[REDACTED]"));

    let _ = fs::remove_dir_all(&root);
    Ok(())
}
