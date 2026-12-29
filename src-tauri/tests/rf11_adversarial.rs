use reelfinch_lib::community::{
    build_about_info, should_show_community_prompt, validate_external_url,
    TELEGRAM_CHANNEL_URL, WEBVIEW2_DOWNLOAD_URL,
};
use reelfinch_lib::store::AppStore;
use std::fs;
use std::path::PathBuf;

#[test]
fn rf11_external_url_allowlist_blocks_injection_and_unknown_hosts() {
    assert_eq!(
        validate_external_url(TELEGRAM_CHANNEL_URL, None).ok().as_deref(),
        Some(TELEGRAM_CHANNEL_URL)
    );
    assert_eq!(
        validate_external_url(WEBVIEW2_DOWNLOAD_URL, None).ok().as_deref(),
        Some(WEBVIEW2_DOWNLOAD_URL)
    );
    let sample_repo = "https://github.com/reelfinch-org/reelfinch";
    assert_eq!(
        validate_external_url(sample_repo, Some(sample_repo)).ok().as_deref(),
        Some(sample_repo)
    );
    for bad in [
        "javascript:alert(1)",
        "file:///C:/Windows/win.ini",
        "https://evil.example/",
        "http://t.me/ApkBlitz",
        "https://t.me/OtherChannel",
        "https://github.com/evil-org/reelfinch",
        "data:text/html,<script>alert(1)</script>",
    ] {
        assert!(
            validate_external_url(bad, Some(sample_repo)).is_err(),
            "Expected allowlist rejection for {bad}"
        );
    }
}

#[test]
fn rf11_community_prompt_threshold_and_dismissal_persist() {
    assert!(!should_show_community_prompt(4, false, 5));
    assert!(should_show_community_prompt(5, false, 5));
    assert!(!should_show_community_prompt(5, true, 5));

    let tmp_dir = std::env::temp_dir().join(format!(
        "reelfinch_rf11_test_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    fs::create_dir_all(&tmp_dir).expect("mkdir");
    let store = AppStore::open_at(tmp_dir.clone()).expect("store");
    let mut s = store.load_settings().expect("load");
    assert_eq!(s.completed_downloads_count, 0);
    assert!(!s.community_prompt_dismissed);

    for expected in 1..=5 {
        s = store.increment_completed_downloads_count().expect("inc");
        assert_eq!(s.completed_downloads_count, expected);
    }
    let about_shown = build_about_info(&s, None, 5);
    assert!(about_shown.show_community_prompt);
    assert_eq!(about_shown.telegram_url, TELEGRAM_CHANNEL_URL);

    let dismissed = store
        .update_settings(reelfinch_lib::models::SettingsPatch {
            community_prompt_dismissed: Some(true),
            ..Default::default()
        })
        .expect("dismiss");
    let about_hidden = build_about_info(&dismissed, None, 5);
    assert!(!about_hidden.show_community_prompt);
    let _ = fs::remove_dir_all(&tmp_dir);
}

#[test]
fn rf11_readme_notice_and_hero_svg_hygiene() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let readme = fs::read_to_string(root.join("README.md")).expect("README.md exists");
    let notice = fs::read_to_string(root.join("NOTICE")).expect("NOTICE exists");
    let readme_ar = fs::read_to_string(root.join("README.ar.md")).expect("README.ar.md exists");
    let hero_dark = fs::read_to_string(root.join("docs/assets/hero-banner-dark.svg"))
        .expect("dark hero svg exists");
    let hero_light = fs::read_to_string(root.join("docs/assets/hero-banner-light.svg"))
        .expect("light hero svg exists");

    for (label, text) in [
        ("README.md", &readme),
        ("README.ar.md", &readme_ar),
        ("NOTICE", &notice),
        ("hero-banner-dark.svg", &hero_dark),
        ("hero-banner-light.svg", &hero_light),
    ] {
        assert!(!text.contains('\u{2014}'), "em dash found in {label}");
        assert!(!text.contains('\u{2013}'), "en dash found in {label}");
        assert!(!text.contains('@'), "unexpected '@' (email/handle check) in {label}");
    }
    assert!(readme.contains("https://t.me/ApkBlitz"));
    assert!(notice.contains("Copyright (c) 2026 ReelFinch Project"));
    assert!(notice.contains("GPL-3.0-only"));
    // Every local asset each README points to must exist on disk.
    for (label, text) in [("README.md", &readme), ("README.ar.md", &readme_ar)] {
        let assets: Vec<&str> = text
            .split('"')
            .filter(|part| part.starts_with("docs/assets/"))
            .collect();
        assert!(assets.contains(&"docs/assets/hero-banner-dark.svg"), "dark hero missing in {label}");
        assert!(assets.contains(&"docs/assets/hero-banner-light.svg"), "light hero missing in {label}");
        for asset in assets {
            assert!(root.join(asset).is_file(), "{label} points to a missing file: {asset}");
        }
    }

    if let Ok(user) = std::env::var("USERNAME") {
        if user.len() >= 4 {
            assert!(
                !readme.to_lowercase().contains(&user.to_lowercase()),
                "host username leaked in README.md"
            );
            assert!(
                !readme_ar.to_lowercase().contains(&user.to_lowercase()),
                "host username leaked in README.ar.md"
            );
            assert!(
                !notice.to_lowercase().contains(&user.to_lowercase()),
                "host username leaked in NOTICE"
            );
        }
    }
}
