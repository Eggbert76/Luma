use std::{
    collections::VecDeque,
    fs,
    path::PathBuf,
    sync::{Mutex, OnceLock},
};
static EVENTS: OnceLock<Mutex<VecDeque<&'static str>>> = OnceLock::new();
fn events() -> &'static Mutex<VecDeque<&'static str>> {
    EVENTS.get_or_init(|| Mutex::new(VecDeque::new()))
}
// Only an explicit allowlist of event codes is accepted. No URLs, messages,
// account names, titles, tokens, machine details or stack traces are collected.
pub fn event(code: &'static str) {
    if !matches!(
        code,
        "session_expired"
            | "playback_sync_failed"
            | "load_cancelled"
            | "connection_failed"
            | "playback_failed"
            | "preview_failed"
            | "preview_timeout"
            | "settings_recovered"
    ) {
        return;
    }
    if let Ok(mut q) = events().lock() {
        if q.len() >= 64 {
            q.pop_front();
        }
        q.push_back(code);
    }
}
fn directory() -> PathBuf {
    crate::hub::root().join("Diagnostics")
}
pub fn install() {
    if cfg!(test) {
        return;
    }
    std::panic::set_hook(Box::new(|_| {
        // The crash marker intentionally contains no panic message or location.
        let dir = directory();
        let _ = fs::create_dir_all(&dir);
        let _ = fs::write(dir.join("crash.marker"), b"unexpected_termination\n");
    }));
}
fn format_report(codes: &[&str], crash: bool) -> String {
    let mut s = format!(
        "Fynvi {} privacy-safe diagnostics\nPlatform: Windows\nPrevious crash marker: {}\n",
        env!("CARGO_PKG_VERSION"),
        if crash { "present" } else { "none" }
    );
    for code in codes {
        if matches!(
            *code,
            "session_expired"
                | "playback_sync_failed"
                | "load_cancelled"
                | "connection_failed"
                | "playback_failed"
                | "preview_failed"
                | "preview_timeout"
                | "settings_recovered"
        ) {
            s.push_str(code);
            s.push('\n');
        }
    }
    s
}
pub fn export() -> std::io::Result<PathBuf> {
    let dir = directory();
    fs::create_dir_all(&dir)?;
    let codes: Vec<_> = events()
        .lock()
        .map(|q| q.iter().copied().collect())
        .unwrap_or_default();
    let report = format_report(&codes, dir.join("crash.marker").is_file());
    let path = dir.join("Fynvi-diagnostics.txt");
    fs::write(&path, report)?;
    Ok(path)
}
#[test]
fn export_allowlist() {
    let text = format_report(
        &["session_expired", "http://secret.example", "token=secret"],
        true,
    );
    assert!(text.contains("session_expired"));
    assert!(text.contains("present"));
    assert!(!text.contains("secret"));
}
