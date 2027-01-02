//! Encrypted, per-profile latest stopped report. Never replay over changed server progress.
use super::*;
use std::{
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex,
    },
};
static ACTIVE: AtomicUsize = AtomicUsize::new(0);
static GATE: Mutex<()> = Mutex::new(());
fn path(api: &Api) -> PathBuf {
    hub::root().join(format!("pending-progress-{}.bin", hub::key(api)))
}
fn read(api: &Api) -> Option<Value> {
    let file = path(api);
    if fs::metadata(&file).ok()?.len() > 65536 {
        return None;
    }
    serde_json::from_slice(&session::protect(fs::read(file).ok()?, false)?).ok()
}
pub struct Playing;
impl Drop for Playing {
    fn drop(&mut self) {
        ACTIVE.fetch_sub(1, Ordering::AcqRel);
    }
}
pub fn begin(api: &Api, id: &str) -> Playing {
    ACTIVE.fetch_add(1, Ordering::AcqRel);
    let _guard = GATE.lock().unwrap();
    if !cfg!(test) && read(api).is_some_and(|v| v["report"]["ItemId"] == id) {
        let _ = fs::remove_file(path(api));
    }
    Playing
}
pub fn save(api: &Api, report: Value, expected: i64) {
    if cfg!(test) {
        return;
    }
    let _guard = GATE.lock().unwrap();
    let item = json!({"report":report,"expected":expected,"at":services::now()});
    if let Some(bytes) = session::protect(item.to_string().into_bytes(), true) {
        if fs::create_dir_all(hub::root()).is_ok() {
            let _ = session::atomic_write(&path(api), &bytes);
        }
    }
}
// A queued progress update may be acknowledged after the player writes the
// final checkpoint; advance its expected position only for that same session.
pub fn acknowledged(api: &Api, id: &str, position: i64) {
    if cfg!(test) {
        return;
    }
    let _guard = GATE.lock().unwrap();
    if let Some(mut entry) = read(api) {
        if entry["report"]["PlaySessionId"] == id {
            entry["expected"] = json!(position);
            if let Some(bytes) = session::protect(entry.to_string().into_bytes(), true) {
                let _ = session::atomic_write(&path(api), &bytes);
            }
        }
    }
}
pub fn clear(api: &Api, id: &str) {
    if cfg!(test) {
        return;
    }
    let _guard = GATE.lock().unwrap();
    if read(api).is_some_and(|v| v["report"]["PlaySessionId"] == id) {
        let _ = fs::remove_file(path(api));
    }
}
fn can_replay(pending: &Value, item: &Value, now: i64) -> bool {
    let at = num(pending, "at");
    let report = &pending["report"];
    at > 0
        && now >= at
        && now - at < 86400
        && !txt(report, "ItemId").is_empty()
        && !txt(report, "PlaySessionId").is_empty()
        && item["UserData"]["Played"] != true
        && pending["expected"].as_i64().is_some_and(|n| n >= 0)
        && item["UserData"]["PlaybackPositionTicks"].as_i64() == pending["expected"].as_i64()
        && report["PositionTicks"].as_i64().is_some_and(|n| n >= 0)
}
pub fn recover(api: &Api) {
    if cfg!(test) || ACTIVE.load(Ordering::Acquire) > 0 || api.cancelled() {
        return;
    }
    let Ok(_guard) = GATE.try_lock() else {
        return;
    };
    if ACTIVE.load(Ordering::Acquire) > 0 {
        return;
    }
    let Some(pending) = read(api) else {
        return;
    };
    let report = &pending["report"];
    let id = txt(report, "ItemId");
    if id.is_empty() || services::now() - num(&pending, "at") >= 86400 {
        let _ = fs::remove_file(path(api));
        return;
    }
    let Ok(item) = api.get(&format!("/Items/{}?UserId={}", enc(id), enc(&api.user))) else {
        return;
    };
    if api.cancelled() || ACTIVE.load(Ordering::Acquire) > 0 {
        return;
    }
    if !can_replay(&pending, &item, services::now()) {
        // The server is authoritative: do not overwrite another device or watched state.
        let _ = fs::remove_file(path(api));
        return;
    }
    if api
        .raw("/Sessions/Playing/Stopped", Some(report.clone()))
        .is_ok()
    {
        let _ = fs::remove_file(path(api));
    }
}
#[test]
fn foundation_progress_conflict_guard() {
    let p = json!({"at":100,"expected":120,"report":{"ItemId":"demo","PlaySessionId":"s","PositionTicks":200}});
    assert!(can_replay(
        &p,
        &json!({"UserData":{"PlaybackPositionTicks":120}}),
        105
    ));
    assert!(!can_replay(
        &p,
        &json!({"UserData":{"PlaybackPositionTicks":180}}),
        105
    ));
    assert!(!can_replay(
        &p,
        &json!({"UserData":{"PlaybackPositionTicks":120,"Played":true}}),
        105
    ));
    assert!(!can_replay(
        &p,
        &json!({"UserData":{"PlaybackPositionTicks":120}}),
        86500
    ));
}
