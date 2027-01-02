use super::*;
use std::ffi::{c_void, CString};
use windows_sys::Win32::System::LibraryLoader::*;
type Ptr = *mut c_void;
#[repr(C)]
struct Event {
    id: i32,
    error: i32,
    reply: u64,
    data: Ptr,
}
#[derive(Debug, PartialEq)]
struct Media {
    url: String,
    source: String,
    session: String,
    method: &'static str,
}
fn negotiate(api: &Api, id: &str, info: &Value, direct: bool, remux: bool) -> Res<Media> {
    let sources = info["MediaSources"]
        .as_array()
        .ok_or("No accessible media sources")?;
    let session = txt(info, "PlaySessionId").to_owned();
    for mode in ["DirectPlay", "DirectStream", "Transcode"] {
        for source in sources {
            let sid = txt(source, "Id");
            if sid.is_empty() {
                continue;
            }
            let url = if mode == "DirectPlay" {
                if !direct || source["SupportsDirectPlay"] != true {
                    continue;
                }
                format!(
                    "{}/Videos/{id}/stream?Static=true&MediaSourceId={}&PlaySessionId={}",
                    api.base,
                    enc(sid),
                    enc(&session)
                )
            } else {
                let path = txt(source, "TranscodingUrl");
                if mode == "DirectStream"
                    && remux
                    && path.is_empty()
                    && source["SupportsDirectStream"] == true
                {
                    return Ok(Media {
                        url: format!(
                            "{}/Videos/{id}/stream?Static=false&MediaSourceId={}&PlaySessionId={}",
                            api.base,
                            enc(sid),
                            enc(&session)
                        ),
                        source: sid.into(),
                        session,
                        method: mode,
                    });
                }
                if !path.starts_with('/')
                    || path.starts_with("//")
                    || path.contains('\\')
                    || path.chars().any(char::is_control)
                {
                    continue;
                }
                let lower = path.to_ascii_lowercase();
                let copies = lower.split(['?', '&']).any(|s| s == "videocodec=copy")
                    && lower.split(['?', '&']).any(|s| s == "audiocodec=copy");
                let container_only = lower
                    .split(['?', '&'])
                    .any(|s| s == "transcodereasons=containernotsupported");
                let is_remux = source["SupportsDirectStream"] == true && (copies || container_only);
                if mode == "DirectStream" && (!remux || !is_remux) {
                    continue;
                }
                if mode == "Transcode"
                    && (source["SupportsTranscoding"] != true || (!remux && is_remux))
                {
                    continue;
                }
                let (_, _, prefix, _) = parse(&api.base)?;
                if !prefix.is_empty() && path.starts_with(&format!("{prefix}/")) {
                    format!("{}{path}", api.base.trim_end_matches(&prefix))
                } else {
                    format!("{}{path}", api.base)
                }
            };
            return Ok(Media {
                url,
                source: sid.into(),
                session,
                method: mode,
            });
        }
    }
    Err("Jellyfin did not offer a compatible playback source".into())
}
fn playback_info(api: &Api, id: &str, start: i64, direct: bool, remux: bool) -> Res<Media> {
    let profile = json!({
        "Name":"Fynvi","MaxStreamingBitrate":120000000,"MaxStaticBitrate":200000000,
        "DirectPlayProfiles":[{"Type":"Video","Container":"mkv,mp4,mov,avi,ts,mpegts,webm,m4v,mpg,mpeg,asf,wmv,flv,ogv","VideoCodec":"h264,hevc,av1,vp9,vp8,mpeg2video,mpeg4,vc1,wmv3,theora","AudioCodec":"aac,ac3,eac3,dts,truehd,flac,mp3,opus,vorbis,pcm_s16le,pcm_s24le,alac"}],
        "TranscodingProfiles":[{"Type":"Video","Container":"ts","Protocol":"hls","Context":"Streaming","VideoCodec":"h264","AudioCodec":"aac","MaxAudioChannels":"2","MinSegments":1,"BreakOnNonKeyFrames":true}],
        "SubtitleProfiles":[{"Format":"srt","Method":"External"},{"Format":"ass","Method":"Embed"},{"Format":"ssa","Method":"Embed"},{"Format":"subrip","Method":"Embed"},{"Format":"pgssub","Method":"Embed"},{"Format":"vtt","Method":"External"}]
    });
    let info: Value = serde_json::from_slice(&api.raw(&format!("/Items/{id}/PlaybackInfo?UserId={}", enc(&api.user)), Some(json!({
        "UserId":api.user,"StartTimeTicks":start.max(0),"IsPlayback":true,"EnableDirectPlay":direct,"EnableDirectStream":remux,"EnableTranscoding":true,
        "AllowVideoStreamCopy":remux,"AllowAudioStreamCopy":remux,"DeviceProfile":profile
    })))?).map_err(|_|"Invalid playback information")?;
    negotiate(api, id, &info, direct, remux)
}
#[test]
fn playback_negotiation() {
    let api = Api {
        base: "https://example.org/jellyfin".into(),
        ..Default::default()
    };
    let info = json!({"PlaySessionId":"session","MediaSources":[
        {"Id":"file","SupportsDirectPlay":true,"SupportsDirectStream":true,"SupportsTranscoding":true,
        "TranscodingUrl":"/jellyfin/Videos/movie/master.m3u8?TranscodeReasons=ContainerNotSupported"}
    ]});
    let direct = negotiate(&api, "movie", &info, true, true).unwrap();
    assert_eq!(direct.method, "DirectPlay");
    assert!(direct.url.contains("Static=true"));
    let remux = negotiate(&api, "movie", &info, false, true).unwrap();
    assert_eq!(remux.method, "DirectStream");
    assert_eq!(remux.url,"https://example.org/jellyfin/Videos/movie/master.m3u8?TranscodeReasons=ContainerNotSupported");
    let mut transcode = info.clone();
    transcode["MediaSources"][0]["TranscodingUrl"] =
        json!("/Videos/movie/master.m3u8?VideoCodec=h264&AudioCodec=aac");
    assert_eq!(
        negotiate(&api, "movie", &transcode, false, false)
            .unwrap()
            .method,
        "Transcode"
    );
    transcode["MediaSources"][0]["TranscodingUrl"] = json!("//external.example/stream");
    assert!(negotiate(&api, "movie", &transcode, false, false).is_err());
    assert!(negotiate(&api, "movie", &info, false, false).is_err());
}
type Report = (&'static str, i64, bool);
#[derive(Default)]
struct ReportState {
    start: Option<Report>,
    progress: Option<Report>,
    stopped: Option<Report>,
    finished: bool,
}
#[derive(Default)]
struct Reports {
    state: std::sync::Mutex<ReportState>,
    wake: std::sync::Condvar,
}
impl Reports {
    fn push(&self, report: Report) {
        let mut state = self.state.lock().unwrap();
        if state.finished || state.stopped.is_some() {
            return;
        }
        match report.0 {
            "" => state.start = Some(report),
            "/Stopped" => state.stopped = Some(report),
            _ => state.progress = Some(report),
        }
        self.wake.notify_one();
    }
    fn finish(&self) {
        self.state.lock().unwrap().finished = true;
        self.wake.notify_one();
    }
    fn next(&self) -> Option<Report> {
        let mut state = self.state.lock().unwrap();
        loop {
            if let Some(report) = state
                .start
                .take()
                .or_else(|| state.progress.take())
                .or_else(|| state.stopped.take())
            {
                return Some(report);
            }
            if state.finished {
                return None;
            }
            state = self.wake.wait(state).unwrap();
        }
    }
}
static ACTIVE_REPORTS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
pub fn reports_pending() -> bool {
    ACTIVE_REPORTS.load(std::sync::atomic::Ordering::Acquire) > 0
}
pub fn drain_on_exit() {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while ACTIVE_REPORTS.load(std::sync::atomic::Ordering::Acquire) > 0
        && std::time::Instant::now() < until
    {
        thread::sleep(std::time::Duration::from_millis(25));
    }
}
#[test]
fn progress_mailbox() {
    let reports = Reports::default();
    reports.push(("", 0, false));
    for i in 1..500 {
        reports.push(("/Progress", i, false));
    }
    reports.push(("/Stopped", 500, true));
    reports.push(("/Progress", 999, false));
    reports.finish();
    assert_eq!(reports.next(), Some(("", 0, false)));
    assert_eq!(reports.next(), Some(("/Progress", 499, false)));
    assert_eq!(reports.next(), Some(("/Stopped", 500, true)));
    assert_eq!(reports.next(), None);
}
#[test]
fn progress_mailbox_stalled_worker() {
    let reports = std::sync::Arc::new(Reports::default());
    let (started_tx, started_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    reports.push(("", 0, false));
    let worker = {
        let reports = reports.clone();
        thread::spawn(move || {
            assert_eq!(reports.next(), Some(("", 0, false)));
            started_tx.send(()).unwrap();
            release_rx
                .recv_timeout(std::time::Duration::from_secs(3))
                .unwrap();
            assert_eq!(reports.next(), Some(("/Progress", 999, false)));
            assert_eq!(reports.next(), Some(("/Stopped", 1000, false)));
            assert_eq!(reports.next(), None);
        })
    };
    started_rx
        .recv_timeout(std::time::Duration::from_secs(3))
        .unwrap();
    for i in 1..1000 {
        reports.push(("/Progress", i, false));
    }
    reports.push(("/Stopped", 1000, false));
    reports.finish();
    // Closing playback can finish before the blocked worker resumes.
    release_tx.send(()).unwrap();
    worker.join().unwrap();
}
/// Where a stream was cut off, and the choices to carry into the next one.
struct Lost {
    pos: i64,
    near_end: bool,
    method: String,
    settings: Settings,
}
type Settings = Vec<(&'static str, String)>;
fn keep(settings: &mut Settings, name: &'static str, value: String) {
    settings.retain(|(n, _)| *n != name);
    settings.push((name, value));
}
/// A stream that stops well before its stated length was cut off, not finished.
fn cut_short(pos: i64, length: i64) -> bool {
    length > 0 && length - pos > (length / 20).clamp(10_000_000, 300_000_000)
}
/// Where a seek command will land, so a drop during the seek resumes there.
fn seek_target(command: &str, from: i64, length: i64) -> Option<i64> {
    let mut words = command.strip_prefix("seek ")?.split_whitespace();
    let amount = words.next()?.parse::<f64>().ok()?;
    let to = match words.next() {
        Some("absolute") => amount * 1e7,
        Some("absolute-percent") => amount / 100. * length as f64,
        _ => from as f64 + amount * 1e7,
    } as i64;
    Some(if length > 0 {
        to.clamp(0, length)
    } else {
        to.max(0)
    })
}
#[test]
fn engine_seek_and_end_rules() {
    let (minute, film) = (600_000_000, 120 * 600_000_000);
    assert!(cut_short(minute, film) && cut_short(film - minute, film));
    assert!(!cut_short(film - 200_000_000, film) && !cut_short(minute, 0));
    assert_eq!(seek_target("seek 10", minute, film), Some(700_000_000));
    assert_eq!(seek_target("seek -90", minute, film), Some(0));
    assert_eq!(
        seek_target("seek 12 absolute", minute, film),
        Some(120_000_000)
    );
    assert_eq!(
        seek_target("seek 100.0000 absolute-percent", 0, film),
        Some(film)
    );
    assert_eq!(seek_target("set volume 10", 0, film), None);
}
fn cancelled(port: Option<&deck::Port>) -> bool {
    port.is_some_and(|p| p.cancel.load(std::sync::atomic::Ordering::Acquire))
}
/// Run a network call without making Close wait for a silent server.
fn unless_closed<T: Send + 'static>(
    port: Option<&deck::Port>,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (tx, rx) = channel();
    thread::spawn(move || {
        let _ = tx.send(work());
    });
    while !cancelled(port) {
        match rx.recv_timeout(std::time::Duration::from_millis(25)) {
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            result => return result.ok(),
        }
    }
    None
}
pub fn play(api: Api, item: Value, start: i64, port: Option<deck::Port>) -> Res<()> {
    if !runtime::has_playback() {
        return Err(
            "Fynvi playback runtime is unavailable. Rerun the Fynvi installer to repair it.".into(),
        );
    }
    let _playing = progress_sync::begin(&api, txt(&item, "Id"));
    let mut start = start;
    let mut lost: Option<Lost> = None;
    let mut failures = 0;
    loop {
        match stream(&api, &item, start, port.as_ref(), lost.as_ref()) {
            Ok(None) => return Ok(()),
            Ok(Some(next)) => {
                if lost.is_some() && (next.pos - start).abs() < 20_000_000 {
                    // It stops at the same place again. Close to the end, the
                    // stated length was wrong and this is the real end.
                    if let (Some(p), true) = (&port, next.near_end) {
                        let _ = p.updates.send(Msg::Ended);
                    }
                    if next.near_end {
                        return Ok(());
                    }
                    failures += 1;
                } else {
                    failures = 0;
                }
                start = next.pos;
                lost = Some(next);
            }
            Err(e) if lost.is_none() || api.is_expired() => return Err(e),
            Err(_) => failures += 1,
        }
        if failures > 5 {
            return Err(
                "The connection was lost. Check your server and network, then resume.".into(),
            );
        }
        if let Some(p) = &port {
            let _ = p.updates.send(Msg::Reconnecting);
        }
        let wait = std::time::Duration::from_secs([0, 1, 2, 4, 8, 15][failures]);
        let since = std::time::Instant::now();
        while since.elapsed() < wait && !cancelled(port.as_ref()) {
            thread::sleep(std::time::Duration::from_millis(25));
        }
        if cancelled(port.as_ref()) {
            return Ok(());
        }
    }
}
/// Play one stream, trying each delivery method until one opens.
fn stream(
    api: &Api,
    item: &Value,
    start: i64,
    port: Option<&deck::Port>,
    resume: Option<&Lost>,
) -> Res<Option<Lost>> {
    let id = enc(txt(item, "Id"));
    let mut last = "No playable media source".to_owned();
    let mut previous = String::new();
    for (direct, remux) in [(true, true), (false, true), (false, false)] {
        let (a, i) = (api.clone(), id.clone());
        let media = match unless_closed(port, move || playback_info(&a, &i, start, direct, remux)) {
            None => return Ok(None),
            Some(Ok(media)) => media,
            Some(Err(e)) if resume.is_some() => return Err(e),
            Some(Err(e)) => {
                last = e;
                continue;
            }
        };
        if media.url == previous {
            continue;
        }
        previous = media.url.clone();
        let reports = std::sync::Arc::new(Reports::default());
        let worker = reports.clone();
        let notify = port.map(|p| p.updates.clone());
        let (a, i, s, session, method) = (
            api.clone(),
            id.clone(),
            media.source.clone(),
            media.session.clone(),
            media.method,
        );
        if let Some(tx) = &notify {
            let _ = tx.send(Msg::Method(
                match method {
                    "DirectPlay" => "Direct Play",
                    "DirectStream" => "Remux",
                    _ => "Transcoding",
                }
                .into(),
            ));
        }
        let ack = std::sync::Arc::new(std::sync::atomic::AtomicI64::new(start.max(0)));
        let worker_ack = ack.clone();
        ACTIVE_REPORTS.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        thread::spawn(move || {
            struct Worker;
            impl Drop for Worker {
                fn drop(&mut self) {
                    ACTIVE_REPORTS.fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
                }
            }
            let _worker = Worker;
            while let Some((action, pos, paused)) = worker.next() {
                let data = json!({"ItemId":i,"MediaSourceId":s,"PlaySessionId":session,"PositionTicks":pos,"IsPaused":paused,"PlayMethod":method,"CanSeek":true});
                let result = a.raw(&format!("/Sessions/Playing{action}"), Some(data));
                if result.is_ok() {
                    worker_ack.store(pos, std::sync::atomic::Ordering::Release);
                    if action == "/Stopped" {
                        progress_sync::clear(&a, &session);
                    } else {
                        progress_sync::acknowledged(&a, &session, pos);
                    }
                } else if action == "/Stopped" {
                    crate::diagnostics::event("playback_sync_failed");
                    if let Some(tx) = &notify {
                        let _ = tx.send(Msg::SyncFailed);
                    }
                }
            }
        });
        let loaded = std::cell::Cell::new(false);
        let result = unsafe {
            run(
                &media.url,
                &api.auth(),
                start,
                port,
                None,
                method,
                resume,
                |a, p, b| {
                    if a.is_empty() {
                        loaded.set(true);
                    }
                    if a == "/Stopped" {
                        progress_sync::save(
                            api,
                            json!({"ItemId":txt(item,"Id"),"MediaSourceId":media.source,"PlaySessionId":media.session,"PositionTicks":p,"IsPaused":b,"PlayMethod":method,"CanSeek":true}),
                            ack.load(std::sync::atomic::Ordering::Acquire),
                        );
                    }
                    reports.push((a, p, b));
                },
            )
        };
        reports.finish();
        if !loaded.get()
            && media.method != "DirectPlay"
            && !media.session.is_empty()
            && !api.device.is_empty()
        {
            // A failed/cancelled HLS startup may already have created an encoder.
            let a = api.clone();
            let session = media.session.clone();
            thread::spawn(move || {
                let _ = a.request(
                    &format!(
                        "/Videos/ActiveEncodings?DeviceId={}&PlaySessionId={}",
                        enc(&a.device),
                        enc(&session)
                    ),
                    "DELETE",
                    None,
                );
            });
        }
        match result {
            Ok(end) => return Ok(end),
            Err(e) if loaded.get() => return Err(e),
            Err(e) => last = e,
        }
    }
    Err(last)
}
#[allow(clippy::too_many_arguments)]
unsafe fn run(
    url: &str,
    auth: &str,
    start: i64,
    port: Option<&deck::Port>,
    preview: Option<preview::Job>,
    method: &str,
    resume: Option<&Lost>,
    report: impl Fn(&'static str, i64, bool),
) -> Res<Option<Lost>> {
    let mut dll = null_mut();
    for path in runtime::paths("libmpv-2.dll") {
        dll = LoadLibraryExW(
            w(&path.to_string_lossy()).as_ptr(),
            null_mut(),
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        if !dll.is_null() {
            break;
        }
    }
    if dll.is_null() {
        return Err(
            "Fynvi playback runtime is unavailable. Rerun the Fynvi installer to repair it.".into(),
        );
    }
    struct Module(HMODULE);
    impl Drop for Module {
        fn drop(&mut self) {
            unsafe {
                FreeLibrary(self.0);
            }
        }
    }
    let _module = Module(dll);
    macro_rules! func {
        ($n:literal,$t:ty) => {
            std::mem::transmute::<unsafe extern "system" fn() -> isize, $t>(
                GetProcAddress(dll, concat!("mpv_", $n, "\0").as_ptr())
                    .ok_or("Incompatible libmpv")?,
            )
        };
    }
    let create = func!("create", unsafe extern "C" fn() -> Ptr);
    let set = func!(
        "set_option_string",
        unsafe extern "C" fn(Ptr, *const i8, *const i8) -> i32
    );
    let init = func!("initialize", unsafe extern "C" fn(Ptr) -> i32);
    let command = func!(
        "command",
        unsafe extern "C" fn(Ptr, *const *const i8) -> i32
    );
    let wait = func!("wait_event", unsafe extern "C" fn(Ptr, f64) -> *const Event);
    let get = func!(
        "get_property",
        unsafe extern "C" fn(Ptr, *const i8, i32, Ptr) -> i32
    );
    let destroy = func!("terminate_destroy", unsafe extern "C" fn(Ptr));
    let h = create();
    if h.is_null() {
        return Err("The video player could not start. Reinstalling Fynvi may fix this.".into());
    }
    struct Guard(Ptr, unsafe extern "C" fn(Ptr));
    impl Drop for Guard {
        fn drop(&mut self) {
            unsafe { (self.1)(self.0) }
        }
    }
    let _guard = Guard(h, destroy);
    if let Some(job) = preview {
        #[repr(C)]
        struct Param(i32, Ptr);
        let context_create = func!(
            "render_context_create",
            unsafe extern "C" fn(*mut Ptr, Ptr, *mut Param) -> i32
        );
        let render = func!(
            "render_context_render",
            unsafe extern "C" fn(Ptr, *mut Param) -> i32
        );
        let free = func!("render_context_free", unsafe extern "C" fn(Ptr));
        let update = func!("render_context_update", unsafe extern "C" fn(Ptr) -> u64);
        let async_cmd = func!(
            "command_async",
            unsafe extern "C" fn(Ptr, u64, *const *const i8) -> i32
        );
        for (k, v) in [
            ("config", "no"),
            ("vo", "libmpv"),
            (
                "start",
                if job.sample.load(std::sync::atomic::Ordering::Relaxed) {
                    "3%"
                } else {
                    "0"
                },
            ),
            ("demuxer-max-bytes", "16MiB"),
            ("hwdec", if job.software { "no" } else { "auto-copy" }),
            ("audio", "no"),
            ("sub", "no"),
            ("osc", "no"),
            ("osd-level", "0"),
            ("ytdl", "no"),
            ("load-scripts", "no"),
            ("network-timeout", "8"),
            ("tls-verify", "yes"),
            ("sw-fast", "yes"),
            ("panscan", "1"),
            (
                "http-header-fields",
                &format!("Authorization: {}", auth.replace(',', "\\,")),
            ),
        ] {
            if set(
                h,
                CString::new(k).unwrap().as_ptr(),
                CString::new(v).unwrap().as_ptr(),
            ) < 0
                && matches!(k, "vo" | "audio" | "http-header-fields")
            {
                return Err(format!("Unsupported option {k}"));
            }
        }
        if init(h) < 0 {
            return Err("Preview unavailable".into());
        }
        let mut ctx = null_mut();
        let mut params = [Param(1, c"sw".as_ptr() as Ptr), Param(0, null_mut())];
        if context_create(&mut ctx, h, params.as_mut_ptr()) < 0 {
            return Err("Software rendering unavailable".into());
        }
        struct Context(Ptr, unsafe extern "C" fn(Ptr));
        impl Drop for Context {
            fn drop(&mut self) {
                unsafe { (self.1)(self.0) }
            }
        }
        let _ctx = Context(ctx, free);
        let url = CString::new(url).map_err(|_| "Invalid preview URL")?;
        if async_cmd(h, 1, [c"loadfile".as_ptr(), url.as_ptr(), null()].as_ptr()) < 0 {
            return Err("Could not open preview".into());
        }
        let mut size = [preview::W, preview::H];
        let mut stride = preview::W as usize * 4;
        let mut pixels = vec![0u32; (preview::W * preview::H) as usize];
        let mut args = [
            Param(17, size.as_mut_ptr() as Ptr),
            Param(18, c"bgr0".as_ptr() as Ptr),
            Param(19, &mut stride as *mut _ as Ptr),
            Param(20, pixels.as_mut_ptr() as Ptr),
            Param(0, null_mut()),
        ];
        let begin = std::time::Instant::now();
        let mut last = begin;
        let mut loaded = false;
        while !job.stopped() && begin.elapsed().as_secs() < 45 {
            let event = &*wait(h, 0.008);
            match event.id {
                1 | 7 => break,
                8 => loaded = true,
                _ => {}
            }
            if !job.sent.load(std::sync::atomic::Ordering::Relaxed)
                && begin.elapsed().as_secs() > 12
            {
                break;
            }
            if update(ctx) & 1 != 0 {
                if render(ctx, args.as_mut_ptr()) < 0 {
                    break;
                }
                if loaded && last.elapsed().as_millis() >= 28 {
                    last = std::time::Instant::now();
                    match job.frames.try_send(pixels.clone()) {
                        Ok(()) => job.sent.store(true, std::sync::atomic::Ordering::Relaxed),
                        Err(TrySendError::Disconnected(_)) => break,
                        _ => {}
                    }
                }
            }
        }
        if loaded && !job.sent.load(std::sync::atomic::Ordering::Relaxed) && !job.stopped() {
            return Err("Preview decoder did not produce a frame".into());
        }
        return Ok(None);
    }

    if let Some(p) = &port {
        if p.wid == 0
            || IsWindow(p.wid as HWND) == 0
            || set(
                h,
                c"wid".as_ptr(),
                CString::new(p.wid.to_string()).unwrap().as_ptr(),
            ) < 0
        {
            return Err("Embedded playback unavailable. Check your libmpv installation.".into());
        }
    } else if !cfg!(test) {
        return Err("No playback surface".into());
    }
    for (k, v) in [
        ("config", "no"),
        ("input-default-bindings", "no"),
        ("input-vo-keyboard", "no"),
        ("osc", "no"),
        ("input-cursor", "no"),
        ("osd-level", "1"),
        ("volume-max", "100"),
        ("hwdec", "auto"),
        ("vo", if port.is_none() { "null" } else { "gpu-next" }),
        ("title", "Fynvi"),
        ("idle", "no"),
        ("network-timeout", "20"),
        ("tls-verify", "yes"),
        ("start", &format!("{:.3}", start as f64 / 1e7)),
        (
            "http-header-fields",
            &format!("Authorization: {}", auth.replace(',', "\\,")),
        ),
    ] {
        if set(
            h,
            CString::new(k).unwrap().as_ptr(),
            CString::new(v).unwrap().as_ptr(),
        ) < 0
            && matches!(k, "http-header-fields" | "start" | "vo")
        {
            return Err(format!("Unsupported mpv option {k}"));
        }
    }
    if let Some(p) = port {
        let _ = set(
            h,
            c"sid".as_ptr(),
            if p.subtitles {
                c"auto".as_ptr()
            } else {
                c"no".as_ptr()
            },
        );
        if p.subtitles {
            if let Ok(lang) = CString::new(p.subtitle_language.as_str()) {
                let _ = set(h, c"slang".as_ptr(), lang.as_ptr());
            }
        }
    }
    // Track numbers only carry over when the server sends the same kind of stream.
    let same_tracks = resume.is_some_and(|r| r.method == method);
    let mut settings = resume.map_or(vec![], |r| r.settings.clone());
    if !same_tracks {
        settings.retain(|(name, _)| !matches!(*name, "aid" | "sid"));
    }
    for (name, value) in &settings {
        let _ = set(
            h,
            CString::new(*name).unwrap().as_ptr(),
            CString::new(value.as_str()).unwrap().as_ptr(),
        );
    }
    if init(h) < 0 {
        return Err("The video player could not start. Reinstalling Fynvi may fix this.".into());
    }
    struct Awake<'a>(&'a deck::Wake);
    impl Drop for Awake<'_> {
        fn drop(&mut self) {
            self.0.set(None);
        }
    }
    let wakeup = func!("wakeup", unsafe extern "C" fn(Ptr));
    let _awake = port.map(|p| {
        p.wake.set(Some((h as usize, wakeup)));
        Awake(&p.wake)
    });
    if url.is_empty() {
        return Ok(None);
    }
    let url = CString::new(url).map_err(|_| "Invalid stream address")?;
    if command(h, [c"loadfile".as_ptr(), url.as_ptr(), null()].as_ptr()) < 0 {
        return Err("Could not open video".into());
    }
    let mut pos = start;
    let mut loaded = false;
    let mut last = std::time::Instant::now();
    let mut paused = 0i32;
    let mut error = false;
    let mut short = false;
    let mut sought = None;
    let mut sent = -1;
    let mut length = 0f64;
    let mut mixer = None;
    let mut stats_visible = false;
    let mut last_stats = -1;
    let opening = std::time::Instant::now();
    loop {
        let mut acted = false;
        if let Some(p) = &port {
            if p.cancel.load(std::sync::atomic::Ordering::Acquire) {
                if loaded {
                    report("/Stopped", pos, paused != 0);
                }
                return Ok(None);
            }
            while let Ok(cmd) = p.commands.try_recv() {
                if cmd == "stats" {
                    stats_visible = !stats_visible;
                    last_stats = -1;
                    if !stats_visible {
                        command(
                            h,
                            [c"show-text".as_ptr(), c"".as_ptr(), c"1".as_ptr(), null()].as_ptr(),
                        );
                    }
                    continue;
                }
                if cmd == "stop" {
                    if loaded {
                        report("/Stopped", pos, paused != 0)
                    }
                    return Ok(None);
                }
                acted = true;
                if let Some(speed) = cmd.strip_prefix("set speed ") {
                    keep(&mut settings, "speed", speed.into());
                }
                if let Some(delay) = cmd.strip_prefix("set sub-delay ") {
                    keep(&mut settings, "sub-delay", delay.into());
                }
                if loaded {
                    sought =
                        seek_target(&cmd, sought.unwrap_or(pos), (length * 1e7) as i64).or(sought);
                }
                let parts: Vec<_> = cmd
                    .split_whitespace()
                    .map(|s| CString::new(s).unwrap())
                    .collect();
                let args: Vec<_> = parts.iter().map(|s| s.as_ptr()).chain([null()]).collect();
                command(h, args.as_ptr());
            }
        }
        // Show the result of a command straight away.
        let e = &*wait(h, if acted { 0. } else { 0.075 });
        if !loaded && opening.elapsed().as_secs() >= 45 {
            break;
        }
        // MPV_EVENT_PLAYBACK_RESTART: output has begun after opening or seeking.
        if e.id == 21 {
            crate::timing::mark("play_ready", 0);
            sought = None; // The seek has landed.
        }
        if e.id == 8 {
            loaded = true;
            get(h, c"duration".as_ptr(), 5, &mut length as *mut _ as _);
            if let Some(p) = &port {
                let read = func!(
                    "get_property_string",
                    unsafe extern "C" fn(Ptr, *const i8) -> *mut i8
                );
                let free = func!("free", unsafe extern "C" fn(Ptr));
                let prop = |s: &str| {
                    let ptr = read(h, CString::new(s).unwrap().as_ptr());
                    if ptr.is_null() {
                        return String::new();
                    }
                    let result = std::ffi::CStr::from_ptr(ptr).to_string_lossy().into_owned();
                    free(ptr as _);
                    result
                };
                let mut tracks = vec![];
                let mut audio_id = None;
                let mut preferred: Option<(i32, i64)> = None;
                for i in 0..prop("track-list/count")
                    .parse::<usize>()
                    .unwrap_or(0)
                    .min(128)
                {
                    let val = |key: &str| prop(&format!("track-list/{i}/{key}"));
                    let kind = val("type");
                    if matches!(kind.as_str(), "audio" | "sub") {
                        if let Ok(id) = val("id").parse::<i64>() {
                            if kind == "audio"
                                && !same_tracks
                                && !p.audio_language.is_empty()
                                && audio_id.is_none()
                                && val("lang").eq_ignore_ascii_case(&p.audio_language)
                            {
                                audio_id = Some(id);
                            }
                            if kind == "sub" && p.subtitles && !same_tracks {
                                let lang = val("lang");
                                let wanted = &p.subtitle_language;
                                let matches = wanted.is_empty()
                                    || lang.eq_ignore_ascii_case(wanted)
                                    || (lang.len() == 2 && wanted.starts_with(&lang));
                                let score = if matches { 4 } else { 0 }
                                    + if val("forced") != "yes" { 2 } else { 0 };
                                if preferred.is_none_or(|(s, _)| score > s) {
                                    preferred = Some((score, id));
                                }
                            }
                            tracks.push(deck::Track::new(
                                kind == "audio",
                                id,
                                &val("lang"),
                                &val("title"),
                                &val("codec"),
                                &val("audio-channels"),
                                val("forced") == "yes",
                            ));
                        }
                    }
                }
                if let Some(id) = audio_id {
                    let id = CString::new(id.to_string()).unwrap();
                    command(
                        h,
                        [c"set".as_ptr(), c"aid".as_ptr(), id.as_ptr(), null()].as_ptr(),
                    );
                }
                if let Some((_, id)) = preferred {
                    let id = CString::new(id.to_string()).unwrap();
                    command(
                        h,
                        [c"set".as_ptr(), c"sid".as_ptr(), id.as_ptr(), null()].as_ptr(),
                    );
                }
                let stats = format!(
                    "{} x {}    {}   {}   {} fps    {}    {}",
                    prop("width"),
                    prop("height"),
                    match prop("video-params/gamma").as_str() {
                        "pq" | "hlg" | "st2084" => "HDR",
                        _ => "",
                    },
                    prop("video-format"),
                    prop("container-fps"),
                    prop("audio-codec-name"),
                    prop("hwdec-current")
                );
                let _ = p.updates.send(Msg::Tracks(tracks, stats));
            }
            report("", pos, false)
        }
        if e.id == 7 || e.id == 1 {
            if e.id == 7 && !e.data.is_null() {
                let reason = *(e.data as *const i32);
                error = reason == 4;
                short = reason == 0 && cut_short(sought.unwrap_or(pos), (length * 1e7) as i64);
                if reason == 0 && !short {
                    if let Some(p) = &port {
                        let _ = p.updates.send(Msg::Ended);
                    }
                    let mut duration = 0f64;
                    if get(h, c"duration".as_ptr(), 5, &mut duration as *mut _ as _) == 0 {
                        pos = (duration * 1e7) as i64
                    }
                }
            }
            break;
        }
        if loaded {
            let mut time = 0f64;
            if get(h, c"time-pos".as_ptr(), 5, &mut time as *mut _ as _) == 0 {
                pos = (time * 1e7) as i64
            }
            if stats_visible && last_stats != pos / 10_000_000 {
                last_stats = pos / 10_000_000;
                let mut fps = 0f64;
                let mut bitrate = 0f64;
                let mut dropped = 0i64;
                get(h, c"estimated-vf-fps".as_ptr(), 5, &mut fps as *mut _ as _);
                get(h, c"video-bitrate".as_ptr(), 5, &mut bitrate as *mut _ as _);
                get(
                    h,
                    c"frame-drop-count".as_ptr(),
                    4,
                    &mut dropped as *mut _ as _,
                );
                let overlay = CString::new(format!(
                    "{method}   |   {fps:.2} fps   |   {:.1} Mbps   |   {dropped} dropped frames",
                    bitrate / 1e6
                ))
                .unwrap();
                command(
                    h,
                    [
                        c"show-text".as_ptr(),
                        overlay.as_ptr(),
                        c"60000".as_ptr(),
                        null(),
                    ]
                    .as_ptr(),
                );
            }
            if let Some(p) = &port {
                let mut level = 100f64;
                let mut mute = 0i32;
                let mut aid = 0i64;
                let mut sid = 0i64;
                get(h, c"volume".as_ptr(), 5, &mut level as *mut _ as _);
                get(h, c"mute".as_ptr(), 3, &mut mute as *mut _ as _);
                get(h, c"aid".as_ptr(), 4, &mut aid as *mut _ as _);
                get(h, c"sid".as_ptr(), 4, &mut sid as *mut _ as _);
                let level = level.round().clamp(0., 100.) as i32;
                let next = Some((level, mute, aid, sid));
                if mixer != next {
                    mixer = next;
                    let _ = p.updates.send(Msg::Mixer(level, mute != 0, aid, sid));
                }
            }
            let before = paused;
            get(h, c"pause".as_ptr(), 3, &mut paused as *mut _ as _);
            if sent != pos / 10_000_000 || before != paused {
                sent = pos / 10_000_000;
                if let Some(p) = &port {
                    let _ = p
                        .updates
                        .send(Msg::Time(pos, (length * 1e7) as i64, paused != 0));
                }
            }
            if before != paused || last.elapsed().as_secs() >= 5 {
                last = std::time::Instant::now();
                report("/Progress", pos, paused != 0)
            }
        }
    }
    let pos = if short || error {
        sought.unwrap_or(pos)
    } else {
        pos
    };
    if loaded {
        report("/Stopped", pos, paused != 0)
    }
    if !loaded {
        return Err("Playback failed. Check server permissions and file compatibility.".into());
    }
    if !(short || error) {
        return Ok(None);
    }
    if let Some((level, mute, aid, sid)) = mixer {
        let track = |id: i64| if id > 0 { id.to_string() } else { "no".into() };
        keep(&mut settings, "volume", level.to_string());
        keep(
            &mut settings,
            "mute",
            if mute != 0 { "yes" } else { "no" }.into(),
        );
        keep(&mut settings, "aid", track(aid));
        keep(&mut settings, "sid", track(sid));
    }
    keep(
        &mut settings,
        "pause",
        if paused != 0 { "yes" } else { "no" }.into(),
    );
    Ok(Some(Lost {
        pos,
        near_end: length > 0. && pos as f64 >= length * 9e6,
        method: method.into(),
        settings,
    }))
}
#[test]
fn player_load() {
    unsafe {
        run("", "test", 0, None, None, "DirectPlay", None, |_, _, _| {}).unwrap();
    }
}
pub fn preview(url: &str, auth: &str, job: preview::Job) -> Res<()> {
    let first = unsafe {
        run(
            url,
            auth,
            0,
            None,
            Some(job.clone()),
            "Preview",
            None,
            |_, _, _| {},
        )
    }
    .map(|_| ());
    if first
        .as_ref()
        .is_err_and(|e| e == "Preview decoder did not produce a frame")
        && !job.stopped()
    {
        let mut retry = job;
        retry.software = true;
        return unsafe {
            run(
                url,
                auth,
                0,
                None,
                Some(retry),
                "Preview",
                None,
                |_, _, _| {},
            )
        }
        .map(|_| ());
    }
    first
}
