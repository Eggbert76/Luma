use super::*;
use windows_sys::Win32::UI::HiDpi::*;
const WM_RESCALED: u32 = WM_APP + 10;
thread_local! {static CUSTOM:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};}
#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(h: HWND, attr: u32, data: *const u32, n: u32) -> i32;
}
// Native Windows 11 compositing preserves the resize border, shadows and
// child video surfaces. Older Windows versions can ignore this preference.
pub unsafe fn corners(h: HWND) {
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWCP_DONOTROUND: u32 = 1;
    const DWMWCP_ROUNDSMALL: u32 = 3;
    let preference = if GetWindowLongW(h, GWL_STYLE) as u32 & WS_POPUP != 0 {
        DWMWCP_DONOTROUND
    } else {
        DWMWCP_ROUNDSMALL
    };
    DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &preference, 4);
}
unsafe fn work_area(h: HWND) -> Option<MONITORINFO> {
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as _,
        ..Default::default()
    };
    (GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut info) != 0)
        .then_some(info)
}
unsafe fn custom_top_level(h: HWND) -> bool {
    CUSTOM.get() && GetWindowLongW(h, GWL_STYLE) as u32 & (WS_CHILD | WS_POPUP) == 0
}
unsafe fn frame_needs_repair(h: HWND) -> bool {
    !CUSTOM.get() || GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION != 0
}
pub unsafe fn frame_mode(h: HWND, custom: bool) {
    let previous = CUSTOM.replace(custom);
    let current = GetWindowLongW(h, GWL_STYLE) as u32;
    let flags = if custom {
        current & !WS_CAPTION
    } else {
        current | WS_CAPTION
    };
    if previous != custom || flags != current {
        SetWindowLongW(h, GWL_STYLE, flags as i32);
        SetWindowPos(
            h,
            null_mut(),
            0,
            0,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED,
        );
        if custom_top_level(h) && IsZoomed(h) != 0 {
            if let Some(info) = work_area(h) {
                let r = info.rcWork;
                SetWindowPos(
                    h,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOACTIVATE | SWP_NOZORDER | SWP_FRAMECHANGED,
                );
            }
        }
    }
    DwmSetWindowAttribute(h, 20, &1, 4);
    DwmSetWindowAttribute(h, 35, &rgb(BG), 4);
    corners(h);
}
unsafe fn caption(h: HWND, dc: HDC, w: i32) {
    if !CUSTOM.get() {
        return;
    }
    let d = Brush(dc);
    let pt = scale::cursor(h).unwrap_or((-1, -1));
    for i in 0..3 {
        let r = [w - 120 + i * 40, 0, 40, 32];
        if inside(r, pt) {
            d.panel(r, if i == 2 { 0xc33c50 } else { 0x323944 }, 8);
        }
        d.glyph(
            r,
            [
                0xe921,
                if IsZoomed(h) != 0 { 0xe923 } else { 0xe922 },
                0xe8bb,
            ][i as usize],
            12,
            FG,
        );
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, p: usize, l: isize) -> isize {
    match m {
        WM_NCCALCSIZE if CUSTOM.get() => 0,
        // In custom mode Windows must not paint a second, legacy non-client frame.
        WM_NCPAINT if custom_top_level(h) => 0,
        WM_NCACTIVATE if custom_top_level(h) => DefWindowProcW(h, m, p, -1),
        WM_NCHITTEST if CUSTOM.get() => {
            let mut pt = POINT {
                x: l as i16 as i32,
                y: (l >> 16) as i16 as i32,
            };
            ScreenToClient(h, &mut pt);
            let mut r = RECT::default();
            scale::client(h, &mut r);
            let (x, y) = (scale::unit(pt.x), scale::unit(pt.y));
            if IsZoomed(h) == 0 {
                let code = match (x < 6, x >= r.right - 6, y < 6, y >= r.bottom - 6) {
                    (true, _, true, _) => HTTOPLEFT,
                    (_, true, true, _) => HTTOPRIGHT,
                    (true, _, _, true) => HTBOTTOMLEFT,
                    (_, true, _, true) => HTBOTTOMRIGHT,
                    (true, _, _, _) => HTLEFT,
                    (_, true, _, _) => HTRIGHT,
                    (_, _, true, _) => HTTOP,
                    (_, _, _, true) => HTBOTTOM,
                    _ => HTCLIENT,
                };
                if code != HTCLIENT {
                    return code as isize;
                }
            }
            if x >= r.right - 120 && y < 32 {
                return HTCLIENT as isize;
            }
            let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *const RefCell<View>;
            if y < 74 && !ptr.is_null() {
                if let Ok(v) = (*ptr).try_borrow() {
                    if !v.ui.hits.iter().any(|(r, _)| inside(*r, (x, y)))
                        && (v.ui.api.is_some() || y < 40)
                    {
                        return HTCAPTION as isize;
                    }
                }
            }
            HTCLIENT as isize
        }
        WM_CLOSE => {
            PostMessageW(h, WM_APP + 1, 0, 0);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        WM_COMMAND if (p >> 16) == 0x1800 && matches!(p & 65535, 9032 | 9037 | 9039) => {
            PostMessageW(h, WM_APP + 8, (p & 65535) - 9000, 0);
            0
        }
        WM_GETMINMAXINFO => {
            if GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0 {
                (*(l as *mut MINMAXINFO)).ptMinTrackSize = POINT {
                    x: scale::px(360),
                    y: scale::px(280),
                };
                return 0;
            }
            let least = &mut (*(l as *mut MINMAXINFO)).ptMinTrackSize;
            *least = POINT {
                x: scale::px(952),
                y: scale::px(598),
            };
            if scale::factor() != 1. {
                // A small screen with large scaling has fewer units than that.
                if let Some(info) = work_area(h) {
                    least.x = least.x.min(info.rcWork.right - info.rcWork.left);
                    least.y = least.y.min(info.rcWork.bottom - info.rcWork.top);
                }
            }
            if custom_top_level(h) {
                if let Some(info) = work_area(h) {
                    let bounds = &mut *(l as *mut MINMAXINFO);
                    // Unlike fullscreen, a borderless maximized window must
                    // occupy the monitor's work area, not its entire bounds.
                    bounds.ptMaxPosition = POINT {
                        x: info.rcWork.left - info.rcMonitor.left,
                        y: info.rcWork.top - info.rcMonitor.top,
                    };
                    bounds.ptMaxSize = POINT {
                        x: info.rcWork.right - info.rcWork.left,
                        y: info.rcWork.bottom - info.rcWork.top,
                    };
                }
            }
            0
        }
        WM_DPICHANGED => {
            scale::set((p & 0xffff) as i32);
            let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *const RefCell<View>;
            if !ptr.is_null() {
                match (*ptr).try_borrow_mut() {
                    Ok(mut view) => view.rescaled(),
                    Err(_) => {
                        PostMessageW(h, WM_RESCALED, 0, 0);
                    }
                }
            }
            let r = &*(l as *const RECT);
            SetWindowPos(
                h,
                null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
            PostMessageW(h, WM_APP, 0, 0);
            0
        }
        WM_SETTINGCHANGE | WM_THEMECHANGED => {
            PostMessageW(h, WM_APP + 9, 0, 0);
            DefWindowProcW(h, m, p, l)
        }
        // The command palette follows what is typed.
        WM_COMMAND if p >> 16 == EN_CHANGE as usize => {
            PostMessageW(h, WM_APP, 0, 0);
            0
        }
        WM_CTLCOLOREDIT => {
            SetTextColor(p as _, rgb(FG));
            SetBkColor(p as _, rgb(style::tone(PANEL)));
            SetDCBrushColor(p as _, rgb(style::tone(PANEL)));
            GetStockObject(DC_BRUSH) as _
        }
        WM_GETOBJECT => {
            let first = !reader::listening();
            let Some(answer) = reader::answer(h, p, l) else {
                return DefWindowProcW(h, m, p, l);
            };
            let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *const RefCell<View>;
            if first && !ptr.is_null() {
                if let Ok(view) = (*ptr).try_borrow() {
                    describe(h, &view.ui);
                }
            }
            answer
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            repaint(h, dc, false);
            EndPaint(h, &ps);
            0
        }
        WM_SIZE => {
            if p != SIZE_MINIMIZED as usize {
                repaint(h, null_mut(), false);
            }
            0
        }
        WM_ENTERSIZEMOVE => {
            RESIZING.set(true);
            0
        }
        WM_EXITSIZEMOVE => {
            RESIZING.set(false);
            repaint(h, null_mut(), true);
            0
        }
        WM_NCDESTROY => {
            SetWindowLongPtrW(h, GWLP_USERDATA, 0);
            DefWindowProcW(h, m, p, l)
        }
        _ => DefWindowProcW(h, m, p, l),
    }
}
pub unsafe fn launch() {
    use windows_sys::Win32::System::Com::*;
    let com = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let mut gd = 0;
    let input = gp::GdiplusStartupInput {
        GdiplusVersion: 1,
        ..Default::default()
    };
    gp::GdiplusStartup(&mut gd, &input, null_mut());
    let inst = GetModuleHandleW(null());
    let class = w("FynviWindow");
    let wc = WNDCLASSW {
        hInstance: inst,
        hIcon: LoadIconW(inst, 1 as _),
        lpszClassName: class.as_ptr(),
        lpfnWndProc: Some(proc),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        ..Default::default()
    };
    RegisterClassW(&wc);
    let h = CreateWindowExW(
        0,
        class.as_ptr(),
        w("Fynvi").as_ptr(),
        (WS_OVERLAPPEDWINDOW & !WS_CAPTION) | WS_CLIPCHILDREN,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        1180.min(GetSystemMetrics(SM_CXSCREEN) - 40),
        774.min(GetSystemMetrics(SM_CYSCREEN) - 65),
        null_mut(),
        null_mut(),
        inst,
        null(),
    );
    if cfg!(test) {
        assert!(!h.is_null());
    }
    if h.is_null() {
        return;
    }
    scale::follow(h);
    if scale::factor() != 1. {
        if let Some(info) = work_area(h) {
            let (r, mut at) = (info.rcWork, RECT::default());
            GetWindowRect(h, &mut at);
            let a = scale::px(1180).min(r.right - r.left - 40);
            let b = scale::px(774).min(r.bottom - r.top - 25);
            let x = at.left.clamp(r.left, r.right - a);
            let y = at.top.clamp(r.top, r.bottom - b);
            SetWindowPos(h, null_mut(), x, y, a, b, SWP_NOACTIVATE | SWP_NOZORDER);
        }
    }
    // Windows supplies WS_CAPTION when creating an overlapped window.
    // Apply our frame after creation, before the first show.
    frame_mode(h, true);
    let f = font(scale::px(17), false);
    let edits = std::array::from_fn(|i| {
        let e = CreateWindowExW(
            0,
            w("EDIT").as_ptr(),
            w("").as_ptr(),
            WS_CHILD
                | WS_TABSTOP
                | ES_AUTOHSCROLL as u32
                | if i == 2 { ES_PASSWORD as _ } else { 0 },
            0,
            0,
            1,
            1,
            h,
            null_mut(),
            inst,
            null(),
        );
        SendMessageW(e, WM_SETFONT, f as _, 0);
        SendMessageW(e, 0x00c5, 1024, 0);
        e
    });
    for (edit, label) in edits[..3].iter().zip([
        "Server address (HTTPS by default)",
        "Jellyfin username",
        "Jellyfin password",
    ]) {
        SendMessageW(*edit, 0x1501, 1, w(label).as_ptr() as _);
    }
    SendMessageW(
        edits[3],
        0x1501,
        1,
        w("Search titles   Ctrl+F").as_ptr() as _,
    );
    let (tx, rx) = channel();
    let mut u = Ui {
        activity: Default::default(),
        quick: false,
        welcome: false,
        hub: Default::default(),
        reels: Vec::new(),
        hero_cache: None,
        title_backdrop: None,
        scroll_clock: None,
        scroll_motion: Default::default(),
        prefs: session::prefs(),
        preview: Default::default(),
        preview_manual: false,
        web_home: None,
        spotlight: None,
        settings: false,
        settings_state: Default::default(),
        feature: 0,
        offsets: Default::default(),
        target: 0,
        hover_started: None,
        deck: None,
        edits,
        tx,
        rx,
        api: None,
        stack: vec![],
        sections: vec![],
        detail: None,
        scroll: 0,
        limit: 0,
        busy: false,
        load_cancel: None,
        key_focus: None,
        focus: Default::default(),
        play_failed: false,
        status: String::new(),
        mouse: (-1, -1),
        hits: vec![],
        art: Default::default(),
        art_fades: Default::default(),
        art_retry: Default::default(),
        art_retry_visible: None,
        gen: 0,
        art_jobs: Default::default(),
        art_serial: 0,
        art_wanted: vec![],
        sky: Image::dusk(),
    };
    if !cfg!(test) {
        if let Some((mut api, label)) = session::load_named() {
            u.hub.profile_name = label;
            api.proxy = u.hub.config["system_proxy"] == true;
            u.api = Some(api);
            u.action(Act::Go(Page::Home));
        }
    }
    let mut first = u.api.is_none();
    let dc = GetDC(h);
    let buffer = Surface::new(dc);
    ReleaseDC(h, dc);
    let state = Box::new(RefCell::new(View {
        ui: u,
        buffer,
        desktop: Default::default(),
        native: None,
        native_failed: false,
    }));
    SetWindowLongPtrW(h, GWLP_USERDATA, (&*state as *const RefCell<View>) as isize);
    if !cfg!(test) {
        if !style::reduced() {
            state.borrow_mut().ui.hub.fx.startup = Some(std::time::Instant::now());
        }
        ShowWindow(h, SW_SHOW);
        UpdateWindow(h);
        timing::mark("window_shown", 0);
        PostMessageW(h, WM_APP, 0, 0);
    } else {
        PostMessageW(h, WM_APP, 0, 0);
    }
    let mut timer_ms = 10;
    SetTimer(h, 1, timer_ms, None);
    let mut frames = frame_clock::FrameClock::new();
    let mut frame_dirty = false;

    let mut m = MSG::default();

    while frames.message(h, &mut m) {
        let mut guard = state.borrow_mut();
        if m.message == WM_TIMER && m.hwnd == h {
            let View { desktop, ui, .. } = &mut *guard;
            desktop.update(h, ui);
            // Playback uses the native frame; browsing and text entry always
            // use Fynvi's custom chrome. Recover from stale window styles.
            if ui.deck.as_ref().is_none_or(|d| d.docked) && frame_needs_repair(h) {
                frame_mode(h, true);
                InvalidateRect(h, null(), 0);
            }
        }
        let u = &mut guard.ui;
        let mut draw = true;
        let mut banner = false;
        let previous_dock = u.deck.as_ref().and_then(deck::Deck::dock_bounds);
        let was_docked = u.deck.as_ref().is_some_and(|d| d.docked);
        if m.hwnd != h && u.web_home.is_some() && !(m.message == WM_KEYDOWN && m.wParam == 117) {
            drop(guard);
            TranslateMessage(&m);
            DispatchMessageW(&m);
            continue;
        }
        if u.web_home.is_some() && m.hwnd == h && m.message == WM_KEYDOWN && m.wParam != 117 {
            drop(guard);
            TranslateMessage(&m);
            DispatchMessageW(&m);
            continue;
        }
        if CUSTOM.get() && m.hwnd == h && matches!(m.message, WM_LBUTTONUP | WM_MOUSEMOVE) {
            let mut r = RECT::default();
            scale::client(h, &mut r);
            let (x, y) = scale::point(m.lParam);
            let over = x >= r.right - 120 && y < 32;
            if m.message == WM_LBUTTONUP && over {
                let cmd = if x >= r.right - 40 {
                    SC_CLOSE
                } else if x < r.right - 80 {
                    SC_MINIMIZE
                } else if IsZoomed(h) != 0 {
                    SC_RESTORE
                } else {
                    SC_MAXIMIZE
                };
                PostMessageW(h, WM_SYSCOMMAND, cmd as usize, 0);
                continue;
            }
            if m.message == WM_MOUSEMOVE && (over || u.mouse.0 >= r.right - 120 && u.mouse.1 < 32) {
                if guard.buffer.rendered == (0, 0) {
                    InvalidateRect(h, null(), 0);
                } else {
                    let dc = GetDC(h);
                    scale::blit(
                        dc,
                        r.right - 120,
                        0,
                        120,
                        32,
                        guard.buffer.dc,
                        r.right - 120,
                        0,
                        SRCCOPY,
                    );
                    scale::prepare(dc);
                    caption(h, dc, r.right);
                    ReleaseDC(h, dc);
                }
            }
        }
        if m.message == WM_RESCALED && m.hwnd == h {
            guard.rescaled();
        }
        let u = &mut guard.ui;
        match m.message {
            code if u.hub.ctx.popup.is_some()
                && m.hwnd == h
                && matches!(
                    code,
                    WM_MOUSEMOVE | WM_LBUTTONUP | WM_RBUTTONUP | WM_KEYDOWN | WM_MOUSEWHEEL
                ) =>
            {
                draw = u.popup_input(code, m.wParam, scale::point(m.lParam));
            }
            WM_RBUTTONUP
                if m.hwnd == h
                    && u.deck
                        .as_ref()
                        .is_none_or(|d| d.docked && !d.dock_contains(scale::point(m.lParam))) =>
            {
                SetFocus(h);
                u.popup_at(scale::point(m.lParam));
            }
            WM_KEYDOWN
                if m.hwnd == h
                    && u.deck.as_ref().is_none_or(|d| d.docked)
                    && (m.wParam == 93 || m.wParam == 121 && GetKeyState(16) < 0) =>
            {
                u.focus_menu();
            }
            WM_KEYDOWN
                if m.wParam == 118
                    && u.api.is_some()
                    && u.deck.is_none()
                    && u.web_home.is_none() =>
            {
                u.action(Act::ServerActivity)
            }
            WM_KEYDOWN if m.wParam == 117 && u.api.is_some() && u.deck.is_none() => {
                u.action(Act::WebHome)
            }
            WM_TIMER if m.hwnd == h && u.web_home.is_some() => {
                draw = u.poll();
                let mut rc = RECT::default();
                scale::client(h, &mut rc);
                if IsIconic(h) == 0
                    && u.web_home
                        .as_mut()
                        .is_some_and(|web| !web.tick([0, 46, rc.right, rc.bottom - 46]))
                {
                    u.web_home = None;
                    if u.settings_state.dashboard_web {
                        u.settings_state.dashboard_web = false;
                        u.settings_state.dashboard_status = WEB_MISSING.into();
                        u.hub.fx.toast("Unable to start Jellyfin dashboard.");
                    }
                    u.status = WEB_MISSING.into();
                    draw = true;
                }
            }
            WM_APP if m.hwnd == h => {}
            WM_RESCALED if m.hwnd == h => {}
            reader::MESSAGE if m.hwnd == h => u.assisted(m.wParam, m.lParam),
            code if code == WM_APP + 9 => style::apply(&u.hub.config),
            frame_clock::FRAME if m.hwnd == h => {
                draw = IsIconic(h) == 0 && (u.animate() | std::mem::take(&mut frame_dirty));
            }
            WM_TIMER if m.hwnd == h => {
                draw = u.poll();
                if IsIconic(h) == 0
                    && !u.activity.open
                    && u.deck.as_ref().is_none_or(|d| d.docked)
                    && u.hub.pending.is_none()
                    && u.hub.ctx.popup.is_none()
                {
                    if !frames.active() {
                        draw |= u.animate();
                    }
                    if !u.scrolling() && u.deck.is_none() {
                        if u.spotlight.is_some() && IsIconic(h) == 0 {
                            if let Some((_, v, _, _)) = &u.spotlight {
                                u.preview.select(v);
                            }
                            if let Some(api) = &u.api {
                                let had = u.preview.available;
                                let paused = u.preview.paused;
                                let update = u.preview.tick(api);
                                if update && !u.scrolling() {
                                    if draw
                                        || !had
                                        || u.hub.fx.transition.is_some()
                                        || paused != u.preview.paused
                                    {
                                        draw = true
                                    } else {
                                        banner = true;
                                    }
                                }
                            }
                        } else if !u.preview.paused && u.preview.selected() {
                            draw |= u.preview.available;
                            u.preview.clear();
                        }
                    }
                }
                if let Some(d) = &mut u.deck {
                    draw |= d.tick();
                }
            }
            WM_MOUSEWHEEL if u.deck.as_ref().is_some_and(|d| !d.docked) => {
                u.deck.as_mut().unwrap().wheel((m.wParam >> 16) as i16)
            }
            WM_LBUTTONDOWN if u.deck.as_ref().is_some_and(|d| !d.pip_active()) && m.hwnd == h => {
                let pt = scale::point(m.lParam);
                u.deck.as_mut().unwrap().press(pt.0, pt.1);
            }
            code if code == WM_APP + 8 => {
                if let Some(d) = u.deck.as_mut() {
                    d.key(m.wParam)
                }
            }
            WM_KEYDOWN
                if u.deck.as_ref().is_some_and(|d| d.docked)
                    && GetFocus() == h
                    && matches!(m.wParam, 80 | 81) =>
            {
                let d = u.deck.as_mut().unwrap();
                if m.wParam == 80 {
                    d.leave_dock();
                } else {
                    d.key(81);
                }
            }
            WM_KEYDOWN if u.deck.as_ref().is_some_and(|d| !d.docked) => {
                if m.lParam & (1 << 30) == 0 || matches!(m.wParam, 37..=40) {
                    u.deck.as_mut().unwrap().key(m.wParam)
                }
            }
            WM_MOUSEMOVE | WM_LBUTTONUP
                if u.deck.as_ref().is_some_and(|d| !d.pip_active()) && m.hwnd == h =>
            {
                let d = u.deck.as_mut().unwrap();
                let pt = scale::point(m.lParam);
                if m.message == WM_MOUSEMOVE {
                    draw = d.point(pt);
                } else {
                    d.click(pt.0, pt.1)
                }
            }
            code if code == WM_APP + 1 && m.hwnd == h && u.deck.is_none() => {
                DestroyWindow(h);
                continue;
            }
            code if code == WM_APP + 1 && m.hwnd == h && u.deck.is_some() => {
                let d = u.deck.as_mut().unwrap();
                d.closing = true;
                d.key(81);
            }
            WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEMOVE
                if m.hwnd == h
                    && u.deck.as_ref().is_some_and(|d| {
                        d.dock_captured() || d.dock_contains(scale::point(m.lParam))
                    }) =>
            {
                let pt = scale::point(m.lParam);
                let d = u.deck.as_mut().unwrap();
                match m.message {
                    WM_LBUTTONDOWN => d.dock_press(pt),
                    WM_LBUTTONUP => d.dock_click(pt.0, pt.1),
                    _ => d.dock_point(pt),
                }
                draw = !d.pip_active();
                if d.pip_active() {
                    d.tick_dock();
                }
                SetCursor(LoadCursorW(null_mut(), IDC_ARROW));
            }
            WM_LBUTTONDOWN
                if m.hwnd == h
                    && u.settings
                    && !u.activity.open
                    && u.web_home.is_none()
                    && u.settings_state
                        .scroll_track
                        .is_some_and(|r| inside(r, scale::point(m.lParam))) =>
            {
                u.settings_state.dragging = true;
                SetCapture(h);
                u.settings_drag(scale::point(m.lParam).1);
            }
            WM_MOUSEMOVE | WM_LBUTTONUP if m.hwnd == h && u.settings_state.dragging => {
                u.settings_drag(scale::point(m.lParam).1);
                if m.message == WM_LBUTTONUP || GetKeyState(1) >= 0 {
                    u.settings_state.dragging = false;
                    ReleaseCapture();
                }
            }
            WM_MOUSEMOVE | WM_LBUTTONUP if m.hwnd == h => {
                let pt = scale::point(m.lParam);
                let hit = |p| {
                    u.hits.iter().rev().position(|(r, _)| {
                        inside(*r, p)
                            && (p.1 >= 77
                                || r[1] < 77 && r[1] >= 0 && r[1] + r[3] <= 77
                                || u.api.is_none()
                                || u.detail.is_some())
                    })
                };
                let idx = hit(pt);
                u.hub.last_move = std::time::Instant::now();
                draw = (std::mem::take(&mut u.hub.hidden) || idx != hit(u.mouse)) && !u.scrolling();
                if draw {
                    let card = |point| {
                        u.hits.iter().find_map(|(r, act)| {
                            (matches!(act, Act::Open(_)) && inside(*r, point)).then_some(*r)
                        })
                    };
                    let next = card(pt);
                    if next != card(u.mouse) {
                        u.hover_started = (next.is_some() && u.prefs[3] && !style::reduced())
                            .then(std::time::Instant::now);
                    }
                }
                u.mouse = pt;
                SetCursor(LoadCursorW(
                    null_mut(),
                    if idx.is_some() { IDC_HAND } else { IDC_ARROW },
                ));
                if m.message == WM_LBUTTONUP {
                    u.key_focus = None;
                    u.focus.origin = None;
                    if GetFocus() == edits[3] {
                        SetFocus(h);
                        draw = true;
                    }
                    if let Some(i) = idx {
                        let a = u.hits.iter().rev().nth(i).unwrap().1.clone();
                        SetFocus(h);
                        u.action(a);
                        draw = true
                    }
                }
            }
            WM_MOUSEWHEEL if u.activity.open => {
                u.activity.shift(-((m.wParam >> 16) as i16).signum() as i32);
            }
            WM_KEYDOWN
                if m.wParam == 75 && GetKeyState(17) < 0 && u.api.is_some() && u.deck.is_none() =>
            {
                u.action(Act::QuickPalette);
            }
            WM_KEYDOWN if u.quick && m.wParam == 27 => {
                u.action(Act::Back);
            }
            WM_KEYDOWN if u.quick && m.wParam == 13 && GetFocus() == edits[3] => {
                let act = u.palette_enter();
                u.action(act);
            }
            WM_KEYDOWN
                if m.wParam == 82
                    && GetKeyState(17) < 0
                    && m.hwnd == h
                    && u.deck.is_none()
                    && !u.settings
                    && !u.quick
                    && !u.activity.open =>
            {
                if let Some(v) = u.resume_item() {
                    u.action(Act::Now(v))
                }
            }
            WM_KEYDOWN if m.wParam == 119 && u.api.is_some() && u.deck.is_none() && !u.settings => {
                u.action(Act::Pick("cinema"))
            }
            WM_KEYDOWN if m.wParam == 9 => {
                u.focus_step(h, GetKeyState(16) < 0);
            }
            WM_KEYDOWN
                if matches!(m.wParam, 13 | 32) && GetFocus() == h && u.key_focus.is_some() =>
            {
                u.activate_focus();
            }
            WM_KEYDOWN
                if matches!(m.wParam, 37..=40)
                    && GetFocus() == h
                    && u.hub.pending.is_none()
                    && (!u.activity.open || m.wParam & 1 == 0)
                    && u.focus_key(h, m.wParam) => {}
            // From the palette's text to the commands under it.
            WM_KEYDOWN if u.quick && m.wParam == 40 => u.focus_step(h, false),
            WM_KEYDOWN if u.activity.open => match m.wParam {
                27 => u.action(Act::Back),
                116 => u.action(Act::ActivityRefresh),
                33 | 37 => u.action(Act::ActivityPage(-1)),
                34 | 39 => u.action(Act::ActivityPage(1)),
                _ => draw = false,
            },
            WM_MOUSEWHEEL if u.settings || u.detail.is_none() => {
                draw = u.scroll_by(-((m.wParam >> 16) as i16 as i32) * 3 / 2);
            }
            WM_KEYDOWN
                if m.wParam == 70
                    && GetKeyState(17) < 0
                    && u.api.is_some()
                    && u.detail.is_none() =>
            {
                u.action(Act::Focus)
            }
            // A title page has no search field of its own.
            WM_KEYDOWN
                if m.wParam == 70 && GetKeyState(17) < 0 && u.detail.is_some() && !u.settings =>
            {
                u.action(Act::QuickPalette)
            }
            WM_KEYDOWN
                if matches!(m.wParam, 37 | 39)
                    && m.hwnd == h
                    && u.scroll == 0
                    && u.detail.is_none()
                    && !u.settings
                    && u.prefs[1]
                    && matches!(u.stack.last(), Some((Page::Home, _)))
                    && u.reels.len() > 1 =>
            {
                u.action(Act::Spotlight(
                    u.feature + if m.wParam == 37 { -1 } else { 1 },
                ));
            }
            WM_KEYDOWN if !u.hub.editing.is_empty() && matches!(m.wParam, 13 | 27) => {
                u.action(Act::EditDone(m.wParam == 13))
            }
            WM_KEYDOWN if m.wParam == 13 && !u.settings => {
                if u.hub.pending.is_some() {
                    u.action(Act::PlayNext)
                } else if u.api.is_none() {
                    u.action(Act::Login)
                } else if GetFocus() == edits[3] {
                    u.action(Act::Search)
                } else if let Some(v) = &u.detail {
                    if txt(v, "Type") == "Person" {
                        u.action(Act::Bio)
                    } else if txt(v, "Type") == "Series" {
                        u.action(Act::Open(v.clone()))
                    } else {
                        u.action(Act::Play(num(&v["UserData"], "PlaybackPositionTicks")))
                    }
                }
            }
            WM_KEYDOWN if m.wParam == 27 && GetFocus() == edits[3] => {
                SetWindowTextW(edits[3], w("").as_ptr());
                SetFocus(h);
            }
            WM_KEYDOWN if m.wParam == 27 => u.action(Act::Back),
            WM_KEYDOWN if m.wParam == 116 => u.action(Act::Reload),
            WM_KEYDOWN if matches!(m.wParam, 33 | 34) => {
                draw = u.scroll_by(if m.wParam == 33 { -460 } else { 460 });
            }
            WM_KEYDOWN if matches!(m.wParam, 35 | 36) && GetFocus() == h => {
                draw = u.scroll_by(if m.wParam == 36 {
                    -1_000_000
                } else {
                    1_000_000
                });
            }
            _ => {
                drop(guard);
                TranslateMessage(&m);
                DispatchMessageW(&m);
                continue;
            }
        }
        if !was_docked && u.deck.as_ref().is_some_and(|d| d.docked) {
            u.busy = false;
            u.detail = None;
            u.hub.history.clear();
            u.status.clear();
            u.preview.clear();
            u.hero_cache = None;
            draw = true;
        }
        if was_docked && u.deck.as_ref().is_some_and(|d| !d.docked) {
            for edit in u.edits {
                ShowWindow(edit, SW_HIDE);
            }
            draw = true;
        }
        if IsWindow(h) != 0 {
            guard.restore_exposed(h, previous_dock);
            // Keep animations and playback responsive, but reduce idle wakeups.
            let ui = &guard.ui;
            let moving = IsIconic(h) == 0
                && (ui.scrolling()
                    || ui.hover_started.is_some()
                    || ui.hub.fx.tab_motion.is_some()
                    || ui.hub.fx.transition.is_some())
                && ui.deck.as_ref().is_none_or(|d| d.docked)
                && ui.hub.pending.is_none()
                && ui.hub.ctx.popup.is_none();
            frames.sync(h, moving);
            // Network/artwork completions must not insert a second full
            // paint between two animation slots. The next frame includes them.
            if frames.active() && m.message == WM_TIMER && draw {
                frame_dirty = true;
                draw = false;
            } else if !frames.active() && std::mem::take(&mut frame_dirty) {
                draw = true;
            }
            let fast = ui.deck.is_some()
                || ui.hover_started.is_some()
                || ui.scrolling()
                || !ui.art_fades.is_empty()
                || ui.hub.fx.startup.is_some()
                || ui.hub.fx.transition.is_some()
                || (ui.preview.selected() && !ui.preview.paused);
            let desired = if IsIconic(h) != 0 {
                100
            } else if frames.active() {
                // The frame clock owns scrolling; keep network and playback
                // housekeeping separate from the monitor-driven animation.
                if ui.deck.is_some() {
                    10
                } else {
                    33
                }
            } else if ui.scrolling() {
                10 // Older Windows / unavailable high-resolution timer.
            } else if ui.deck.as_ref().is_some_and(deck::Deck::quiet_playback) {
                33
            } else if fast {
                10
            } else if ui.busy {
                33
            } else {
                50
            };
            if timer_ms != desired {
                timer_ms = desired;
                SetTimer(h, 1, timer_ms, None);
            }
        }
        drop(guard);
        if banner && !draw {
            state.borrow_mut().redraw_banner(h);
        }
        if draw && IsIconic(h) == 0 && IsWindow(h) != 0 {
            repaint(h, null_mut(), true);
            #[cfg(test)]
            {
                let (a, b) = state.borrow().buffer.rendered;
                crate::check::frame(h, &mut state.borrow_mut().ui, a, b);
                resize_check(h, &state);
                DestroyWindow(h);
            }
            if first
                && state.borrow().ui.api.is_none()
                && state.borrow().ui.hub.fx.startup.is_none()
                && !cfg!(test)
            {
                first = false;
                SetFocus(edits[0]);
                SendMessageW(edits[0], 0xb1, 0, -1);
            }
        }
    }
    if IsWindow(h) != 0 {
        SetWindowLongPtrW(h, GWLP_USERDATA, 0);
        DestroyWindow(h);
    }
    drop(state);
    DeleteObject(f);
    gp::GdiplusShutdown(gd);
    if com >= 0 {
        CoUninitialize()
    }
}
use std::cell::RefCell;

// Win32 runs its own modal message loop during border drags. The window
// procedure must be able to present a new frame without the outer pump.
pub(crate) struct Surface {
    bits: *mut std::ffi::c_void,
    pub(crate) dc: HDC,
    bitmap: HBITMAP,
    original: HBITMAP,
    capacity: (i32, i32),
    rendered: (i32, i32),
}
impl Surface {
    pub(crate) unsafe fn row(&mut self, y: i32, width: i32) -> &mut [u32] {
        assert!(y >= 0 && y < self.capacity.1 && width >= 0 && width <= self.capacity.0);
        std::slice::from_raw_parts_mut(
            self.bits.cast::<u32>().add((y * self.capacity.0) as usize),
            width as usize,
        )
    }
    pub(crate) unsafe fn new(dc: HDC) -> Self {
        Self {
            bits: null_mut(),
            dc: CreateCompatibleDC(dc),
            bitmap: null_mut(),
            original: null_mut(),
            capacity: (0, 0),
            rendered: (0, 0),
        }
    }
    /// Room for `w` by `h` units, drawn in units.
    pub(crate) unsafe fn reserve(&mut self, dc: HDC, w: i32, h: i32) -> bool {
        scale::prepare(self.dc);
        self.reserve_pixels(dc, scale::px(w), scale::px(h))
    }
    pub(crate) unsafe fn reserve_pixels(&mut self, dc: HDC, w: i32, h: i32) -> bool {
        if self.dc.is_null() {
            return false;
        }
        if self.capacity.0 >= w && self.capacity.1 >= h {
            return true;
        }
        let size = (
            ((w + 255) / 256 * 256).max(self.capacity.0),
            ((h + 127) / 128 * 128).max(self.capacity.1),
        );
        let mut info = BITMAPINFO::default();
        let head = &mut info.bmiHeader;
        head.biSize = 40;
        head.biWidth = size.0;
        head.biHeight = -size.1;
        head.biPlanes = 1;
        head.biBitCount = 32;
        let mut bits = null_mut();
        let next = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if next.is_null() {
            return false;
        }
        let old = SelectObject(self.dc, next);
        if old.is_null() {
            DeleteObject(next);
            return false;
        }
        if self.original.is_null() {
            self.original = old
        } else {
            DeleteObject(old);
        }
        self.bits = bits;
        self.bitmap = next;
        self.capacity = size;
        self.rendered = (0, 0);
        true
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            if !self.bitmap.is_null() {
                SelectObject(self.dc, self.original);
                DeleteObject(self.bitmap);
            }
            DeleteDC(self.dc);
        }
    }
}
/// The size of the window's inside in pixels.
unsafe fn pixels(h: HWND) -> (i32, i32) {
    let mut r = RECT::default();
    GetClientRect(h, &mut r);
    (r.right, r.bottom)
}
struct View {
    desktop: desktop::Desktop,
    ui: Ui,
    buffer: Surface,
    native: Option<native::NativeRenderer>,
    native_failed: bool,
}
impl View {
    /// Everything that was drawn for the previous display scaling goes.
    unsafe fn rescaled(&mut self) {
        self.buffer.rendered = (0, 0);
        self.native = None;
        let u = &mut self.ui;
        u.hero_cache = None;
        u.title_backdrop = None;
        let f = font(scale::px(17), false);
        let old = SendMessageW(u.edits[0], WM_GETFONT, 0, 0);
        for e in u.edits {
            SendMessageW(e, WM_SETFONT, f as _, 1);
        }
        DeleteObject(old as _);
        if let Some(deck) = &mut u.deck {
            deck.rescaled();
        }
    }
    unsafe fn renderer(&mut self, h: HWND) -> Option<&mut native::NativeRenderer> {
        if self.native.is_none() {
            self.native = native::NativeRenderer::new(h, pixels(h)).ok();
        }
        self.native.as_mut()
    }
    /// Draw Settings, a library grid or a title page with Direct2D.
    unsafe fn draw_native(&mut self, h: HWND, w: i32, height: i32) -> bool {
        if self.renderer(h).is_none() {
            return false;
        }
        let u = &mut self.ui;
        u.settings_state.native_active = true;
        let settings = u.settings;
        let page = || {
            let brush = Brush::native();
            u.render(&brush, w, height);
            if u.past_end() {
                u.render(&brush, w, height);
            }
            u.draw_focus(&brush, w, height);
            caption(h, null_mut(), w);
        };
        let scene = if settings {
            native::record(w, height, page)
        } else {
            native::record_compatible(w, height, page)
        };
        self.native
            .as_mut()
            .is_some_and(|r| r.draw(&scene, pixels(h)))
    }
    unsafe fn gpu(&mut self, h: HWND, rows: i32) -> bool {
        let size = pixels(h);
        if !self.ui.hub.enabled("gpu")
            || self.desktop.failed
            || RESIZING.get()
            || self.ui.web_home.is_some()
            || self.ui.deck.is_some()
            || self.ui.api.is_none()
            || self.ui.edits.iter().any(|e| IsWindowVisible(*e) != 0)
        {
            self.native = None;
            return false;
        }
        let (bits, pitch) = (self.buffer.bits, (self.buffer.capacity.0 * 4) as u32);
        let ok = self
            .renderer(h)
            .is_some_and(|r| r.display(size, bits, pitch, scale::px(rows)));
        if !ok {
            self.native = None;
            self.desktop.failed = true;
        }
        ok
    }
    unsafe fn redraw_banner(&mut self, h: HWND) {
        let u = &mut self.ui;
        if let Some((r, v, index, count)) = u
            .spotlight
            .as_mut()
            .map(|(r, v, i, c)| (*r, v.take(), *i, *c))
        {
            let n = u.hits.len();
            let [x, y, a, b] = r;
            let brush = Brush(self.buffer.dc);
            u.banner(&brush, r, &v, index, count);
            if let Some(s) = &mut u.spotlight {
                s.1 = v;
            }
            if count > 0 {
                u.navigation(&brush, a, &Page::Home);
            }
            u.hits.truncate(n);
            u.draw_focus(&Brush(self.buffer.dc), a, self.buffer.rendered.1);
            caption(h, self.buffer.dc, a);
            // The persistent bitmap already holds the unchanged library below the banner.
            if self.gpu(h, (y + b).max(80)) {
                return;
            }
            let dc = GetDC(h);
            let top = y.max(0);
            scale::blit(dc, x, top, a, b + y - top, self.buffer.dc, x, top, SRCCOPY);
            ReleaseDC(h, dc);
        }
    }
    // Moving the video child can trigger a synchronous WM_PAINT while View
    // is borrowed. Restore the exposed library from the last complete frame.
    unsafe fn restore_exposed(&self, h: HWND, previous: Option<Box4>) {
        let Some([x, y, w, height]) = previous else {
            return;
        };
        if self.ui.deck.as_ref().and_then(deck::Deck::dock_bounds) == previous {
            return;
        }
        let (bw, bh) = self.buffer.rendered;
        let rect = RECT {
            left: scale::px(x),
            top: scale::px(y),
            right: scale::px(x + w),
            bottom: scale::px(y + height),
        };
        // WS_CLIPCHILDREN excludes the new video region, including its curved edges.
        let dc = GetDC(h);
        if dc.is_null()
            || x + w > bw
            || y + height > bh
            || scale::blit(dc, x, y, w, height, self.buffer.dc, x, y, SRCCOPY) == 0
        {
            InvalidateRect(h, &rect, 0);
        }
        if !dc.is_null() {
            ReleaseDC(h, dc);
        }
    }
    unsafe fn present(&mut self, h: HWND, dc: HDC, force: bool) {
        let mut rect = RECT::default();
        scale::client(h, &mut rect);
        let (w, height) = (rect.right, rect.bottom);
        if w <= 0 || height <= 0 || IsIconic(h) != 0 || dc.is_null() {
            return;
        }
        // Home and everything that samples the picture behind it stay on the
        // processor path. Never draw across native edit controls, WebView2 or
        // the embedded video window.
        let eligible = w >= 640
            && height >= 380
            && (self.ui.settings && self.ui.hub.ctx.popup.is_none() || self.ui.native_page())
            && self.ui.hub.editing.is_empty()
            && self.ui.hub.pending.is_none()
            && self.ui.hub.fx.startup.is_none()
            && !self.ui.activity.open
            && self.ui.web_home.is_none()
            && self.ui.deck.is_none()
            && !RESIZING.get()
            && self.ui.hub.enabled("gpu");
        if !eligible {
            self.native_failed = false;
        } else if !self.native_failed {
            if self.draw_native(h, w, height) {
                if self.ui.spotlight.is_none() && self.ui.preview.selected() {
                    self.ui.preview.clear();
                }
                self.buffer.rendered = (0, 0);
                return;
            }
            // EndDraw/device loss: immediately fall back to the proven path,
            // and retry on a later screen rather than looping on failure.
            self.native = None;
            self.native_failed = true;
        }
        // A menu over the page is no reason to report another renderer.
        self.ui.settings_state.native_active &= self.ui.hub.ctx.popup.is_some();
        let u = &mut self.ui;
        let buf = &mut self.buffer;
        if let Some(web) = u.web_home.as_mut() {
            web.tick([0, 46, w, height - 46]);
        }
        if let Some(deck) = u.deck.as_mut().filter(|d| !d.docked) {
            buf.rendered = (0, 0);
            deck.draw(h, w, height);
            return;
        }
        if w < 640 || height < 380 || !buf.reserve(dc, w, height) {
            let brush = CreateSolidBrush(rgb(BG));
            GetClientRect(h, &mut rect);
            FillRect(dc, &rect, brush);
            DeleteObject(brush);
            return;
        }
        let redraw = force || buf.rendered != (w, height);
        if redraw {
            u.render(&Brush(buf.dc), w, height);
            if u.spotlight.is_none() && u.preview.selected() {
                u.preview.clear()
            }
            if u.past_end() {
                u.render(&Brush(buf.dc), w, height);
                if u.spotlight.is_none() && u.preview.selected() {
                    u.preview.clear()
                }
            }
            u.draw_focus(&Brush(buf.dc), w, height);
            caption(h, buf.dc, w);
            buf.rendered = (w, height);
        }
        // Exposure paints can reuse the uploaded frame. gpu() forces a full upload on resize or device creation.
        if !self.gpu(h, if redraw { height } else { 0 }) {
            scale::blit(dc, 0, 0, w, height, self.buffer.dc, 0, 0, SRCCOPY);
        }
        if let Some(deck) = self.ui.deck.as_mut().filter(|d| d.docked) {
            let old = deck.dock_bounds();
            deck.draw_docked(h, w, height);
            self.restore_exposed(h, old);
        }
    }
}
/// Keep the list for screen readers in step, once one has asked.
unsafe fn describe(h: HWND, ui: &Ui) {
    if reader::listening() {
        let mut r = RECT::default();
        scale::client(h, &mut r);
        reader::update(ui.described(r.right, r.bottom));
    }
}
// The pointer is installed only while the boxed state is alive. A nested
// notification during layout must not borrow the same view twice.
unsafe fn repaint(h: HWND, paint_dc: HDC, force: bool) {
    let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *const RefCell<View>;
    if ptr.is_null() || IsIconic(h) != 0 {
        return;
    }
    let Ok(mut view) = (*ptr).try_borrow_mut() else {
        return;
    };
    let dc = if paint_dc.is_null() {
        GetDC(h)
    } else {
        paint_dc
    };
    let began = std::time::Instant::now();
    view.present(h, dc, force);
    describe(h, &view.ui);
    let code = if view.ui.scrolling() {
        "scroll"
    } else {
        "frame"
    };
    timing::mark(code, began.elapsed().as_micros() as u64);
    if paint_dc.is_null() {
        ReleaseDC(h, dc);
    }
}
/// A library page is drawn by Direct2D. Losing the device shows the same page
/// from the processor at once, and Direct2D returns after another screen.
#[cfg(test)]
unsafe fn native_fallback_check(h: HWND, state: &RefCell<View>) {
    let mut client = RECT::default();
    GetClientRect(h, &mut client);
    let by_processor = || {
        repaint(h, null_mut(), true);
        let view = state.borrow();
        assert!(view.ui.hits.iter().any(|(_, a)| matches!(a, Act::Open(_))));
        assert_eq!(view.native_failed, view.buffer.rendered != (0, 0));
        view.native_failed
    };
    let library = (Page::Browse("Movies".into(), String::new(), 0), 0);
    state.borrow_mut().ui.stack.push(library.clone());
    assert!(!by_processor());
    state.borrow_mut().native.as_mut().unwrap().lose_device();
    assert!(by_processor());
    assert_eq!(
        state.borrow().buffer.rendered,
        (client.right, client.bottom)
    );
    assert!(by_processor(), "a lost device is not retried every frame");
    state.borrow_mut().ui.stack.pop();
    repaint(h, null_mut(), true);
    state.borrow_mut().ui.stack.push(library);
    assert!(!by_processor());
    state.borrow_mut().ui.stack.pop();
    repaint(h, null_mut(), true);
}
#[cfg(test)]
unsafe fn resize_check(h: HWND, state: &RefCell<View>) {
    {
        let mut state = state.borrow_mut();
        let u = &mut state.ui;
        u.detail = None;
        u.sections.clear();
        u.sections.push((
            "Recently added".into(),
            vec![json!({"Id":"demo","Name":"Demo","Type":"Movie"}); 24],
        ));
    }
    repaint(h, null_mut(), true);
    assert_eq!(GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION, 0);
    frame_mode(h, false);
    assert_eq!(GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION, WS_CAPTION);
    frame_mode(h, true);
    assert_eq!(GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION, 0);
    // Simulate Windows reintroducing the native caption without changing our
    // custom-mode flag. Reapplying the mode must still repair the style.
    SetWindowLongW(
        h,
        GWL_STYLE,
        (GetWindowLongW(h, GWL_STYLE) as u32 | WS_CAPTION) as i32,
    );
    assert!(frame_needs_repair(h));
    frame_mode(h, true);
    assert!(!frame_needs_repair(h));
    let info = work_area(h).unwrap();
    let mut bounds = MINMAXINFO::default();
    SendMessageW(
        h,
        WM_GETMINMAXINFO,
        0,
        (&mut bounds as *mut MINMAXINFO) as isize,
    );
    assert_eq!(
        bounds.ptMaxPosition.x,
        info.rcWork.left - info.rcMonitor.left
    );
    assert_eq!(bounds.ptMaxPosition.y, info.rcWork.top - info.rcMonitor.top);
    assert_eq!(bounds.ptMaxSize.x, info.rcWork.right - info.rcWork.left);
    assert_eq!(bounds.ptMaxSize.y, info.rcWork.bottom - info.rcWork.top);
    let verify = || {
        let mut rect = RECT::default();
        GetClientRect(h, &mut rect);
        let v = state.borrow();
        assert_eq!(
            v.buffer.rendered,
            (rect.right, rect.bottom),
            "paint before returning to the message loop"
        );
        let edge = GetPixel(v.buffer.dc, rect.right - 2, rect.bottom - 2);
        assert_eq!(
            edge,
            rgb(style::tone(BG)),
            "right and bottom margins are filled"
        );
        assert!(v.ui.hits.iter().any(|(r, act)| matches!(act, Act::Settings)
            && r[0] == rect.right - 174
            && r[2] == 38));
        eprintln!("Synchronous frame {} x {}", rect.right, rect.bottom);
    };
    native_fallback_check(h, state);
    SendMessageW(h, WM_ENTERSIZEMOVE, 0, 0);
    for (w, b) in [
        (1180, 774),
        (1392, 798),
        (1956, 921),
        (2580, 1080),
        (3440, 1440),
        (1180, 774),
    ] {
        assert_ne!(
            SetWindowPos(
                h,
                null_mut(),
                0,
                0,
                w,
                b,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOZORDER
            ),
            0
        );
        verify();
    }
    SendMessageW(h, WM_EXITSIZEMOVE, 0, 0);
    verify();
    // Moving to a screen at 150% and back: the same layout on more pixels.
    for (dpi, w, b) in [(144, 1770, 1161), (96, 1180, 774)] {
        let to = RECT {
            right: w,
            bottom: b,
            ..Default::default()
        };
        SendMessageW(h, WM_DPICHANGED, dpi, &to as *const RECT as isize);
        let v = state.borrow();
        // Windows holds the window to a screen that is smaller than this.
        let (w, b) = (
            w.min(GetSystemMetrics(SM_CXMAXTRACK)),
            b.min(GetSystemMetrics(SM_CYMAXTRACK)),
        );
        assert_eq!(pixels(h), (w, b));
        let mut units = RECT::default();
        scale::client(h, &mut units);
        assert_eq!(v.buffer.rendered, (units.right, units.bottom));
        let edge = scale::in_pixels(v.buffer.dc, || GetPixel(v.buffer.dc, w - 2, b - 2));
        assert_eq!(edge, rgb(style::tone(BG)), "margins are filled at {dpi}");
        let settings = v.ui.hits.iter().find(|(_, a)| matches!(a, Act::Settings));
        assert_eq!(settings.unwrap().0[0], units.right - 174);
    }
    // A hidden parent lets Windows really maximise and restore the child
    // without displaying the test on the user's desktop.
    let parent = CreateWindowExW(
        0,
        w("STATIC").as_ptr(),
        null(),
        WS_POPUP,
        0,
        0,
        3440,
        1440,
        null_mut(),
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    );
    assert!(!parent.is_null());
    SetWindowLongW(
        h,
        GWL_STYLE,
        (WS_CHILD | (WS_OVERLAPPEDWINDOW & !WS_CAPTION) | WS_CLIPCHILDREN) as _,
    );
    SetParent(h, parent);
    ShowWindow(h, SW_MAXIMIZE);
    assert_ne!(IsZoomed(h), 0);
    verify();
    ShowWindow(h, SW_RESTORE);
    assert_eq!(IsZoomed(h), 0);
    verify();
    let (deck, _port) = deck::Deck::open(
        h,
        &json!({"Name":"Resize check"}),
        0,
        state.borrow().ui.tx.clone(),
    )
    .unwrap();
    let host = deck.host;
    state.borrow_mut().ui.deck = Some(deck);
    for (w, b) in [(1956, 921), (1190, 790)] {
        SetWindowPos(
            h,
            null_mut(),
            0,
            0,
            w,
            b,
            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOZORDER,
        );
        let mut client = RECT::default();
        let mut video = RECT::default();
        GetClientRect(h, &mut client);
        GetClientRect(host, &mut video);
        assert_eq!(video.right, client.right);
        assert_eq!(video.bottom, client.bottom);
    }
    state.borrow_mut().ui.deck.take().unwrap().finish();
    ShowWindow(h, SW_HIDE);
    SetParent(h, null_mut());
    DestroyWindow(parent);
}
