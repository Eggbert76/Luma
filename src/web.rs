use super::*;
use std::{
    ffi::c_void,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Arc,
    },
    time::Instant,
};
#[cfg(test)]
use std::{
    io::{Read, Write},
    net::TcpListener,
    time::Duration,
};
use windows_sys::Win32::System::LibraryLoader::*;
type P = *mut c_void;
pub fn home_url(base: &str) -> String {
    format!("{}/web/index.html", base.trim_end_matches('/'))
}
#[test]
fn server_path() {
    assert_eq!(
        home_url("https://example.org/jellyfin/"),
        "https://example.org/jellyfin/web/index.html"
    );
}
#[cfg(test)]
fn serve(_id: &str, stop: Arc<AtomicBool>, events: Sender<String>) -> Option<String> {
    let socket = TcpListener::bind("127.0.0.1:0").ok()?;
    let origin = format!("http://{}", socket.local_addr().ok()?);
    socket.set_nonblocking(true).ok()?;
    let html =
        "<!doctype html><title>Fynvi test</title><script>fetch('/playing')</script>".to_owned();
    thread::spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            let Ok((mut s, _)) = socket.accept() else {
                thread::sleep(Duration::from_millis(30));
                continue;
            };
            let _ = s.set_read_timeout(Some(Duration::from_millis(500)));
            let mut buf = [0; 8192];
            let Ok(n) = s.read(&mut buf) else { continue };
            let request = String::from_utf8_lossy(&buf[..n]);
            let path = request.split_whitespace().nth(1).unwrap_or("");
            let data = if path == "/web/index.html" {
                html.as_str()
            } else {
                if matches!(path, "/playing" | "/end" | "/failed" | "/blocked") {
                    let _ = events.send(path.into());
                }
                ""
            };
            let _=write!(s,"HTTP/1.1 200 OK\r\nConnection: close\r\nCache-Control: no-store\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\r\n{data}",data.len());
        }
    });
    Some(origin)
}
// Small COM bindings to the stable base WebView2 interfaces. All callbacks
// and controller access remain on the STA window thread.
macro_rules! method {
    ($obj:expr,$slot:expr,$ty:ty) => {
        std::mem::transmute::<P, $ty>(*(*($obj as *const *const P)).add($slot))
    };
}
unsafe fn release(p: P) {
    if !p.is_null() {
        method!(p, 2, unsafe extern "system" fn(P) -> u32)(p);
    }
}
#[repr(C)]
struct Handler {
    vt: *const Table,
    refs: AtomicU32,
    done: Option<Box<dyn FnOnce(i32, P)>>,
}
#[repr(C)]
struct Table {
    query: unsafe extern "system" fn(*mut Handler, *const windows_sys::core::GUID, *mut P) -> i32,
    add: unsafe extern "system" fn(*mut Handler) -> u32,
    drop: unsafe extern "system" fn(*mut Handler) -> u32,
    invoke: unsafe extern "system" fn(*mut Handler, i32, P) -> i32,
}
unsafe extern "system" fn query(
    this: *mut Handler,
    iid: *const windows_sys::core::GUID,
    out: *mut P,
) -> i32 {
    if out.is_null() {
        return -2147467261;
    }
    *out = null_mut();
    if iid.is_null() || !matches!((*iid).data1, 0 | 0x4e8a3389 | 0x6c4819f3) {
        return -2147467262;
    }
    *out = this.cast();
    add(this);
    0
}
unsafe extern "system" fn add(this: *mut Handler) -> u32 {
    (*this).refs.fetch_add(1, Ordering::SeqCst) + 1
}
unsafe extern "system" fn discard(this: *mut Handler) -> u32 {
    let n = (*this).refs.fetch_sub(1, Ordering::SeqCst) - 1;
    if n == 0 {
        drop(Box::from_raw(this))
    }
    n
}
unsafe extern "system" fn invoke(this: *mut Handler, hr: i32, p: P) -> i32 {
    if let Some(f) = (*this).done.take() {
        f(hr, p)
    }
    0
}
static TABLE: Table = Table {
    query,
    add,
    drop: discard,
    invoke,
};
fn handler(f: impl FnOnce(i32, P) + 'static) -> *mut Handler {
    Box::into_raw(Box::new(Handler {
        vt: &TABLE,
        refs: AtomicU32::new(1),
        done: Some(Box::new(f)),
    }))
}
struct Controller(P);
impl Drop for Controller {
    fn drop(&mut self) {
        unsafe {
            method!(self.0, 24, unsafe extern "system" fn(P) -> i32)(self.0);
            release(self.0)
        }
    }
}
type Create = unsafe extern "system" fn(*const u16, *const u16, P, *mut Handler) -> i32;
unsafe fn loader() -> Option<Create> {
    static ENTRY: std::sync::OnceLock<Create> = std::sync::OnceLock::new();
    if let Some(entry) = ENTRY.get() {
        return Some(*entry);
    }
    for path in runtime::paths("WebView2Loader.dll") {
        let lib = LoadLibraryExW(
            w(&path.to_string_lossy()).as_ptr(),
            null_mut(),
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        if !lib.is_null() {
            if let Some(entry) = GetProcAddress(
                lib,
                c"CreateCoreWebView2EnvironmentWithOptions".as_ptr().cast(),
            ) {
                let entry =
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, Create>(entry);
                let _ = ENTRY.set(entry);
                return Some(entry);
            }
            FreeLibrary(lib);
        }
    }
    None
}
pub struct Web {
    stop: Arc<AtomicBool>,
    pending: Receiver<Controller>,
    controller: Option<Controller>,
    events: Receiver<String>,
    since: Instant,
    pub playing: bool,
    rect: Box4,
}
impl Drop for Web {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}
impl Web {
    pub unsafe fn home(parent: HWND, base: &str, rect: Box4) -> Option<Self> {
        Self::open(parent, base, rect, false)
    }
    pub unsafe fn open(parent: HWND, base: &str, rect: Box4, seerr: bool) -> Option<Self> {
        let create = loader()?;
        let stop = Arc::new(AtomicBool::new(false));
        let (ev, events) = channel();
        #[cfg(test)]
        let url = if base == "fixture" {
            format!(
                "{}/web/index.html",
                serve("test", stop.clone(), ev.clone())?
            )
        } else {
            home_url(base)
        };
        #[cfg(not(test))]
        let url = home_url(base);
        let url = if seerr
            || base.contains("/web/index.html#/details?id=")
            || base.ends_with("/web/index.html#/dashboard")
        {
            base.to_string()
        } else {
            url
        };
        let (tx, pending) = channel();
        let cancelled = stop.clone();
        std::env::var_os("LOCALAPPDATA")?;
        let folder = hub::root().join(if seerr { "SeerrWeb" } else { "JellyfinWeb" });
        let callback = handler(move |hr, env| {
            if hr < 0 || env.is_null() || cancelled.load(Ordering::SeqCst) {
                let _ = ev.send("/failed".into());
                return;
            }
            let result = ev.clone();
            let cb = handler(move |hr, p| {
                if hr < 0 || p.is_null() {
                    let _ = result.send("/failed".into());
                    return;
                }
                method!(p, 1, unsafe extern "system" fn(P) -> u32)(p);
                let controller = Controller(p);
                if cancelled.load(Ordering::SeqCst) {
                    return;
                }
                let mut core = null_mut();
                if method!(p, 25, unsafe extern "system" fn(P, *mut P) -> i32)(p, &mut core) < 0
                    || core.is_null()
                {
                    return;
                }
                set_bounds(p, rect);
                method!(p, 4, unsafe extern "system" fn(P, i32) -> i32)(p, 1);
                method!(core, 5, unsafe extern "system" fn(P, *const u16) -> i32)(
                    core,
                    w(&url).as_ptr(),
                );
                release(core);
                let _ = tx.send(controller);
            });
            let status = method!(
                env,
                3,
                unsafe extern "system" fn(P, HWND, *mut Handler) -> i32
            )(env, parent, cb);
            discard(cb);
            if status < 0 {
                let _ = ev.send("/failed".into());
            }
        });
        let web = Self {
            stop,
            pending,
            controller: None,
            events,
            since: Instant::now(),
            playing: false,
            rect,
        };
        let hr = create(
            null(),
            w(&folder.to_string_lossy()).as_ptr(),
            null_mut(),
            callback,
        );
        discard(callback);
        if hr < 0 {
            None
        } else {
            Some(web)
        }
    }
    pub unsafe fn tick(&mut self, rect: Box4) -> bool {
        if let Ok(controller) = self.pending.try_recv() {
            self.controller = Some(controller);
            self.rect = [0; 4]
        }
        let rect = rect.map(scale::px);
        if rect != self.rect {
            self.rect = rect;
            if let Some(c) = &self.controller {
                set_bounds(c.0, rect)
            }
        }
        for event in self.events.try_iter() {
            match event.as_str() {
                "/playing" if !self.playing => {
                    self.playing = true;
                    self.since = Instant::now()
                }
                "/end" | "/failed" => return false,
                _ => {}
            }
        }
        self.controller.is_some() || self.since.elapsed().as_secs() < 20
    }
}
unsafe fn set_bounds(c: P, [x, y, a, b]: Box4) {
    method!(c, 6, unsafe extern "system" fn(P, RECT) -> i32)(
        c,
        RECT {
            left: x,
            top: y,
            right: x + a,
            bottom: y + b,
        },
    );
}
#[test]
fn web_host() {
    unsafe {
        use windows_sys::Win32::System::Com::*;
        assert!(CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0);
        let h = CreateWindowExW(
            0,
            w("STATIC").as_ptr(),
            null(),
            WS_POPUP,
            0,
            0,
            900,
            610,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        assert!(!h.is_null());
        let r = [12, 24, 540, 320];
        let mut web = Web::home(h, "fixture", r).expect("WebView2 unavailable");
        let start = Instant::now();
        while start.elapsed().as_secs() < 10 && !web.playing {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            if !web.tick(r) {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(web.controller.is_some());
        assert!(
            web.playing,
            "No signal received from local WebView2 fixture"
        );
        drop(web);
        DestroyWindow(h);
        CoUninitialize();
    }
}
