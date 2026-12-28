use crate::models::Language;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompletionNotice {
    pub title: String,
    pub body: String,
    pub item_count: usize,
    pub privacy_masked: bool,
    pub filepath: Option<String>,
    pub folder: Option<String>,
    pub is_grouped: bool,
}

#[derive(Default)]
pub struct NotificationGrouper {
    pending: VecDeque<(String, String, String)>, // (title, filepath, dest_dir)
    last_added_ms: u64,
}

impl NotificationGrouper {
    pub const GROUP_WINDOW_MS: u64 = 2500;

    pub fn push_completed(&mut self, title: String, filepath: String, dest_dir: String, now_ms: u64) {
        self.pending.push_back((title, filepath, dest_dir));
        self.last_added_ms = now_ms;
    }

    pub fn flush_if_ready(
        &mut self,
        now_ms: u64,
        force: bool,
        lang: Language,
        privacy_mode: bool,
    ) -> Option<CompletionNotice> {
        if self.pending.is_empty() {
            return None;
        }
        if !force && now_ms.saturating_sub(self.last_added_ms) < Self::GROUP_WINDOW_MS {
            return None;
        }
        let items: Vec<(String, String, String)> = self.pending.drain(..).collect();
        let count = items.len();
        if count == 1 {
            let (raw_title, filepath, dest_dir) = &items[0];
            let (title, body) = if privacy_mode {
                match lang {
                    Language::Ar => (
                        "اكتمل التنزيل".to_string(),
                        "اكتمل التنزيل · ملف واحد".to_string(),
                    ),
                    Language::En => (
                        "Download finished".to_string(),
                        "Download finished · 1 file".to_string(),
                    ),
                }
            } else {
                let safe_title: String = raw_title.chars().take(60).collect();
                match lang {
                    Language::Ar => ("اكتمل التنزيل".to_string(), safe_title),
                    Language::En => ("Download finished".to_string(), safe_title),
                }
            };
            Some(CompletionNotice {
                title,
                body,
                item_count: 1,
                privacy_masked: privacy_mode,
                filepath: if privacy_mode { None } else { Some(filepath.clone()) },
                folder: Some(dest_dir.clone()),
                is_grouped: false,
            })
        } else {
            let folder = items.first().map(|x| x.2.clone());
            let (title, body) = match lang {
                Language::Ar => (
                    "اكتملت التنزيلات".to_string(),
                    format!("اكتملت التنزيلات · {count} ملفات"),
                ),
                Language::En => (
                    "Downloads finished".to_string(),
                    format!("Downloads finished · {count} files"),
                ),
            };
            Some(CompletionNotice {
                title,
                body,
                item_count: count,
                privacy_masked: privacy_mode,
                filepath: None,
                folder,
                is_grouped: true,
            })
        }
    }
}

/// Emit a native Windows Toast notification via PowerShell WinRT Toast API (best-effort, non-blocking).
/// Honors privacy mode (no titles/filenames when masked) and never embeds sensitive URLs or tokens.
#[cfg(windows)]
pub fn show_windows_toast(notice: &CompletionNotice) {
    let title = xml_escape(&notice.title);
    let body = xml_escape(&notice.body);
    let ps_script = format!(
        r#"
$ErrorActionPreference = 'SilentlyContinue'
[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] > $null
[Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] > $null
$xml = New-Object Windows.Data.Xml.Dom.XmlDocument
$xml.LoadXml('<toast><visual><binding template="ToastGeneric"><text>{title}</text><text>{body}</text></binding></visual></toast>')
$toast = [Windows.UI.Notifications.ToastNotification]::new($xml)
[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('ReelFinch').Show($toast)
"#
    );
    std::thread::spawn(move || {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps_script])
            .creation_flags(0x0800_0000)
            .status();
    });
}

#[cfg(not(windows))]
pub fn show_windows_toast(_notice: &CompletionNotice) {}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_completions_and_masks_titles_in_privacy_mode() {
        let mut g = NotificationGrouper::default();
        g.push_completed("Private Video Title".to_string(), r"D:\dl\secret.mp4".to_string(), r"D:\dl".to_string(), 1000);
        // Not ready before window expires
        assert!(g.flush_if_ready(1500, false, Language::En, true).is_none());
        let n1 = g.flush_if_ready(4000, false, Language::En, true).unwrap();
        assert_eq!(n1.item_count, 1);
        assert!(!n1.body.contains("Private"));
        assert!(n1.filepath.is_none());

        // Grouped summary
        g.push_completed("A".to_string(), r"D:\dl\a.mp4".to_string(), r"D:\dl".to_string(), 5000);
        g.push_completed("B".to_string(), r"D:\dl\b.mp4".to_string(), r"D:\dl".to_string(), 5500);
        let n2 = g.flush_if_ready(9000, false, Language::Ar, false).unwrap();
        assert!(n2.is_grouped);
        assert_eq!(n2.item_count, 2);
        assert!(n2.body.contains("2"));
    }
}
