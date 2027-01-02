use super::*;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
};
#[test]
fn mock_server() {
    mock(false, false)
}
#[test]
fn embedded_video() {
    mock(true, false)
}
#[test]
fn playback_fallback() {
    mock(false, true)
}
fn mock(embedded: bool, fallback: bool) {
    let socket = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = format!("http://{}", socket.local_addr().unwrap());
    let worker = thread::spawn(move || {
        let mut actions = vec![];
        for incoming in socket.incoming() {
            let mut s = incoming.unwrap();
            s.set_read_timeout(Some(std::time::Duration::from_secs(4)))
                .unwrap();
            let mut r = BufReader::new(&s);
            let mut hdr = String::new();
            while !hdr.ends_with("\r\n\r\n") {
                if r.read_line(&mut hdr).unwrap() == 0 {
                    break;
                }
            }
            let n = hdr
                .lines()
                .find_map(|l| {
                    l.to_lowercase()
                        .strip_prefix("content-length: ")
                        .and_then(|n| n.parse::<usize>().ok())
                })
                .unwrap_or_default();
            let mut body = vec![0; n];
            r.read_exact(&mut body).unwrap();
            let path = hdr
                .split_whitespace()
                .nth(1)
                .unwrap()
                .split('?')
                .next()
                .unwrap();
            eprintln!("{path}");
            actions.push(path.to_string());
            let mut mime = "application/json";
            let mut status = "200 OK";
            let data = match path {
                "/Users/AuthenticateByName" => {
                    assert_eq!(
                        serde_json::from_slice::<Value>(&body).unwrap()["Pw"],
                        "mock"
                    );
                    br#"{"User":{"Id":"usr"},"AccessToken":"dummy"}"#.to_vec()
                }
                "/Items" if hdr.contains("SortBy=Random") => br#"{"Items":[{"Id":"older","Name":"Archive","Type":"Series"}]}"#.to_vec(),
                "/Items" => br#"{"Items":[{"Id":"movie","Name":"Test","Type":"Movie"}]}"#.to_vec(),
                "/UserItems/Resume" | "/Shows/NextUp" => br#"{"Items":[],"TotalRecordCount":0,"StartIndex":0}"#.to_vec(),
                "/Users/usr/Items/movie"=>br#"{"Id":"movie","Name":"Test","Type":"Movie","People":[{"Id":"person","Name":"Actor"}]}"#.to_vec(),
                "/Items/movie/Similar"=>br#"{"Items":[{"Id":"other","Name":"Other","Type":"Movie"}]}"#.to_vec(),
                "/Users/usr/FavoriteItems/movie"=>br#"{}"#.to_vec(),
                "/Items/movie/PlaybackInfo" => {
                    let request: Value=serde_json::from_slice(&body).unwrap();
                    assert_eq!(request["EnableTranscoding"],true);
                    if !fallback || request["EnableDirectPlay"] == true {
                        br#"{"PlaySessionId":"session","MediaSources":[{"Id":"file","SupportsDirectPlay":true}]}"#.to_vec()
                    } else if request["EnableDirectStream"] == true {
                        br#"{"PlaySessionId":"remux","MediaSources":[{"Id":"file","SupportsDirectStream":true,"SupportsTranscoding":true,"TranscodingUrl":"/Videos/movie/remux?TranscodeReasons=ContainerNotSupported"}]}"#.to_vec()
                    } else {
                        assert_eq!(request["AllowVideoStreamCopy"],false);
                        br#"{"PlaySessionId":"transcode","MediaSources":[{"Id":"file","SupportsTranscoding":true,"TranscodingUrl":"/Videos/movie/transcode?VideoCodec=h264&AudioCodec=aac"}]}"#.to_vec()
                    }
                }
                "/Videos/movie/stream" | "/Videos/movie/remux" if fallback => {
                    status = "404 Not Found";
                    vec![]
                }
                "/Videos/movie/stream" | "/Videos/movie/transcode" => {
                    eprintln!("{hdr}");
                    mime = "video/x-yuv4mpeg";
                    let mut b = b"YUV4MPEG2 W64 H36 F10:1 Ip A1:1 C420jpeg\n".to_vec();
                    for i in 0..60 {
                        b.extend(b"FRAME\n");
                        b.resize(b.len() + 64 * 36, 20 + i);
                        b.resize(b.len() + 64 * 18, 128);
                    }
                    b
                }
                _ => {
                    if fallback && path.starts_with("/Sessions/Playing") {
                        let report: Value=serde_json::from_slice(&body).unwrap();
                        assert_eq!(report["PlayMethod"],"Transcode");
                        assert_eq!(report["PlaySessionId"],"transcode");
                    }
                    b"{}".to_vec()
                },
            };
            if path != "/Users/AuthenticateByName" {
                assert!(hdr.contains("Token=\"dummy\""))
            }
            write!(s,"HTTP/1.1 {status}\r\nContent-Length: {}\r\nContent-Type: {mime}\r\nConnection: close\r\n\r\n",data.len()).unwrap();
            let _ = s.write_all(&data);
            if path.ends_with("/Stopped") {
                break;
            }
        }
        actions
    });
    let api = Api::login(addr, "name".into(), "mock".into()).unwrap();
    let page = api.home_with_spotlight(&Value::Null).unwrap();
    let item = page.iter().find(|r| r.0 == "Recently added").unwrap().1[0].clone();
    assert_eq!(item["Id"], "movie");
    assert_eq!(
        page.iter().find(|r| r.0 == "Spotlight").unwrap().1[0]["Id"],
        "older"
    );
    if !embedded {
        let expanded = hub::detail(&api, &item);
        assert_eq!(expanded["item"]["People"][0]["Name"], "Actor");
        assert_eq!(expanded["similar"][0]["Id"], "other");
        let discover = api.discover(Some(item.clone()));
        assert!(discover
            .iter()
            .any(|(name, _)| name == "Because you watched Test"));
        for verb in ["POST", "DELETE"] {
            api.request("/Users/usr/FavoriteItems/movie", verb, None)
                .unwrap();
        }
        player::play(api, item, 0, None).unwrap();
    } else {
        unsafe {
            let h = CreateWindowExW(
                0,
                w("STATIC").as_ptr(),
                null(),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                0,
                0,
                1040,
                680,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            let (tx, rx) = channel();
            let (mut d, port) = deck::Deck::open(h, &item, 0, tx).unwrap();
            assert_eq!(GetParent(d.host), h);
            d.key(80);
            assert_ne!(GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST, 0);
            d.key(80);
            assert_eq!(GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST, 0);
            let task = thread::spawn(move || player::play(api, item, 0, Some(port)));
            let now = std::time::Instant::now();
            let mut found = false;
            let mut metadata = false;
            let mut volume_test = false;
            let mut frames = 0;
            let mut stopped = false;
            let mut saw_pause = false;
            while !task.is_finished() && now.elapsed().as_secs() < 15 {
                let mut m = MSG::default();
                while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
                if !GetWindow(d.host, GW_CHILD).is_null() {
                    found = true
                }
                while let Ok(msg) = rx.try_recv() {
                    if let Msg::Mixer(level, _, _, _) = msg {
                        volume_test |= level == 37;
                    }
                    if let Msg::Tracks(_, ref stats) = msg {
                        metadata = stats.contains("64 x 36");
                    }
                    if let Msg::Time(pos, _, paused) = msg {
                        eprintln!("embedded position {pos}");
                        frames += 1;
                        saw_pause |= paused;
                        if pos >= 20_000_000 && !stopped {
                            d.motion();
                            d.draw(h, 990, 620);
                            let (created, fallback) = d.header_layer_state();
                            assert!(created);
                            eprintln!(
                                "Transparent playback header: {}",
                                if fallback {
                                    "colour key"
                                } else {
                                    "per-pixel alpha"
                                }
                            );
                            let host = d.host;
                            d.click(40, 36);
                            assert!(d.docked);
                            d.draw_docked(h, 990, 620);
                            assert_eq!(d.host, host);
                            assert_eq!(GetParent(d.host), h);
                            d.test_dock_action(0);
                            assert!(!d.docked);
                            assert_eq!(d.host, host);
                            d.enter_dock();
                            d.draw_docked(h, 990, 620);
                            d.test_dock_action(1);
                            stopped = true;
                        }
                        if frames == 2 {
                            d.draw(h, 990, 620);
                            let _ = d.tx.send("set volume 37".into());
                            d.key(32)
                        } else if frames == 3 {
                            d.key(32)
                        }
                    }
                }
                thread::sleep(std::time::Duration::from_millis(10));
            }
            assert!(task.is_finished(), "embedded player timeout");
            let result = task.join().unwrap();
            d.finish();
            assert!(GetWindow(h, GW_CHILD).is_null());
            DestroyWindow(h);
            result.unwrap();
            assert!(found, "no embedded child window");
            assert!(frames > 2 && saw_pause && stopped);
            assert!(metadata, "missing libmpv stream stats");
            assert!(volume_test);
        }
    }
    let actions = worker.join().unwrap();
    if fallback {
        assert!(actions.iter().any(|s| s == "/Videos/movie/stream"));
        assert!(actions.iter().any(|s| s == "/Videos/movie/remux"));
        assert!(actions.iter().any(|s| s == "/Videos/movie/transcode"));
    }
    assert!(actions.iter().any(|s| s == "/Sessions/Playing"));
    assert!(actions.iter().any(|s| s == "/Sessions/Playing/Progress"))
}
/// A seekable clip at 10 frames a second. Session "s0" is cut off after
/// `cut` frames, as if the server had gone away, and later ones are whole.
/// Returns the address and a log of (path, position in ticks).
fn clip_server(frames: usize, cut: Option<usize>) -> (String, Receiver<(String, i64)>) {
    let socket = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = format!("http://{}", socket.local_addr().unwrap());
    let (log, seen) = channel();
    let mut clip = b"YUV4MPEG2 W64 H36 F10:1 Ip A1:1 C420jpeg\n".to_vec();
    let header = clip.len();
    for i in 0..frames {
        clip.extend(b"FRAME\n");
        clip.resize(clip.len() + 64 * 36, (20 + i % 200) as u8);
        clip.resize(clip.len() + 64 * 18, 128);
    }
    let clip = std::sync::Arc::new(clip);
    thread::spawn(move || {
        let mut session = 0;
        for incoming in socket.incoming() {
            let mut s = incoming.unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut head = String::new();
            while !head.ends_with("\r\n\r\n") {
                if r.read_line(&mut head).unwrap_or(0) == 0 {
                    break;
                }
            }
            let field = |name: &str| {
                head.lines().find_map(|l| {
                    let (k, v) = l.split_once(':')?;
                    k.eq_ignore_ascii_case(name).then(|| v.trim().to_owned())
                })
            };
            let n = field("content-length").map_or(0, |v| v.parse().unwrap());
            let mut body = vec![0; n];
            let _ = r.read_exact(&mut body);
            let target = head.split_whitespace().nth(1).unwrap_or("").to_owned();
            let path = target.split('?').next().unwrap().to_owned();
            let body: Value = serde_json::from_slice(&body).unwrap_or_default();
            let at = num(&body, "PositionTicks").max(num(&body, "StartTimeTicks"));
            let _ = log.send((path.clone(), at));
            if path.ends_with("/PlaybackInfo") {
                let info = json!({"PlaySessionId":format!("s{session}"),
                    "MediaSources":[{"Id":"file","SupportsDirectPlay":true}]})
                .to_string();
                session += 1;
                let _ = write!(
                    s,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{info}",
                    info.len()
                );
            } else if path.ends_with("/stream") {
                let from = field("range")
                    .and_then(|v| v.strip_prefix("bytes=")?.split('-').next()?.parse().ok())
                    .unwrap_or(0usize)
                    .min(clip.len());
                let end = match cut {
                    Some(n) if target.contains("PlaySessionId=s0") => header + n * (6 + 64 * 54),
                    _ => clip.len(),
                };
                if from >= end {
                    let _ = s.write_all(b"HTTP/1.1 503 Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                    continue;
                }
                let clip = clip.clone();
                // Seeking opens a second connection while the first is still full.
                thread::spawn(move || {
                    let _ = write!(s, "HTTP/1.1 206 Partial Content\r\nContent-Type: video/x-yuv4mpeg\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {from}-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", clip.len() - 1, clip.len(), clip.len() - from);
                    let _ = s.write_all(&clip[from..end]);
                });
            } else {
                let _ = s.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
                );
            }
        }
    });
    (addr, seen)
}
fn clip_api(base: String) -> Api {
    Api {
        base,
        user: "usr".into(),
        token: "dummy".into(),
        ..Default::default()
    }
}
#[test]
fn engine_dropped_stream_resumes() {
    let (base, seen) = clip_server(60, Some(30));
    player::play(clip_api(base), json!({"Id":"movie"}), 0, None).unwrap();
    while player::reports_pending() {
        thread::sleep(std::time::Duration::from_millis(10));
    }
    let seen: Vec<_> = seen.try_iter().collect();
    let all = |end: &str| -> Vec<i64> {
        seen.iter()
            .filter(|(p, _)| p.ends_with(end))
            .map(|(_, t)| *t)
            .collect()
    };
    eprintln!("{:?} {:?}", all("/PlaybackInfo"), all("/Stopped"));
    // One reconnect, from about three seconds in, then on to the real end.
    let starts = all("/PlaybackInfo");
    assert_eq!(starts.len(), 2);
    assert!((20_000_000..=31_000_000).contains(&starts[1]), "{starts:?}");
    let stops = all("/Stopped");
    assert_eq!(stops.len(), 2);
    assert_eq!(stops[0], starts[1]);
    assert!(stops[1] >= 55_000_000, "{stops:?}");
}
#[test]
fn engine_close_while_loading() {
    // Accepts connections and never answers.
    let socket = TcpListener::bind("127.0.0.1:0").unwrap();
    let api = clip_api(format!("http://{}", socket.local_addr().unwrap()));
    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (_tx, commands) = channel();
    let (updates, _rx) = channel();
    let port = deck::Port {
        wake: Default::default(),
        wid: 0,
        subtitles: false,
        subtitle_language: String::new(),
        audio_language: String::new(),
        commands,
        updates,
        cancel: cancel.clone(),
    };
    let task = thread::spawn(move || player::play(api, json!({"Id":"movie"}), 0, Some(port)));
    thread::sleep(std::time::Duration::from_millis(300));
    assert!(!task.is_finished());
    let now = std::time::Instant::now();
    cancel.store(true, std::sync::atomic::Ordering::Release);
    task.join().unwrap().unwrap();
    eprintln!("closed after {:?}", now.elapsed());
    assert!(now.elapsed().as_secs() < 1);
}
#[test]
fn engine_rapid_seeks_add_up() {
    unsafe {
        let h = CreateWindowExW(
            0,
            w("STATIC").as_ptr(),
            null(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            0,
            0,
            1040,
            680,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        let (base, _seen) = clip_server(300, None);
        let item = json!({"Id":"movie","Name":"Clip"});
        let (tx, rx) = channel();
        let (mut d, port) = deck::Deck::open(h, &item, 0, tx).unwrap();
        let task = thread::spawn(move || player::play(clip_api(base), item, 0, Some(port)));
        let begun = std::time::Instant::now();
        let mut pressed = None;
        let mut landed = None;
        while !task.is_finished() && begun.elapsed().as_secs() < 20 {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            for msg in rx.try_iter() {
                if let Msg::Time(pos, _, _) = msg {
                    if pressed.is_none() && pos >= 10_000_000 {
                        for _ in 0..10 {
                            let _ = d.tx.send("seek 1".into());
                        }
                        pressed = Some((pos, std::time::Instant::now()));
                    } else if let (Some((from, at)), None) = (pressed, landed) {
                        if pos - from >= 95_000_000 {
                            landed = Some((pos - from, at.elapsed()));
                            d.key(81);
                        }
                    }
                }
            }
            thread::sleep(std::time::Duration::from_millis(5));
        }
        d.key(81);
        task.join().unwrap().unwrap();
        d.finish();
        DestroyWindow(h);
        eprintln!("ten one-second seeks: {landed:?}");
        // All ten count, give or take playback time and keyframe rounding.
        assert!(landed.is_some_and(|(moved, took)| moved < 150_000_000 && took.as_secs() < 3));
    }
}
#[test]
fn window_render() {
    unsafe { window::launch() }
}
pub unsafe fn frame(h: HWND, u: &mut Ui, a: i32, b: i32) {
    assert!(!h.is_null() && a >= 880 && b >= 500);
    assert_eq!(u.hits.len(), 4);
    assert!(u
        .hits
        .iter()
        .any(|(_, a)| matches!(a, Act::Pick("profiles"))));
    assert_eq!(read(u.edits[0]), "");
    // A failed request must release its in-flight slot, not leave a permanent placeholder.
    let missing = "/Items/fixture/Images/Primary".to_owned();
    u.art.insert(missing.clone(), None);
    let cancel = Default::default();
    u.art_jobs.insert(missing.clone(), ArtJob { id: 1, cancel });
    u.tx.send(Msg::Art(1, missing.clone(), None)).unwrap();
    u.poll();
    assert!(
        !u.art.contains_key(&missing),
        "failed artwork must not remain in the in-flight cache"
    );
    // Cancellation must not let a late Home response repopulate the UI.
    u.api = Some(Api {
        base: "https://fixture.invalid".into(),
        ..Default::default()
    });
    u.stack.push((Page::Home, 0));
    let (g, cancel) = u.begin_load();
    u.action(Act::Back);
    assert!(!u.busy && cancel.load(std::sync::atomic::Ordering::Acquire));
    u.tx.send(Msg::Data(
        g,
        Ok(vec![("stale".into(), vec![json!({"Name":"stale"})])]),
    ))
    .unwrap();
    u.poll();
    assert!(u.sections.is_empty());
    u.api
        .as_ref()
        .unwrap()
        .expired
        .store(true, std::sync::atomic::Ordering::Release);
    u.poll();
    assert!(u.api.is_none());
    assert_eq!(read(u.edits[0]), "https://fixture.invalid");
    assert_eq!(u.status, SESSION_EXPIRED);
    u.status.clear();
    SetWindowTextW(u.edits[0], w("").as_ptr());

    let dc = GetDC(h);
    let mem = CreateCompatibleDC(dc);
    let bitmap = CreateCompatibleBitmap(dc, 3440, 1440);
    let old = SelectObject(mem, bitmap);
    if std::env::var_os("LUMA_PREVIEW").is_some() {
        for (i, count) in [1, 40, 125, 1536, 0].into_iter().enumerate() {
            let rect = [i as i32 * 164, 0, 164, 110];
            u.sky.show(mem, rect);
            unwatched_badge(
                &Brush(mem),
                rect,
                &json!({"Type":"Series","UserData":{"UnplayedItemCount":count}}),
            );
        }
        dump(mem, 820, 110, "counts");
    }
    u.prefs = [true; 5];
    u.api = Some(Api::default());
    u.stack.push((Page::Home, 0));
    let item = json!({"Id":"demo","Type":"Movie","Name":"Saltglass","OfficialRating":"GB-12","Genres":["Drama","Mystery"],"CommunityRating":8.2,"CriticRating":93,"MediaStreams":[{"Type":"Video","Width":3840,"VideoRange":"HDR"}],"RunTimeTicks":66600000000i64,"BackdropImageTags":["art"],"ProductionYear":2026,"Overview":"When the tide uncovers a long-lost research station, two sisters return to the island where they grew up. Inside, they find a logbook that could explain why their father disappeared twenty years ago."});
    u.sections
        .push(("Recently added".into(), vec![item.clone(); 24]));
    u.art.insert(
        "/Items/demo/Images/Backdrop/0?maxWidth=240&quality=85&tag=art".into(),
        Some(Image::dusk()),
    );
    u.art.insert(
        "/Items/demo/Images/Primary?maxWidth=400&quality=88".into(),
        Some(Image::dusk()),
    );
    u.art.insert(
        "/Items/demo/Images/Backdrop/0?maxWidth=1920&quality=90&tag=art".into(),
        Some(Image::dusk()),
    );
    for width in [936, 1180, 3440] {
        u.render(&Brush(mem), width, 1440);
        let cards: Vec<_> = u
            .hits
            .iter()
            .filter(|(_, a)| matches!(a, Act::Open(_) | Act::Info(_)))
            .collect();
        assert!(cards.len() >= if width > 2000 { 9 } else { 3 });
        assert!(u
            .hits
            .iter()
            .any(|(_, a)| matches!(a,Act::Shift(_,n) if *n>0)));
        if std::env::var_os("LUMA_PREVIEW").is_some() {
            dump(mem, width, 1440, "home");
        }
        for (r, _) in cards {
            assert!(r[0] >= 0 && r[0] + r[2] <= width)
        }
        assert!(u.art_jobs.is_empty());
    }
    let mut shows = vec![];
    for (i, name) in ["Meridian Signal", "The Juniper Letters"]
        .iter()
        .enumerate()
    {
        let id = format!("episode{i}");
        shows.push(json!({"Id":id,"Name":if i==0{"An Echo in the Static"}else{"Between the Lines"},"SeriesName":name,"Type":"Episode","ParentIndexNumber":7-i,"IndexNumber":8-i*7,"RunTimeTicks":25200000000i64,"UserData":{"PlaybackPositionTicks":21600000000i64-i as i64*12600000000}}));
        u.art.insert(
            format!("/Items/{id}/Images/Primary?maxWidth=720&quality=88"),
            Some(Image::dusk()),
        );
    }
    u.sections.insert(0, ("Continue watching".into(), shows));
    u.render(&Brush(mem), 1440, 800);
    let dark = GetPixel(mem, 1040, 76) & 255;
    assert!(dark < 25, "Artwork appeared before the clip");
    u.preview.test_frame();
    u.render(&Brush(mem), 1440, 800);
    let above = GetPixel(mem, 1040, 76) & 255;
    let below = GetPixel(mem, 1040, 77) & 255;
    assert!(
        above > dark + 25 && above.abs_diff(below) < 5,
        "Navigation seam"
    );
    assert!((GetPixel(mem, 1040, 551) & 255) < 15, "Bottom fade");
    // Manual preview is always reachable, even when autoplay is disabled.
    u.prefs[4] = false;
    u.preview.clear();
    u.render(&Brush(mem), 1440, 800);
    assert!(u.spotlight.is_none());
    assert!(u.hits.iter().any(|(_, a)| matches!(a, Act::Trailer)));
    u.action(Act::Trailer);
    u.render(&Brush(mem), 1440, 800);
    assert!(u.preview_manual && u.spotlight.is_some() && u.preview.selected());
    u.action(Act::Trailer);
    u.render(&Brush(mem), 1440, 800);
    assert!(!u.preview_manual && u.spotlight.is_none());
    // Returning to a nearly-top scroll position must start the hero again.
    u.prefs[4] = true;
    u.scroll = 45;
    u.target = 45;
    u.render(&Brush(mem), 1440, 800);
    assert!(u.spotlight.is_some() && u.preview.selected());
    u.scroll = 0;
    u.target = 0;
    u.preview.test_frame();
    u.render(&Brush(mem), 1440, 800);
    let info_y = |ui: &Ui| {
        ui.hits
            .iter()
            .find(|(_, act)| matches!(act, Act::Info(_)))
            .unwrap()
            .0[1]
    };
    let initial = info_y(u);
    u.scroll_by(180);
    u.scroll_clock = Some(std::time::Instant::now() - std::time::Duration::from_millis(16));
    assert!(u.animate() && u.scroll > 0 && u.scroll < 180);
    u.render(&Brush(mem), 1440, 800);
    assert_eq!(info_y(u), initial - u.scroll);
    u.scroll_by(-360);
    for _ in 0..100 {
        if !u.scrolling() {
            break;
        }
        let before = u.scroll;
        u.scroll_clock = Some(std::time::Instant::now() - std::time::Duration::from_millis(16));
        u.animate();
        assert!(u.scroll >= 0 && u.scroll <= before);
    }
    assert_eq!(u.scroll, 0);
    u.prefs[3] = false;
    u.scroll_by(180);
    u.animate();
    assert_eq!(u.scroll, 180);
    u.scroll_by(-180);
    u.animate();
    u.prefs[3] = true;
    if std::env::var_os("LUMA_BENCH").is_some() {
        for (w, h) in [(1440, 800), (3440, 1440)] {
            u.render(&Brush(mem), w, h);
            u.target = 360;
            let mut samples = Vec::new();
            GdiFlush();
            for step in 1..=36 {
                u.scroll = step * 10;
                let start = std::time::Instant::now();
                u.render(&Brush(mem), w, h);
                GdiFlush();
                samples.push(start.elapsed().as_micros());
                if step <= 20 {
                    assert!(u.hits.iter().any(|(_, a)| matches!(a, Act::Info(_))));
                }
            }
            samples.sort();
            eprintln!(
                "Home {w}x{h} render microseconds median {} p95 {} max {}",
                samples[18], samples[34], samples[35]
            );
            u.target = 0;
            u.scroll = 0;
        }
    }
    if std::env::var_os("LUMA_PREVIEW").is_some() {
        u.preview.demo_frame(&u.sky);
    }
    for (width, height) in [(936, 555), (1440, 800), (1920, 1080), (3440, 1440)] {
        u.render(&Brush(mem), width, height);
        let cards: Vec<_> = u
            .hits
            .iter()
            .filter(|(_, a)| matches!(a,Act::Open(v) if txt(v,"Type")=="Episode"))
            .collect();
        assert_eq!(cards.len(), 2);
        assert_eq!(cards[0].0[1], cards[1].0[1]);
        assert!(cards[0].0[0] + cards[0].0[2] < cards[1].0[0]);
        let (rect, ..) = u.spotlight.as_ref().unwrap();
        assert_eq!((rect[0], rect[1], rect[2]), (0, 0, width));
        assert!(rect[3] >= height / 2 && rect[3] <= height * 2 / 3 && cards[0].0[1] >= rect[3]);
        assert!(cards[0].0[1] + cards[0].0[3] <= height);
        assert!(u.hits.iter().any(|(_, a)| matches!(a, Act::Explore)));
        let strip: Vec<_> = u
            .hits
            .iter()
            .filter(|(r, a)| matches!(a, Act::Spotlight(_)) && r[1] > rect[3] / 2)
            .collect();
        assert_eq!(strip.len(), 7);
        let info = u
            .hits
            .iter()
            .find(|(_, a)| matches!(a, Act::Info(_)))
            .unwrap()
            .0;
        let font = if width >= 2100 {
            23
        } else if width >= 1500 {
            19
        } else {
            16
        };
        assert!(info[2] >= Brush(mem).label_width("More info", font, true) + font + 40);
        assert!(info[0] + info[2] < strip[0].0[0]);
        assert!(strip.iter().all(|(rect, _)| rect[2] == strip[0].0[2]));
        assert!(strip.windows(2).all(|p| p[0].0[0] + p[0].0[2] < p[1].0[0]));
        if height >= 800 {
            assert_eq!(
                u.hits
                    .iter()
                    .filter(|(r, a)| r[1] >= cards[0].0[1]
                        && matches!(a,Act::Now(v) if txt(v,"Type")=="Episode"))
                    .count(),
                2
            );
            let resume = u.resume_item().unwrap();
            assert!(!u
                .hits
                .iter()
                .any(|(r, a)| r[1] < cards[0].0[1]
                    && matches!(a,Act::Now(v) if v["Id"]==resume["Id"])));
        }
        if std::env::var_os("LUMA_PREVIEW").is_some() {
            dump(mem, width, height, "paired");
        }
    }
    let more = u
        .hits
        .iter()
        .find(|(_, act)| matches!(act, Act::Menu(_)))
        .unwrap()
        .0;
    u.mouse = (more[0] + 12, more[1] + 10);
    u.popup_at(u.mouse);
    assert!(u.hub.ctx.popup.is_some());
    u.render(&Brush(mem), 3440, 1440);
    u.popup_input(WM_KEYDOWN, 27, (0, 0));
    assert!(u.hub.ctx.popup.is_none());
    u.render(&Brush(mem), 1440, 800);
    let (button, act) = u
        .hits
        .iter()
        .find(|(_, act)| matches!(act, Act::Menu(_)))
        .unwrap()
        .clone();
    u.mouse = (button[0] + 10, button[1] + 10);
    u.action(act);
    u.render(&Brush(mem), 1440, 800);
    assert!(u.hub.ctx.popup.is_some());
    if std::env::var_os("LUMA_PREVIEW").is_some() {
        dump(mem, 1440, 800, "popup");
    }
    u.popup_input(WM_LBUTTONUP, 0, (3, 150));
    let user = hub::key(u.api.as_ref().unwrap());
    let saved = u.sections.clone();
    u.changed(
        user.clone(),
        "episode0".into(),
        context::Command::Clear,
        Err("offline".into()),
    );
    assert_eq!(saved, u.sections);
    u.status.clear();
    u.changed(user, "episode0".into(), context::Command::Clear, Ok(()));
    assert_eq!(
        u.sections
            .iter()
            .find(|s| s.0 == "Continue watching")
            .unwrap()
            .1
            .len(),
        1
    );
    u.sections = saved;
    u.hub.fx.notice = None;
    u.action(Act::Spotlight(-1));
    u.render(&Brush(mem), 1440, 800);
    assert_eq!(u.spotlight.as_ref().unwrap().2, 6);
    u.action(Act::Spotlight(0));
    u.sections.push((
        "Libraries".into(),
        vec![json!({"Id":"demo","Type":"CollectionFolder","Name":"Movies"})],
    ));
    u.art.insert(
        "/Items/demo/Images/Primary?maxWidth=720&quality=88".into(),
        Some(Image::dusk()),
    );
    u.render(&Brush(mem), 1920, 1080);
    assert!(!u
        .hits
        .iter()
        .any(|(_, a)| matches!(a,Act::Open(v) if txt(v,"Type")=="CollectionFolder")));
    u.sections.retain(|(name, _)| name != "Libraries");
    u.sections[0].1.truncate(1);
    u.render(&Brush(mem), 3440, 1440);
    assert_eq!(
        u.hits
            .iter()
            .filter(|(_, a)| matches!(a,Act::Open(v) if txt(v,"Type")=="Episode"))
            .count(),
        1
    );
    let original_stack = u.stack.clone();
    u.hub.config["cinema"] = json!(true);
    for (w, h) in [(936, 555), (1920, 1080), (3440, 1440)] {
        u.render(&Brush(mem), w, h);
        assert!(u.hits.iter().any(|(_, a)| matches!(a, Act::Go(Page::Home))));
        if std::env::var_os("LUMA_PREVIEW").is_some() {
            dump(mem, w, h, "cinema");
        }
    }
    u.hub.config["cinema"] = json!(false);
    for (name, offset, back) in [
        ("Movies", 0, false),
        ("Series", 0, false),
        ("Favourites", 0, false),
        ("Search", 0, true),
        ("Movies", 60, true),
    ] {
        let page = Page::Browse(name.into(), String::new(), offset);
        u.stack.push((page.clone(), 0));
        u.hits.clear();
        u.navigation(&Brush(mem), 1180, &page);
        assert_eq!(
            u.hits.iter().any(|(_, a)| matches!(a, Act::Back)),
            back,
            "{name} offset {offset}"
        );
    }
    u.stack
        .push((Page::Browse("Movies".into(), String::new(), 0), 0));
    u.render(&Brush(mem), 936, 555);
    assert_eq!(
        u.hits
            .iter()
            .filter(|(_, a)| matches!(a, Act::Pick(_)))
            .count(),
        1
    );
    if std::env::var_os("LUMA_PREVIEW").is_some() {
        dump(mem, 936, 555, "filters");
    }
    u.action(Act::Pick("filters"));
    u.render(&Brush(mem), 936, 555);
    if std::env::var_os("LUMA_PREVIEW").is_some() {
        dump(mem, 936, 555, "filtermenu");
    }
    u.popup_input(WM_KEYDOWN, 40, (0, 0));
    u.popup_input(WM_KEYDOWN, 13, (0, 0));
    u.render(&Brush(mem), 936, 555);
    assert!(u.hub.ctx.popup.is_some());
    u.popup_input(WM_KEYDOWN, 37, (0, 0));
    u.render(&Brush(mem), 936, 555);
    assert!(u.filter_popup_open());
    u.popup_input(WM_KEYDOWN, 27, (0, 0));
    assert!(u.hub.ctx.popup.is_none());
    u.stack = original_stack;
    u.action(Act::Settings);
    u.render(&Brush(mem), 936, 552);
    let order = u.focus_order(936, 552);
    assert!(!order.is_empty());
    u.key_focus = Some(order[0]);
    u.draw_focus(&Brush(mem), 936, 552);
    assert!(u.key_focus.is_some());
    u.key_focus = None;
    assert!(u.hits.iter().any(|(_, a)| matches!(a, Act::Logout)));
    assert_eq!(
        u.hits
            .iter()
            .filter(|(_, a)| matches!(a, Act::Look(_)))
            .count(),
        5
    );
    let original = u.hub.config.clone();
    for i in 0..5 {
        u.action(Act::Look(i));
        assert_eq!(style::palette().0, style::LOOKS[i].0);
        u.render(&Brush(mem), 936, 555);
    }
    u.action(Act::Reduce);
    assert_eq!(style::reduced(), u.hub.config["reduce"] == true);
    u.hub.config = original;
    style::apply(&u.hub.config);
    u.hub.fx.notice = None;
    if std::env::var_os("LUMA_PREVIEW").is_some() {
        u.render(&Brush(mem), 936, 555);
        dump(mem, 936, 555, "settings");
    }
    assert!(u.hits.iter().any(|(_, a)| matches!(a, Act::ServerActivity)));
    assert!(u.hits.iter().any(|(_, a)| matches!(a, Act::Dashboard)));
    let mut native_target =
        native::NativeRenderer::new(h, (936, 552)).expect("Direct2D render target");
    for (category, _, _) in settings::Category::ALL {
        u.action(Act::SettingsPage(category));
        for (width, height) in [(936, 552), (1440, 800), (3440, 1440)] {
            u.render(&Brush(mem), width, height);
            let legacy_hits: Vec<_> = u.hits.iter().map(|(r, _)| *r).collect();
            u.settings_state.native_active = true;
            let scene = native::record(width, height, || u.render(&Brush::native(), width, height));
            assert!(scene.balanced() && !scene.commands.is_empty());
            assert_eq!(
                legacy_hits,
                u.hits.iter().map(|(r, _)| *r).collect::<Vec<_>>()
            );
            assert!(
                native_target.draw(&scene, scene.size),
                "native Settings {:?} {width}x{height}",
                category
            );
            u.settings_state.native_active = false;
            assert!(u.hits.iter().any(|(_, a)| matches!(a, Act::Dashboard)));
            assert!(u.hits.iter().all(|(r, _)| r[0] >= 0
                && r[1] >= 0
                && r[0] + r[2] <= width
                && r[1] + r[3] <= height));
            if width == 3440 && category == settings::Category::Appearance {
                let left = u
                    .hits
                    .iter()
                    .find(|(_, a)| matches!(a, Act::Back))
                    .unwrap()
                    .0[0];
                assert!(left <= 64);
                let cards: Vec<_> = u
                    .hits
                    .iter()
                    .filter(|(_, a)| matches!(a, Act::Toggle(1) | Act::Toggle(2)))
                    .collect();
                assert_eq!(cards.len(), 2);
                assert_eq!(cards[0].0[0], cards[1].0[0]);
                assert!(cards[0].0[1] < cards[1].0[1]);
                assert!(cards[0].0[2] <= 1250);
                let home = u
                    .hits
                    .iter()
                    .find(|(_, a)| matches!(a, Act::HomeOrder))
                    .unwrap();
                assert_eq!(home.0[1], cards[0].0[1]);
                assert!(home.0[0] > cards[0].0[0] + cards[0].0[2]);
            }
            if std::env::var_os("LUMA_PREVIEW").is_some() && (width == 1440 || width == 3440) {
                dump(
                    mem,
                    width,
                    height,
                    &format!("settings-{category:?}-{width}"),
                );
            }
        }
    }
    drop(native_target);
    u.action(Act::SettingsPage(settings::Category::Appearance));
    u.render(&Brush(mem), 936, 552);
    assert!(u.settings_state.limit > 0);
    assert!(u.scroll_by(9999));
    assert!(u.scrolling());
    for _ in 0..60 {
        if !u.scrolling() {
            break;
        }
        u.settings_state.clock =
            Some(std::time::Instant::now() - std::time::Duration::from_millis(16));
        u.animate();
    }
    assert_eq!(u.settings_state.scroll, u.settings_state.limit);
    u.render(&Brush(mem), 936, 552);
    assert!(u
        .hits
        .iter()
        .any(|(_, a)| matches!(a, Act::ConfigToggle("home_other"))));
    u.action(Act::SettingsPage(settings::Category::Server));
    u.settings_state.dashboard_pending = true;
    let serial = u.settings_state.serial;
    u.dashboard_result(serial, Ok(false));
    assert!(u.web_home.is_none());
    assert!(u.settings_state.dashboard_status.contains("administrator"));
    u.action(Act::SettingsPage(settings::Category::Updates));
    u.settings_state.checking = true;
    let serial = u.settings_state.serial;
    u.settings_update_result(serial.wrapping_sub(1), Ok(("v99.0.0".into(), true)));
    assert!(u.settings_state.checking);
    u.settings_update_result(serial, Ok(("v2.7.0".into(), true)));
    assert!(u.settings_state.update_available);
    u.render(&Brush(mem), 1440, 800);
    assert!(u.hits.iter().any(|(_, a)| matches!(a, Act::ReleasePage)));
    // A failed download says why, and can be retried in place.
    u.settings_state.downloading = true;
    u.settings_state.checking = true;
    u.tx.send(Msg::Downloaded(serial, Err("No signature".into())))
        .unwrap();
    u.poll();
    assert_eq!(u.settings_state.update_status, "No signature");
    assert!(u.settings_state.update_failed && u.settings_state.update_available);
    u.render(&Brush(mem), 1440, 800);
    assert!(u.hits.iter().any(|(_, a)| matches!(a, Act::DownloadUpdate)));
    // Changing channel drops the other channel's offer and late replies.
    assert!(!u.hub.enabled("preview_updates"));
    u.action(Act::ConfigToggle("preview_updates"));
    assert!(u.hub.enabled("preview_updates") && !u.settings_state.update_available);
    u.settings_state.checking = true;
    u.settings_update_result(serial, Ok(("v99.0.0".into(), true)));
    assert!(!u.settings_state.update_available);
    u.settings_state.checking = false;
    u.action(Act::ConfigToggle("preview_updates"));
    u.action(Act::SettingsPage(settings::Category::Integrations));
    u.hub.config["discord"] = Value::Null;
    assert!(!u.hub.enabled("discord"));
    u.hub.config["discord"] = json!("12345");
    assert!(!u.hub.enabled("discord"));
    u.render(&Brush(mem), 936, 555);
    assert!(u
        .hits
        .iter()
        .any(|(_, a)| matches!(a, Act::EditSetting("seerr_key"))));
    u.settings_state.scroll = u.settings_state.limit;
    u.settings_state.target = u.settings_state.limit;
    u.render(&Brush(mem), 936, 555);
    assert!(u
        .hits
        .iter()
        .any(|(_, a)| matches!(a, Act::ConfigToggle("discord"))));
    u.action(Act::ConfigToggle("discord"));
    assert!(u.hub.enabled("discord"));
    u.action(Act::ConfigToggle("discord"));
    assert!(!u.hub.enabled("discord"));
    assert!(u.settings && u.hub.editing.is_empty());
    u.action(Act::SettingsPage(settings::Category::Playback));
    let old_next = u.hub.enabled("next");
    u.action(Act::ConfigToggle("next"));
    assert_ne!(u.hub.enabled("next"), old_next);
    u.action(Act::ConfigToggle("next"));
    u.action(Act::Back);
    assert!(!u.settings);
    u.activity.open = true;
    u.activity.snapshot = Some(activity::Snapshot {
        admin: true,
        streams: vec![activity::Stream {
            user: "Demo viewer".into(),
            title: "Demo series / Episode one".into(),
            device: "Fynvi / Desktop".into(),
            method: "Direct Play".into(),
            paused: false,
            position: 300000000,
            duration: 600000000,
        }],
    });
    for (width, height) in [(936, 555), (1440, 800), (3440, 1440)] {
        u.render(&Brush(mem), width, height);
        assert!(!u.hits.iter().any(|(_, a)| matches!(a, Act::Dashboard)));
        assert!(u
            .hits
            .iter()
            .any(|(_, a)| matches!(a, Act::ActivityRefresh)));
        if std::env::var_os("LUMA_PREVIEW").is_some() && width == 1440 {
            dump(mem, width, height, "activity");
        }
    }
    u.activity.popover = true;
    u.render(&Brush(mem), 936, 555);
    assert!(u.hits.iter().any(|(_, a)| matches!(a, Act::ServerActivity)));
    assert!(u
        .hits
        .iter()
        .all(|(_, a)| !matches!(a, Act::Now(_) | Act::Open(_))));
    u.action(Act::ServerActivity);
    assert!(u.activity.open && !u.activity.popover);
    u.action(Act::Dashboard);
    assert!(u.activity.open && u.web_home.is_none());
    u.activity.snapshot.as_mut().unwrap().admin = false;
    u.render(&Brush(mem), 936, 555);
    assert!(!u.hits.iter().any(|(_, a)| matches!(a, Act::Dashboard)));
    u.action(Act::Back);
    assert!(!u.activity.open);
    u.action(Act::QuickPalette);
    u.render(&Brush(mem), 936, 555);
    assert!(u.quick && u.hits.iter().any(|(_, a)| matches!(a, Act::Search)));
    u.action(Act::Back);
    assert!(!u.quick);
    u.prefs = [false; 5];
    u.render(&Brush(mem), 936, 552);
    assert!(!u.hits.iter().any(|(_, a)| matches!(a, Act::Spotlight(_))));
    u.prefs = [true; 5];
    focus::keyboard_keeps_its_place(u, mem);
    u.action(Act::Info(
        json!({"Type":"Series","Name":"Test series","Id":"demo","BackdropImageTags":["art"]}),
    ));
    u.render(&Brush(mem), 1920, 1080);
    assert!(u.hits.iter().any(|(_, act)| matches!(act, Act::Open(_))));
    assert!(!u.hits.iter().any(|(_, act)| matches!(act, Act::Play(_))));
    assert!(u.spotlight.is_none() && !u.preview.selected());
    assert!(!u.hits.iter().any(|(_, a)| matches!(a, Act::Trailer)));
    title_backdrop_follows_every_input(u, mem);
    browsing_matches_processor_path(u, mem);
    artwork_slots_follow_the_page(u);
    prepared_artwork_matches_first_paint(mem);
    u.hub.data = json!({"episodes":[{"Id":"episode0","Name":"Pilot","Type":"Episode","ParentIndexNumber":1,"IndexNumber":1},{"Id":"episode1","Name":"Return","Type":"Episode","ParentIndexNumber":2,"IndexNumber":1}],"similar":[]});
    u.render(&Brush(mem), 936, 555);
    assert!(u
        .hits
        .iter()
        .any(|(r, a)| matches!(a,Act::Info(v) if v["Name"]=="Pilot") && r[1] + r[3] <= 555));
    if std::env::var_os("LUMA_PREVIEW").is_some() {
        dump(mem, 936, 555, "series");
        u.render(&Brush(mem), 1920, 1080);
        dump(mem, 1920, 1080, "series");
    }
    assert!(u
        .hits
        .iter()
        .any(|(_, a)| matches!(a,Act::Now(v) if v["Name"]=="Pilot")));
    u.render(&Brush(mem), 880, 500);
    let buttons: Vec<_> = u
        .hits
        .iter()
        .filter(|(_, act)| {
            matches!(
                act,
                Act::Tab(_) | Act::Season | Act::SaveTitle | Act::Favourite
            )
        })
        .map(|(r, _)| *r)
        .collect();
    for (i, a) in buttons.iter().enumerate() {
        for b in &buttons[i + 1..] {
            assert!(
                a[0] + a[2] <= b[0]
                    || b[0] + b[2] <= a[0]
                    || a[1] + a[3] <= b[1]
                    || b[1] + b[3] <= a[1],
                "{a:?} overlaps {b:?}"
            );
        }
    }
    u.action(Act::Season);
    u.render(&Brush(mem), 936, 555);
    assert!(u.hub.ctx.popup.is_some());
    u.popup_input(WM_KEYDOWN, 40, (0, 0));
    u.popup_input(WM_KEYDOWN, 27, (0, 0));
    assert_eq!(u.hub.season, 1);
    assert!(u.hub.ctx.popup.is_none());
    u.action(Act::Season);
    u.render(&Brush(mem), 936, 555);
    let second = u.popup_row(1).unwrap();
    u.popup_input(
        WM_LBUTTONUP,
        0,
        (second[0] + second[2] / 2, second[1] + second[3] / 2),
    );
    assert_eq!(u.hub.season, 2);
    u.render(&Brush(mem), 936, 555);
    assert!(u
        .hits
        .iter()
        .any(|(_, a)| matches!(a,Act::Info(v) if v["Name"]=="Return")));
    if std::env::var_os("LUMA_BENCH").is_some() {
        let original = u.hub.data.take();
        let ep = json!({"Type":"Episode","Id":"episode1","Name":"Return","Overview":"A sample episode description. ".repeat(8),"MediaStreams":[{"Type":"Video","Width":1920},{"Type":"Audio","Language":"eng"}],"ParentIndexNumber":2,"IndexNumber":1});
        u.hub.data = json!({"episodes":vec![ep;500],"similar":[]});
        u.render(&Brush(mem), 1440, 800);
        GdiFlush();
        let mut samples = Vec::new();
        for _ in 0..36 {
            let t = std::time::Instant::now();
            u.render(&Brush(mem), 1440, 800);
            GdiFlush();
            samples.push(t.elapsed().as_micros());
        }
        samples.sort();
        eprintln!(
            "Series 500 episodes 1440x800 render microseconds median {} p95 {}",
            samples[18], samples[34]
        );
        u.hub.data = original;
    }
    let original = u.hub.data.clone();
    u.hub.data["episodes"] = Value::Array((0..=30).map(|n|json!({
        "Id":format!("ep{n}"),"Name":"Test episode","Type":"Episode","ParentIndexNumber":n,"IndexNumber":1
    })).collect());
    u.action(Act::Season);
    u.render(&Brush(mem), 936, 555);
    u.popup_input(WM_MOUSEWHEEL, (-120i16 as u16 as usize) << 16, (0, 0));
    u.render(&Brush(mem), 936, 555);
    u.popup_input(WM_KEYDOWN, 13, (0, 0));
    assert_eq!(u.hub.season, 3);
    u.action(Act::Season);
    u.render(&Brush(mem), 936, 555);
    if std::env::var_os("LUMA_PREVIEW").is_some() {
        dump(mem, 936, 555, "seasons");
        u.render(&Brush(mem), 1920, 1080);
        dump(mem, 1920, 1080, "seasons");
    }
    u.popup_input(WM_KEYDOWN, 35, (0, 0));
    u.render(&Brush(mem), 936, 555);
    u.popup_input(WM_KEYDOWN, 13, (0, 0));
    assert_eq!(u.hub.season, 30);
    u.action(Act::Season);
    u.popup_input(WM_LBUTTONUP, 0, (1, 1));
    assert!(u.hub.ctx.popup.is_none());
    assert_eq!(u.hub.season, 30);
    u.hub.data = original;
    u.hub.season = 2;
    u.action(Act::SaveTitle);
    assert_eq!(u.hub.saved(u.api.as_ref().unwrap()).len(), 1);
    u.action(Act::SaveTitle);
    assert!(u.hub.saved(u.api.as_ref().unwrap()).is_empty());
    u.hub.pending = Some((
        json!({"Id":"episode0","Name":"Pilot"}),
        std::time::Instant::now(),
    ));
    u.render(&Brush(mem), 936, 555);
    assert!(u.hits.iter().any(|(_, a)| matches!(a, Act::CancelNext)));
    u.hub.pending = None;
    u.action(Act::Back);
    u.action(Act::Open(item));
    u.hub.fx.notice = None;
    u.hub.fx.transition = None;
    if std::env::var_os("LUMA_PREVIEW").is_some() {
        u.render(&Brush(mem), 936, 555);
        dump(mem, 936, 555, "detail");
    }
    u.render(&Brush(mem), 3440, 1440);
    assert!(u.hits.iter().any(|(_, a)| matches!(a, Act::Play(0))));
    assert!(u.spotlight.is_none() && !u.preview.selected());
    assert!(!u.hits.iter().any(|(_, a)| matches!(a, Act::Trailer)));
    u.action(Act::Info(json!({"Type":"Episode","Id":"e15","Name":"Signal","SeriesId":"sample","SeriesName":"Example","ParentIndexNumber":8,"IndexNumber":15})));
    u.hub.fx.transition = None;
    for (width, height) in [(880, 500), (936, 555), (1180, 774), (3440, 1440)] {
        u.render(&Brush(mem), width, height);
        let season = u
            .hits
            .iter()
            .find(|(_, a)| matches!(a, Act::ViewSeason))
            .unwrap()
            .0;
        assert!(season[0] + season[2] <= width && season[1] + season[3] <= height);
        if std::env::var_os("LUMA_PREVIEW").is_some() {
            dump(mem, width, height, "episode-refined");
        }
    }
    u.action(Act::ViewSeason);
    assert_eq!(u.hub.season, 8);
    let mut eps = vec![json!({"Id":"old","ParentIndexNumber":1})];
    eps.extend((1..=20).map(|n|json!({"Type":"Episode","Id":format!("e{n}"),"Name":"Signal","IndexNumber":n,"ParentIndexNumber":8})));
    u.hub.data["episodes"] = json!(eps);
    u.render(&Brush(mem), 1180, 774);
    assert!(u
        .hits
        .iter()
        .any(|(_, a)| matches!(a,Act::Info(v) if v["Id"]=="e15")));
    assert!(!u
        .hits
        .iter()
        .any(|(_, a)| matches!(a,Act::Info(v) if v["Id"]=="old")));
    u.action(Act::Back);
    assert_eq!(u.detail.as_ref().unwrap()["Id"], "e15");
    SelectObject(mem, old);
    DeleteObject(bitmap);
    DeleteDC(mem);
    ReleaseDC(h, dc);
}

/// Decoded artwork that differs from the placeholder sky.
unsafe fn sample_art() -> Image {
    let (w, h) = (64u32, 36u32);
    let mut bmp = b"BM".to_vec();
    for n in [
        54 + w * h * 4,
        0,
        54,
        40,
        w,
        h,
        1 | 32 << 16,
        0,
        0,
        0,
        0,
        0,
        0,
    ] {
        bmp.extend(n.to_le_bytes());
    }
    for i in 0..w * h {
        bmp.extend((0xff000000 | (i % w * 4) << 16 | (i / w * 7) << 8 | 0x60).to_le_bytes());
    }
    Image::decode(bmp, false).unwrap()
}
unsafe fn pixels(mem: HDC, width: i32, height: i32) -> Vec<u32> {
    let mut copy = window::Surface::new(mem);
    assert!(copy.reserve_pixels(mem, width, height));
    scale::in_pixels(mem, || {
        BitBlt(copy.dc, 0, 0, width, height, mem, 0, 0, SRCCOPY)
    });
    GdiFlush();
    (0..height)
        .flat_map(|y| copy.row(y, width).to_vec())
        .map(|p| p & 0xffffff)
        .collect()
}
unsafe fn artwork_slots_follow_the_page(u: &mut Ui) {
    use std::sync::atomic::Ordering;
    const AT: Box4 = [0, 0, 64, 36];
    let saved = std::mem::take(&mut u.art);
    u.art_jobs.clear();
    u.art_retry.clear();
    u.art_fades.clear();
    // Five downloads from the page being left, none of which ever reply.
    let mut left = vec![];
    for id in 0..5 {
        let (key, cancel) = (format!("/left{id}"), std::sync::Arc::default());
        left.push((key.clone(), std::sync::Arc::clone(&cancel)));
        u.art.insert(key.clone(), None);
        u.art_jobs.insert(key, ArtJob { id, cancel });
    }
    u.art_serial = 5;
    // Still on screen: new artwork waits its turn.
    for (key, _) in &left {
        u.request_art(key.clone(), AT, false);
    }
    u.request_art("/next0".into(), AT, false);
    u.start_art();
    assert!(!u.art_jobs.contains_key("/next0"));
    assert!(left.iter().all(|(_, c)| !c.load(Ordering::Acquire)));
    // Page changed: the first five drawn start at once, the sixth waits.
    for n in 0..6 {
        u.request_art(format!("/next{n}"), AT, false);
    }
    u.start_art();
    assert_eq!(u.art_jobs.len(), 5);
    assert!((0..5).all(|n| u.art_jobs.contains_key(&format!("/next{n}"))));
    assert!(left.iter().all(|(_, c)| c.load(Ordering::Acquire)));
    assert!(left.iter().all(|(key, _)| !u.art.contains_key(key)));
    // A late reply from the old page is dropped and frees nobody's slot.
    u.tx.send(Msg::Art(0, left[0].0.clone(), Some(sample_art())))
        .unwrap();
    u.poll();
    assert!(!u.art.contains_key(&left[0].0));
    // Leaving the library entirely frees every slot.
    u.begin_load();
    assert!(u.art_jobs.is_empty() && u.art.is_empty());
    u.load_cancel = None;
    u.busy = false;
    // A long browse settles at the limit instead of growing.
    let browse = |u: &mut Ui, from: u64, n: u64| {
        for id in from..from + n {
            let (key, cancel) = (format!("/browse{id}"), Default::default());
            u.art_jobs.insert(key.clone(), ArtJob { id, cancel });
            u.tx.send(Msg::Art(id, key, Some(sample_art()))).unwrap();
        }
        u.poll();
    };
    browse(u, 1000, 300);
    thread::sleep(std::time::Duration::from_millis(450));
    browse(u, 2000, 1);
    assert!(u.art.len() <= 112, "{} images kept", u.art.len());
    assert!(u.art.contains_key("/browse2000"));
    u.art = saved;
    u.art_fades.clear();
    u.art_retry.clear();
}
/// Scaling in the loader must give the same picture as scaling while painting.
unsafe fn prepared_artwork_matches_first_paint(mem: HDC) {
    for resume in [false, true] {
        for (w, h) in [(240, 135), (1472, 480)] {
            let (lazy, ready) = (sample_art(), sample_art());
            ready.prepare((w, h, resume));
            let bytes = ready.pixel_bytes();
            Brush(mem).panel([0, 0, w, h], 0xff00ff, 0);
            lazy.show_card(mem, [0, 0, w, h], resume);
            let expected = pixels(mem, w, h);
            Brush(mem).panel([0, 0, w, h], 0xff00ff, 0);
            ready.show_card(mem, [0, 0, w, h], resume);
            assert_eq!(ready.pixel_bytes(), bytes, "painting must reuse it");
            assert!(pixels(mem, w, h) == expected, "{w}x{h} resume {resume}");
        }
    }
}
/// Each step renders over the previous step's cached backdrop, then from
/// scratch. Any input missing from the cache key shows up as stale pixels.
unsafe fn title_backdrop_follows_every_input(u: &mut Ui, mem: HDC) {
    const ART: &str = "/Items/demo/Images/Backdrop/0?maxWidth=1920&quality=90&tag=art";
    unsafe fn step(u: &mut Ui, mem: HDC, w: i32, h: i32, what: &str) -> Vec<u32> {
        u.render(&Brush(mem), w, h);
        let carried = pixels(mem, w, h);
        u.render(&Brush(mem), w, h);
        assert!(pixels(mem, w, h) == carried, "cached frame differs: {what}");
        u.title_backdrop = None;
        u.render(&Brush(mem), w, h);
        assert!(pixels(mem, w, h) == carried, "stale backdrop: {what}");
        carried
    }
    let config = u.hub.config.clone();
    u.hub.fx.transition = None;
    u.hub.fx.notice = None;
    for look in 0..5 {
        u.hub.config["theme"] = json!(look);
        for opaque in [false, true] {
            u.hub.config["opaque"] = json!(opaque);
            style::apply(&u.hub.config);
            step(u, mem, 936, 555, &format!("theme {look} opaque {opaque}"));
        }
    }
    u.hub.config = config;
    style::apply(&u.hub.config);
    step(u, mem, 1440, 800, "restored theme");
    // Unchanged frames reuse the surface: a marked pixel stays on screen.
    u.title_backdrop.as_mut().unwrap().surface.row(400, 1440)[1439] = 0xff00ff;
    u.render(&Brush(mem), 1440, 800);
    assert_eq!(pixels(mem, 1440, 800)[400 * 1440 + 1439], 0xff00ff);
    u.title_backdrop = None;
    // Artwork that is absent, then pending, then arrives with a fade.
    let original = u.art.remove(ART).unwrap();
    u.art_retry.insert(
        ART.into(),
        std::time::Instant::now() + std::time::Duration::from_secs(60),
    );
    let absent = step(u, mem, 1440, 800, "absent artwork");
    u.render(&Brush(mem), 1440, 800);
    assert!(u.art_retry_visible.is_some(), "cached frame must still ask");
    u.art_retry.remove(ART);
    u.art.insert(ART.into(), Some(sample_art()));
    u.art_fades.insert(ART.into(), std::time::Instant::now());
    u.render(&Brush(mem), 1440, 800);
    u.art_fades.clear();
    let arrived = step(u, mem, 1440, 800, "late artwork");
    assert!(arrived != absent, "late artwork must refresh the backdrop");
    // A drag step draws a rough stretch that must not outlive the drag.
    RESIZING.set(true);
    u.render(&Brush(mem), 1440, 800);
    RESIZING.set(false);
    assert!(step(u, mem, 1440, 800, "after resizing") == arrived);
    u.art.insert(ART.into(), original);
}
/// Draw the page with Direct2D and with the processor. Click targets must be
/// the same, and the pictures may differ only as far as edge smoothing does.
unsafe fn both_paths(u: &mut Ui, mem: HDC, w: i32, h: i32, name: &str) {
    assert!(u.native_page(), "{name} must be drawn by Direct2D");
    // `w` by `h` units; the pictures are in pixels.
    let (pw, ph) = (scale::px(w), scale::px(h));
    scale::prepare(mem);
    u.render(&Brush(mem), w, h);
    let hits: Vec<_> = u.hits.iter().map(|(r, _)| *r).collect();
    let expected = pixels(mem, pw, ph);
    let mut canvas = window::Surface::new(mem);
    assert!(canvas.reserve_pixels(mem, pw, ph));
    let mut target = native::NativeRenderer::to_memory(canvas.dc, (pw, ph)).unwrap();
    let scene = native::record_compatible(w, h, || u.render(&Brush::native(), w, h));
    assert!(scene.balanced());
    assert_eq!(hits, u.hits.iter().map(|(r, _)| *r).collect::<Vec<_>>());
    assert!(target.draw(&scene, (pw, ph)), "{name} {w}x{h}");
    let drawn = pixels(canvas.dc, pw, ph);
    let gap = |a: u32, b: u32| {
        (0..3)
            .map(|i| (a >> (8 * i) & 255).abs_diff(b >> (8 * i) & 255))
            .max()
            .unwrap()
    };
    let gaps: Vec<u32> = expected
        .iter()
        .zip(&drawn)
        .map(|(a, b)| gap(*a, *b))
        .collect();
    let mean = gaps.iter().sum::<u32>() as f64 / gaps.len() as f64;
    let far = gaps.iter().filter(|g| **g > 24).count() as f64 * 100. / gaps.len() as f64;
    // Where each line of text landed, as the shift that fits it best.
    let mut shifts = std::collections::BTreeMap::new();
    for cmd in &scene.commands {
        let fynvi_core::scene::Command::Text { rect, .. } = cmd else {
            continue;
        };
        let [x, y, a, b] = rect.map(scale::px);
        if x < 3 || y < scale::px(80) || x + a + 3 > pw || y + b + 3 > ph {
            continue;
        }
        let fit = |dx: i32, dy: i32| -> u32 {
            (y..y + b)
                .flat_map(|j| (x..x + a).map(move |i| (i, j)))
                .map(|(i, j)| {
                    gap(
                        expected[(j * pw + i) as usize],
                        drawn[((j + dy) * pw + i + dx) as usize],
                    )
                })
                .sum()
        };
        let best = (-2..=2)
            .flat_map(|dy| (-2..=2).map(move |dx| (dx, dy)))
            .min_by_key(|&(dx, dy)| (fit(dx, dy), dx.abs() + dy.abs()))
            .unwrap();
        *shifts.entry(best).or_insert(0) += 1;
    }
    eprintln!(
        "{name} {pw}x{ph}: mean difference {mean:.3} of 255, {far:.3}% above 24, text shifts {shifts:?}"
    );
    if std::env::var_os("LUMA_PREVIEW").is_some() {
        dump(mem, pw, ph, &format!("{name}-processor-"));
        dump(canvas.dc, pw, ph, &format!("{name}-direct2d-"));
    }
    // Wine lacks Segoe UI and blends transparent gradients wrongly.
    if std::env::var_os("WINEPREFIX").is_none() {
        assert!(mean < 3. && far < 3., "{name} {w}x{h} looks different");
        assert!(
            shifts.keys().all(|(dx, dy)| *dy == 0
                // Scaled letter widths round differently, a pixel in ten letters.
                && (dx.abs() < 2 || scale::factor() != 1.)),
            "{name} {w}x{h} moved text"
        );
    }
    if std::env::var_os("LUMA_BENCH").is_some() {
        let time = |draw: &mut dyn FnMut()| {
            let mut samples: Vec<_> = (0..36)
                .map(|_| {
                    let t = std::time::Instant::now();
                    draw();
                    t.elapsed().as_micros()
                })
                .collect();
            samples.sort();
            (samples[18], samples[34])
        };
        let processor = time(&mut || {
            u.render(&Brush(mem), w, h);
            GdiFlush();
        });
        let record = time(&mut || {
            native::record_compatible(w, h, || u.render(&Brush::native(), w, h));
        });
        let whole = time(&mut || {
            let scene = native::record_compatible(w, h, || u.render(&Brush::native(), w, h));
            assert!(target.draw(&scene, (pw, ph)));
        });
        eprintln!("Times {name} {w}x{h}, microseconds (median, p95): processor {processor:?}, recording alone {record:?}, recording and software Direct2D {whole:?}");
    }
    // Losing the device's pictures must be reported, not shown as gaps.
    drop(target);
    let mut target = native::NativeRenderer::to_memory(canvas.dc, (pw, ph)).unwrap();
    assert!(
        !target.draw(&scene, (pw, ph)),
        "{name}: missing artwork was accepted"
    );
}
unsafe fn browsing_matches_processor_path(u: &mut Ui, mem: HDC) {
    let (data, tab) = (u.hub.data.take(), u.hub.tab);
    let named = |kind: &str| -> Vec<_> {
        (0..40)
            .map(|n| {
                json!({"Id": format!("{kind}{n}"), "Name": format!("{kind} number {n}"),
                "Type": kind, "ParentIndexNumber": 1, "IndexNumber": n + 1, "Role": "Keeper",
                "RunTimeTicks": 25200000000i64, "UserData": {"Played": n == 0},
                "Overview": "The sisters cross the sound before the weather turns."})
            })
            .collect()
    };
    u.hub.data = json!({"episodes": named("Episode"), "similar": []});
    u.hub.season = 1;
    u.detail.as_mut().unwrap()["People"] = json!(named("Person"));
    u.art.insert(
        "/Items/Person0/Images/Primary?maxWidth=400&quality=88".into(),
        Some(sample_art()),
    );
    for (w, h) in [(936, 555), (1440, 800), (2560, 1440)] {
        for (tab, name) in [(0, "title-episodes"), (1, "title-cast")] {
            u.hub.tab = tab;
            both_paths(u, mem, w, h, name);
        }
    }
    (u.hub.data, u.hub.tab) = (data, tab);
    u.detail.as_mut().unwrap()["People"].take();
    let (detail, scroll, mouse) = (u.detail.take(), u.scroll, u.mouse);
    let (sections, limit) = (std::mem::take(&mut u.sections), u.limit);
    let items: Vec<_> = (0..60)
        .map(|n| {
            let id = format!("grid{n}");
            // One title keeps its placeholder.
            if n != 1 {
                u.art.insert(
                    format!("/Items/{id}/Images/Primary?maxWidth=400&quality=88"),
                    Some(sample_art()),
                );
            }
            json!({
                "Id": id, "Name": format!("Meridian Signal {n}"), "ProductionYear": 2001 + n,
                "Type": if n % 3 == 0 { "Series" } else { "Movie" }, "CommunityRating": 7.5,
                "Overview": "When the tide uncovers a long-lost research station, two sisters return.",
                "RunTimeTicks": 66600000000i64, "MediaStreams": [{"Type":"Video","Width":3840}],
                "UserData": {"Played": n == 4, "UnplayedItemCount": n * 9,
                    "PlaybackPositionTicks": if n == 5 { 30000000000i64 } else { 0 }},
            })
        })
        .collect();
    u.art_retry.insert(
        "/Items/grid1/Images/Primary?maxWidth=400&quality=88".into(),
        std::time::Instant::now() + std::time::Duration::from_secs(60),
    );
    u.sections.push(("Movies".into(), items));
    u.stack
        .push((Page::Browse("Movies".into(), String::new(), 0), 0));
    let config = u.hub.config.clone();
    u.scroll = 0;
    u.target = 0;
    for look in 0..5 {
        u.hub.config["theme"] = json!(look);
        u.hub.config["opaque"] = json!(look == 2);
        style::apply(&u.hub.config);
        both_paths(u, mem, 1440, 800, &format!("library-theme{look}"));
    }
    u.hub.config = config.clone();
    style::apply(&u.hub.config);
    both_paths(u, mem, 2560, 1440, "library");
    u.scroll = 333;
    u.target = 333;
    u.mouse = (300, 400);
    both_paths(u, mem, 1440, 800, "library-hover");
    for view in ["List", "Large"] {
        u.hub.config["library"]["Movies"]["view"] = json!(view);
        both_paths(u, mem, 1440, 800, &format!("library-{view}"));
    }
    // The same page at 125% and 150% has the same targets on more pixels.
    u.hub.config = config.clone();
    for dpi in [120, 144] {
        scale::set(dpi);
        both_paths(u, mem, 1180, 774, &format!("library-dpi{dpi}"));
    }
    scale::set(96);
    scale::prepare(mem);
    // The search field and menus stay with the processor.
    u.quick = true;
    assert!(!u.native_page());
    u.quick = false;
    SetWindowTextW(u.edits[3], w("tide").as_ptr());
    assert!(!u.native_page());
    SetWindowTextW(u.edits[3], w("").as_ptr());
    u.hub.config = config;
    u.stack.pop();
    u.art.retain(|k, _| !k.contains("/grid"));
    u.art_retry.clear();
    (u.detail, u.scroll, u.target, u.mouse) = (detail, scroll, scroll, mouse);
    (u.sections, u.limit) = (sections, limit);
}
pub(crate) unsafe fn dump(mem: HDC, width: i32, height: i32, name: &str) {
    let mut info = BITMAPINFO::default();
    let h = &mut info.bmiHeader;
    h.biSize = 40;
    h.biWidth = width;
    h.biHeight = -height;
    h.biPlanes = 1;
    h.biBitCount = 32;
    let mut bits = null_mut();
    let bm = CreateDIBSection(mem, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    let dc = CreateCompatibleDC(mem);
    let old = SelectObject(dc, bm);
    scale::in_pixels(mem, || BitBlt(dc, 0, 0, width, height, mem, 0, 0, SRCCOPY));
    GdiFlush();
    let mut buf = b"BM".to_vec();
    buf.extend((54 + width * height * 4).to_le_bytes());
    buf.extend(0u32.to_le_bytes());
    buf.extend(54u32.to_le_bytes());
    buf.extend(std::slice::from_raw_parts(
        &info as *const _ as *const u8,
        40,
    ));
    buf.extend(std::slice::from_raw_parts(
        bits as *const u8,
        (width * height * 4) as usize,
    ));
    std::fs::write(format!("target/{name}{width}.bmp"), buf).unwrap();
    SelectObject(dc, old);
    DeleteObject(bm);
    DeleteDC(dc);
}
