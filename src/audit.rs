// Temporary: renders real screens for the interface audit. Never merged.
use super::*;
fn art(name: &str) -> Option<Image> {
    let b = std::fs::read(format!("src/audit_art/{name}.jpg")).unwrap();
    unsafe { Image::decode(b, false) }
}
const NAMES: [&str; 12] = [
    "Saltglass",
    "The Juniper Letters",
    "Ember Coast",
    "Violet Hour",
    "A Field of Brass",
    "Iron Weather",
    "Whiteout",
    "Blue Meridian",
    "The Long and Winding Road to Somewhere Quieter",
    "Low Tide",
    "Cinder",
    "Nightjar",
];
fn item(i: usize, kind: &str) -> Value {
    json!({"Id":format!("{kind}{i}"),"Type":kind,"Name":NAMES[i % 12],"OfficialRating":"GB-12","Genres":["Drama","Mystery"],
    "CommunityRating":8.2-i as f64*0.3,"CriticRating":93,"ChildCount":3,
    "MediaStreams":[{"Type":"Video","Width":3840,"VideoRange":"HDR"},{"Type":"Audio","Channels":6}],
    "RunTimeTicks":66600000000i64,"BackdropImageTags":["art"],"ProductionYear":2026-i,
    "UserData":{"UnplayedItemCount":if kind=="Series"{i*7}else{0},"Played":i==3,"PlaybackPositionTicks":if kind=="Movie"&&i==5{20000000000i64}else{0}},
    "People":({["Ada Quill","Tomas Reyes-Hartmann","Ines Okafor","Joss Vale","Mina Sorley","Petra Lund"].iter().enumerate().map(|(n,s)|json!({"Id":format!("per{n}"),"Name":s,"Role":"Lead role"})).collect::<Vec<_>>()}),
    "Overview":"When the tide uncovers a long-lost research station, two sisters return to the island where they grew up. Inside, they find a logbook that could explain why their father disappeared twenty years ago."})
}
unsafe fn load(u: &mut Ui, v: &Value, i: usize) {
    for (kind, q) in [
        ("Primary", "maxWidth=400&quality=88"),
        ("Primary", "maxWidth=720&quality=88"),
        ("Primary", "maxWidth=1280&quality=90"),
    ] {
        let wide = q.contains("720") || q.contains("1280");
        u.art.insert(
            hub::image_path(v, kind, q),
            art(&format!("{}{}", if wide { "b" } else { "p" }, i % 8)),
        );
    }
    for q in [
        "maxWidth=240&quality=85",
        "maxWidth=900&quality=88",
        "maxWidth=1920&quality=90",
        "maxWidth=3840&quality=90",
    ] {
        u.art.insert(
            hub::image_path(v, "Backdrop/0", q),
            art(&format!("b{}", i % 8)),
        );
    }
}
struct Cam {
    mem: HDC,
}
impl Cam {
    unsafe fn snap(&self, u: &mut Ui, w: i32, h: i32, name: &str) {
        scale::prepare(self.mem);
        u.render(&Brush(self.mem), w, h);
        u.draw_focus(&Brush(self.mem), w, h);
        GdiFlush();
        let (w, h) = (scale::px(w), scale::px(h));
        check::dump(self.mem, w, h, &format!("audit-{name}-"));
    }
}
unsafe fn find(u: &Ui, f: impl Fn(&Act) -> bool) -> Box4 {
    u.hits.iter().find(|(_, a)| f(a)).expect("hit").0
}
pub unsafe fn shots(h: HWND, u: &mut Ui) {
    if let Ok(dpi) = std::env::var("FYNVI_DPI") {
        scale::set(dpi.parse().unwrap());
    }
    let dc = GetDC(h);
    let mem = CreateCompatibleDC(dc);
    let bm = CreateCompatibleBitmap(dc, 3840, 2160);
    SelectObject(mem, bm);
    let c = Cam { mem };
    u.hub.fx = Default::default();
    u.prefs = [true, true, true, true, false];
    // Sign-in, empty then failing.
    let fields = |u: &Ui| {
        for e in &u.edits[..3] {
            let (mut r, mut p) = (RECT::default(), POINT::default());
            GetWindowRect(*e, &mut r);
            p.x = r.left;
            p.y = r.top;
            ScreenToClient(h, &mut p);
            let s = SaveDC(mem);
            SetViewportOrgEx(mem, p.x, p.y, null_mut());
            IntersectClipRect(mem, 0, 0, r.right - r.left, r.bottom - r.top);
            SendMessageW(*e, 0x0317, mem as usize, 0x0c);
            RestoreDC(mem, s);
        }
    };
    u.render(&Brush(mem), 1180, 774);
    fields(u);
    check::dump(mem, 1180, 774, "audit-signin-");
    u.status = fynvi_core::net::transport_error(12175);
    u.render(&Brush(mem), 1180, 774);
    fields(u);
    check::dump(mem, 1180, 774, "audit-signin-error-");
    u.status.clear();

    u.api = Some(Api::default());
    u.hub.config["onboarded"] = json!(true);
    u.stack.push((Page::Home, 0));
    let movies: Vec<_> = (0..12).map(|i| item(i, "Movie")).collect();
    let series: Vec<_> = (0..12).map(|i| item(i + 1, "Series")).collect();
    for (i, v) in movies.iter().enumerate() {
        load(u, v, i)
    }
    for (i, v) in series.iter().enumerate() {
        load(u, v, i + 3)
    }
    let mut eps = vec![];
    for i in 0..8usize {
        let e = json!({"Id":format!("ep{i}"),"Name":({["An Echo in the Static","Between the Lines","The Signal Room","Undertow","Glass Harbour","North by Night","Second Light","Last Ferry"][i]}),
            "SeriesName":NAMES[i+1],"Type":"Episode","ParentIndexNumber":1+i/6,"IndexNumber":i%6+1,"RunTimeTicks":25200000000i64,"CommunityRating":8.1,
            "Overview":"A storm cuts the island off and the crew must decide who stays behind.",
            "UserData":{"Played":i<2,"PlaybackPositionTicks":if i==2{12600000000i64}else{0}}});
        u.art.insert(
            format!("/Items/ep{i}/Images/Primary?maxWidth=720&quality=88"),
            art(&format!("b{}", (i + 2) % 8)),
        );
        eps.push(e);
    }
    for i in 0..6 {
        u.art.insert(
            format!("/Items/per{i}/Images/Primary?maxWidth=400&quality=88"),
            art(&format!("p{i}")),
        );
    }
    let mut resume = eps[2..5].to_vec();
    for (i, v) in resume.iter_mut().enumerate() {
        v["UserData"]["PlaybackPositionTicks"] = json!(21600000000i64 - i as i64 * 7000000000)
    }
    u.sections = vec![
        ("Continue watching".into(), resume),
        ("Recently added".into(), movies.clone()),
        ("Recently added series".into(), series.clone()),
    ];

    c.snap(u, 1440, 800, "home");
    c.snap(u, 952, 598, "home-min");
    u.status = "Jellyfin could not save the change. Connection lost.".into();
    c.snap(u, 952, 598, "home-status");
    u.status.clear();
    c.snap(u, 1920, 1080, "home");
    if scale::factor() == 1. {
        c.snap(u, 3840, 2160, "home-4k");
    }
    // White artwork in the spotlight (title 7 of the strip).
    u.feature = 6;
    c.snap(u, 1440, 800, "home-white");
    u.feature = 0;
    for i in [0usize, 2, 3, 4] {
        u.hub.config["theme"] = json!(i);
        u.hub.config["colour"] = json!([5, 0, 3, 2, 4][i]);
        style::apply(&u.hub.config);
        u.hero_cache = None;
        c.snap(u, 1440, 800, &format!("home-theme{i}"));
    }
    u.hub.config["theme"] = json!(1);
    u.hub.config["colour"] = json!(0);
    u.hub.config["opaque"] = json!(true);
    style::apply(&u.hub.config);
    u.hero_cache = None;
    c.snap(u, 1440, 800, "home-opaque");
    u.hub.config["opaque"] = json!(false);
    style::apply(&u.hub.config);
    u.hero_cache = None;
    // Keyboard focus on typical targets.
    u.render(&Brush(mem), 1440, 800);
    for (n, r) in [
        ("play", find(u, |a| matches!(a, Act::Now(_)))),
        (
            "card",
            find(
                u,
                |a| matches!(a, Act::Open(v) if txt(v, "Type") == "Episode"),
            ),
        ),
        ("nav", find(u, |a| matches!(a, Act::Go(Page::Browse(..))))),
    ] {
        u.key_focus = Some(r);
        c.snap(u, 1440, 800, &format!("focus-{n}"));
    }
    u.key_focus = None;
    // Tab order, in the order the app computes it.
    u.render(&Brush(mem), 1440, 800);
    for r in u.focus_order(1440, 800) {
        let act = &u.hits.iter().rev().find(|(x, _)| *x == r).unwrap().1;
        let n = match act {
            Act::Go(Page::Home) => "Home".into(),
            Act::Go(Page::Browse(n, ..)) => n.clone(),
            Act::Open(v) => format!("open {}", txt(v, "Name")),
            Act::Now(v) => format!("play {}", txt(v, "Name")),
            Act::Menu(v) => format!("menu {}", txt(v, "Name")),
            Act::Info(v) => format!("info {}", txt(v, "Name")),
            Act::Spotlight(i) => format!("spotlight {i}"),
            Act::Settings => "Settings".into(),
            Act::Focus => "Search box".into(),
            Act::Search => "Search go".into(),
            Act::Explore => "Explore".into(),
            Act::ActivityPopover => "Activity".into(),
            Act::Trailer => "Preview".into(),
            Act::Shift(..) => "row arrow".into(),
            _ => "other".into(),
        };
        eprintln!("TAB {r:?} {n}");
    }
    u.scroll = 420;
    u.target = 420;
    c.snap(u, 1440, 800, "home-scrolled");
    let card = u
        .hits
        .iter()
        .filter(|(r, a)| matches!(a, Act::Open(v) if txt(v, "Type") == "Movie") && r[1] > 90)
        .nth(1)
        .expect("card")
        .0;
    u.mouse = (card[0] + 40, card[1] + 60);
    c.snap(u, 1440, 800, "home-hover");
    u.mouse = (-1, -1);
    u.scroll = 0;
    u.target = 0;
    let more = find(u, |a| matches!(a, Act::Settings));
    let _ = more;
    u.render(&Brush(mem), 1440, 800);
    let (r, a) = u
        .hits
        .iter()
        .find(|(_, a)| matches!(a, Act::Menu(_)))
        .unwrap()
        .clone();
    u.mouse = (r[0] + 10, r[1] + 10);
    u.action(a);
    c.snap(u, 1440, 800, "item-menu");
    u.hub.ctx.popup = None;
    u.mouse = (1000, 60);
    u.action(Act::Explore);
    c.snap(u, 1440, 800, "explore");
    u.hub.ctx.popup = None;
    u.mouse = (-1, -1);
    u.action(Act::QuickPalette);
    c.snap(u, 1440, 800, "palette");
    SetWindowTextW(u.edits[3], w("se").as_ptr());
    c.snap(u, 1440, 800, "palette-typed");
    u.action(Act::Back);
    // Libraries.
    let home = std::mem::take(&mut u.sections);
    u.stack
        .push((Page::Browse("Movies".into(), String::new(), 0), 0));
    u.sections = vec![("Movies".into(), movies.clone())];
    c.snap(u, 1440, 800, "movies");
    u.key_focus = Some(find(
        u,
        |a| matches!(a, Act::Open(v) if txt(v,"Id") == "Movie2"),
    ));
    c.snap(u, 1440, 800, "movies-focus");
    u.focus_menu();
    c.snap(u, 1440, 800, "movies-menukey");
    u.hub.ctx.popup = None;
    u.key_focus = Some(find(u, |a| matches!(a, Act::ActivityPopover)));
    c.snap(u, 1440, 800, "movies-tip");
    u.key_focus = None;
    u.action(Act::Pick("filters"));
    c.snap(u, 1440, 800, "movies-filter");
    u.hub.ctx.popup = None;
    u.hub.config["library"]["Movies"]["view"] = json!("List");
    c.snap(u, 1440, 800, "movies-list");
    u.hub.config["library"] = json!({});
    u.sections = vec![];
    u.status = "No titles found.".into();
    c.snap(u, 1440, 800, "empty");
    u.status = fynvi_core::net::transport_error(12175);
    c.snap(u, 1440, 800, "load-error");
    u.hub.config["library"] = json!({"Movies":{"genre":"Comedy","year":"1999","view":"List"}});
    u.status = "No titles found.".into();
    c.snap(u, 1440, 800, "empty-filtered");
    u.hub.config["library"] = json!({});
    u.status.clear();
    u.busy = true;
    u.status = "Loading from Jellyfin…".into();
    c.snap(u, 1440, 800, "loading");
    u.busy = false;
    u.status.clear();
    // Titles.
    for i in [0usize, 4, 6] {
        u.action(Act::Info(movies[i].clone()));
        u.hub.fx = Default::default();
        u.hub.data = json!({"item":movies[i],"similar":movies[1..11].to_vec()});
        c.snap(u, 1440, 800, &format!("movie{i}"));
        eprintln!(
            "ACCENT movie{i} glows {:?}",
            u.hub
                .fx
                .glows
                .values()
                .map(|c| format!("{c:06x}"))
                .collect::<Vec<_>>()
        );
    }
    u.status = "Playback failed. Check server permissions and file compatibility.".into();
    c.snap(u, 1440, 800, "movie-error");
    u.play_failed = true;
    c.snap(u, 952, 598, "movie-error-min");
    u.status.clear();
    u.hub.tab = 1;
    c.snap(u, 1440, 800, "movie-cast");
    u.action(Act::Bio);
    c.snap(u, 1440, 800, "sheet");
    u.hub.ctx.popup = None;
    u.action(Act::Info(series[1].clone()));
    u.hub.fx = Default::default();
    u.hub.data = json!({"item":series[1],"episodes":eps,"similar":series[1..11].to_vec()});
    c.snap(u, 1440, 800, "series");
    c.snap(u, 952, 598, "series-min");
    c.snap(u, 1920, 1080, "series");
    u.detail = None;
    u.hub.history.clear();
    u.hub.data = Value::Null;
    // Settings.
    u.stack.truncate(1);
    u.sections = home;
    u.action(Act::Settings);
    u.hub.fx = Default::default();
    for (cat, name, _) in settings::Category::ALL {
        u.settings_state.select(cat);
        c.snap(
            u,
            1440,
            800,
            &format!("settings-{}", name.split(' ').next().unwrap()),
        );
    }
    u.settings_state.select(settings::Category::Appearance);
    u.render(&Brush(mem), 1440, 800);
    u.key_focus = Some(find(u, |a| matches!(a, Act::Toggle(1))));
    c.snap(u, 1440, 800, "settings-focus");
    u.action(Act::SubtitleLanguage);
    u.settings_state.select(settings::Category::Playback);
    u.render(&Brush(mem), 1440, 800);
    u.action(Act::SubtitleLanguage);
    c.snap(u, 1440, 800, "settings-menu");
    u.hub.ctx.popup = None;
    u.key_focus = None;
    u.action(Act::Back);
    u.hub.fx = Default::default();
    u.activity.open = true;
    u.activity.snapshot = Some(activity::Snapshot {
        admin: true,
        streams: vec![activity::Stream {
            user: "Demo viewer".into(),
            title: "Ember Coast  /  S02 E01   Undertow".into(),
            device: "Fynvi / Desktop".into(),
            method: "Transcoding".into(),
            paused: false,
            position: 9000000000,
            duration: 25200000000,
        }],
    });
    c.snap(u, 1440, 800, "activity");
    u.activity.popover = true;
    c.snap(u, 1440, 800, "activity-popover");
    u.activity.close();
    u.activity.popover = false;
    u.hub.pending = Some((u.sections[0].1[1].clone(), std::time::Instant::now()));
    c.snap(u, 1440, 800, "upnext");
    u.hub.pending = None;
}
