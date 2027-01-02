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
pub fn play(api: Api, item: Value, start: i64, port: Option<deck::Port>) -> Res<()> {
    if !runtime::has_playback() {
        return Err(
            "Fynvi playback runtime is unavailable. Rerun the Fynvi installer to repair it.".into(),
        );
    }
    let _playing = progress_sync::begin(&api, txt(&item, "Id"));
    let id = enc(txt(&item, "Id"));
    let mut last = "No playable media source".to_owned();
    let mut previous = String::new();
    for (direct, remux) in [(true, true), (false, true), (false, false)] {
        if port
            .as_ref()
            .is_some_and(|p| p.cancel.load(std::sync::atomic::Ordering::Acquire))
        {
            return Ok(());
        }
        let media = match playback_info(&api, &id, start, direct, remux) {
            Ok(media) => media,
            Err(e) => {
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
        let notify = port.as_ref().map(|p| p.updates.clone());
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
                port.as_ref(),
                None,
                method,
                |a, p, b| {
                    if a.is_empty() {
                        loaded.set(true);
                    }
                    if a == "/Stopped" {
                        progress_sync::save(
                            &api,
                            json!({"ItemId":txt(&item,"Id"),"MediaSourceId":media.source,"PlaySessionId":media.session,"PositionTicks":p,"IsPaused":b,"PlayMethod":method,"CanSeek":true}),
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
            Ok(()) => return Ok(()),
            Err(e) if loaded.get() => return Err(e),
            Err(e) => last = e,
        }
    }
    Err(last)
}
unsafe fn run(
    url: &str,
    auth: &str,
    start: i64,
    port: Option<&deck::Port>,
    preview: Option<preview::Job>,
    method: &str,
    report: impl Fn(&'static str, i64, bool),
) -> Res<()> {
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
        return Err("Unable to start mpv".into());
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
        return Ok(());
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
    if init(h) < 0 {
        return Err("Could not initialise mpv".into());
    }
    if url.is_empty() {
        return Ok(());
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
    let mut sent = -1;
    let mut length = 0f64;
    let mut mixer = None;
    let mut stats_visible = false;
    let mut last_stats = -1;
    let opening = std::time::Instant::now();
    loop {
        if let Some(p) = &port {
            if p.cancel.load(std::sync::atomic::Ordering::Acquire) {
                if loaded {
                    report("/Stopped", pos, paused != 0);
                }
                return Ok(());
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
                    return Ok(());
                }
                let parts: Vec<_> = cmd
                    .split_whitespace()
                    .map(|s| CString::new(s).unwrap())
                    .collect();
                let args: Vec<_> = parts.iter().map(|s| s.as_ptr()).chain([null()]).collect();
                command(h, args.as_ptr());
            }
        }
        let e = &*wait(h, 0.075);
        if !loaded && opening.elapsed().as_secs() >= 45 {
            break;
        }
        // MPV_EVENT_PLAYBACK_RESTART: output has begun after opening or seeking.
        if e.id == 21 {
            crate::timing::mark("play_ready", 0);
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
                                && !p.audio_language.is_empty()
                                && audio_id.is_none()
                                && val("lang").eq_ignore_ascii_case(&p.audio_language)
                            {
                                audio_id = Some(id);
                            }
                            if kind == "sub" && p.subtitles {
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
                if reason == 0 {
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
    if loaded {
        report("/Stopped", pos, paused != 0)
    }
    if !loaded || error {
        Err("Playback failed. Check server permissions and file compatibility.".into())
    } else {
        Ok(())
    }
}
#[test]
fn player_load() {
    unsafe { run("", "test", 0, None, None, "DirectPlay", |_, _, _| {}).unwrap() }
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
            |_, _, _| {},
        )
    };
    if first
        .as_ref()
        .is_err_and(|e| e == "Preview decoder did not produce a frame")
        && !job.stopped()
    {
        let mut retry = job;
        retry.software = true;
        return unsafe { run(url, auth, 0, None, Some(retry), "Preview", |_, _, _| {}) };
    }
    first
}
