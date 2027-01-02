use super::*;
use std::{
    ffi::c_void,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
pub const SESSION_EXPIRED: &str = "Your Jellyfin session expired. Please sign in again.";
pub const CANCELLED: &str = "Load cancelled.";
use windows_sys::Win32::Networking::WinHttp::*;
struct Handle(*mut c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
// Bound active network work across page changes, with a reserved playback lane.
struct Permit(&'static std::sync::atomic::AtomicUsize);
impl Drop for Permit {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}
static GENERAL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static REPORTS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static DOWNLOADS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
// shortcut: an abandoned artwork request holds its place until the server
// replies or times out; close its WinHTTP handle if 16 proves too few.
static ARTWORK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
fn try_permit(counter: &'static std::sync::atomic::AtomicUsize, max: usize) -> Option<Permit> {
    counter
        .try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
            (n < max).then_some(n + 1)
        })
        .ok()
        .map(|_| Permit(counter))
}
fn request_permit(api: &Api, path: &str, class: u8, asset: bool) -> Res<Permit> {
    let (counter, max) = if asset {
        (&DOWNLOADS, 2)
    } else if class == 2 {
        (&REPORTS, 3)
    } else if class == 1 || path.contains("/Images/") {
        (&ARTWORK, 16)
    } else {
        (&GENERAL, 8)
    };
    let start = std::time::Instant::now();
    loop {
        if api.cancelled() {
            return Err(CANCELLED.into());
        }
        if let Some(p) = try_permit(counter, max) {
            return Ok(p);
        }
        if start.elapsed().as_secs() >= 5 {
            return Err("Network queue busy. Please retry.".into());
        }
        thread::sleep(std::time::Duration::from_millis(25));
    }
}
#[test]
fn foundation_request_permit_limit() {
    static TEST: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let a = try_permit(&TEST, 2).unwrap();
    let b = try_permit(&TEST, 2).unwrap();
    assert!(try_permit(&TEST, 2).is_none());
    drop(a);
    assert!(try_permit(&TEST, 2).is_some());
    drop(b);
    assert_eq!(TEST.load(Ordering::Acquire), 0);
}
// WinHTTP sessions are thread-safe. Reuse a small fixed set, separated by
// proxy policy and timeout class. Request handles retain their own headers.
fn pooled_session(mode: u32, class: u8) -> Res<*mut c_void> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static POOL: OnceLock<Mutex<HashMap<(u32, u8), usize>>> = OnceLock::new();
    let mut pool = POOL.get_or_init(Default::default).lock().unwrap();
    if let Some(&raw) = pool.get(&(mode, class)) {
        return Ok(raw as *mut c_void);
    }
    unsafe {
        let session = handle(WinHttpOpen(
            w(concat!("Fynvi/", env!("CARGO_PKG_VERSION"))).as_ptr(),
            mode,
            null(),
            null(),
            0,
        ))?;
        let (resolve, connect, send, receive) = match class {
            1 => (2000, 2500, 3000, 4000),
            2 => (1500, 2000, 2000, 3000),
            _ => (5000, 5000, 10000, 18000),
        };
        if WinHttpSetTimeouts(session.0, resolve, connect, send, receive) == 0 {
            return Err(fail());
        }
        let raw = session.0;
        pool.insert((mode, class), raw as usize);
        std::mem::forget(session); // Process-lifetime pool, OS releases at exit.
        Ok(raw)
    }
}

fn fail() -> String {
    fynvi_core::net::transport_error(std::io::Error::last_os_error().raw_os_error().unwrap_or(0))
}
fn handle(p: *mut c_void) -> Res<Handle> {
    if p.is_null() {
        Err(fail())
    } else {
        Ok(Handle(p))
    }
}
pub use fynvi_core::{enc, normalize, parse};
#[derive(Clone, Default)]
pub struct Api {
    pub base: String,
    pub user: String,
    pub token: String,
    pub device: String,
    pub expired: Arc<AtomicBool>,
    pub proxy: bool,
    pub cancel: Option<Arc<AtomicBool>>,
}
impl Api {
    pub fn is_expired(&self) -> bool {
        self.expired.load(Ordering::Acquire)
    }
    pub fn cancelled(&self) -> bool {
        self.cancel
            .as_ref()
            .is_some_and(|c| c.load(Ordering::Acquire))
    }
    pub fn connection_test(base: &str, proxy: bool) -> Res<()> {
        let api = Self {
            base: normalize(base)?,
            proxy,
            ..Default::default()
        };
        let v = api.get("/System/Info/Public")?;
        if v["Version"].is_string() && v["ServerName"].is_string() {
            Ok(())
        } else {
            Err("The address did not return Jellyfin server information.".into())
        }
    }
    pub fn list(&self, path: &str) -> Vec<Value> {
        self.list_checked(path).unwrap_or_default()
    }
    pub fn list_checked(&self, path: &str) -> Res<Vec<Value>> {
        let v = self.get(path)?;
        v["Items"]
            .as_array()
            .or_else(|| v.as_array())
            .cloned()
            .ok_or_else(|| "Jellyfin returned an unexpected library response. Try again.".into())
    }
    pub fn discover(&self, seed: Option<Value>) -> Vec<Section> {
        let mut rows = vec![];
        let u = &self.user;
        for (name,query) in [
        ("Recently released","IncludeItemTypes=Movie,Series&SortBy=PremiereDate&SortOrder=Descending"),
("Hidden gems","IncludeItemTypes=Movie&IsPlayed=false&MinCommunityRating=7&SortBy=Random"),
("New episodes","IncludeItemTypes=Episode&IsPlayed=false&SortBy=DateCreated&SortOrder=Descending"),
        ("Recently added movies","IncludeItemTypes=Movie&SortBy=DateCreated&SortOrder=Descending"),
        ("Recently added series","IncludeItemTypes=Series&SortBy=DateCreated&SortOrder=Descending"),
        ("Rediscover favourites","IncludeItemTypes=Movie,Series&Filters=IsFavorite&SortBy=DatePlayed&SortOrder=Ascending")]{
            let items=self.list(&format!("/Items?UserId={u}&Recursive=true&Limit=24&EnableUserData=true&Fields=Overview,Genres,ItemCounts,MediaStreams,Studios,LocalTrailerCount&{query}"));
            if !items.is_empty(){rows.push((name.into(),items));}
        }
        // Mix the current resume item with a second, distinct recent title.
        let history=self.list(&format!("/Items?UserId={u}&Recursive=true&IncludeItemTypes=Movie,Episode&IsPlayed=true&SortBy=DatePlayed&SortOrder=Descending&Limit=16"));
        let mut seen = std::collections::HashSet::new();
        let mut suggestions = std::collections::HashSet::new();
        let mut used = 0;
        for v in seed.into_iter().chain(history) {
            let (id, name) = if txt(&v, "SeriesId").is_empty() {
                (txt(&v, "Id"), txt(&v, "Name"))
            } else {
                (txt(&v, "SeriesId"), txt(&v, "SeriesName"))
            };
            if id.is_empty() || name.is_empty() || !seen.insert(id.to_owned()) {
                continue;
            }
            if seen.len() > 2 || self.cancelled() {
                break;
            }
            let mut items=self.list(&format!("/Items/{}/Similar?UserId={u}&Limit=18&EnableUserData=true&Fields=Overview,Genres,ItemCounts,MediaStreams",enc(id)));
            items.retain(|x| {
                let other = txt(x, "Id");
                !other.is_empty()
                    && other != id
                    && x["UserData"]["Played"] != true
                    && num(&x["UserData"], "PlaybackPositionTicks") == 0
                    && suggestions.insert(other.to_owned())
            });
            if !items.is_empty() {
                rows.insert(used, (format!("Because you watched {name}"), items));
                used += 1;
            }
        }
        rows
    }
    pub fn auth(&self) -> String {
        format!(
            r#"MediaBrowser Client="Fynvi", Device="Windows", DeviceId="{}", Version="{}", Token="{}""#,
            self.device,
            env!("CARGO_PKG_VERSION"),
            self.token
        )
    }
    pub fn raw(&self, path: &str, body: Option<Value>) -> Res<Vec<u8>> {
        self.request(path, if body.is_some() { "POST" } else { "GET" }, body)
    }
    pub fn request(&self, path: &str, verb: &str, body: Option<Value>) -> Res<Vec<u8>> {
        self.request_inner(path, verb, body, true, None, None)
    }
    pub fn public_get(path: &str) -> Res<Vec<u8>> {
        let api = Self {
            base: "https://api.github.com".into(),
            ..Default::default()
        };
        api.request_inner(path, "GET", None, false, None, None)
    }
    pub(crate) fn online_image(path: &str, cancel: Option<Arc<AtomicBool>>) -> Res<Vec<u8>> {
        let api = Self {
            base: "https://image.tmdb.org".into(),
            cancel,
            ..Default::default()
        };
        api.request_inner(
            path,
            "GET",
            None,
            false,
            Some("Accept: image/jpeg\r\n"),
            None,
        )
    }
    pub(crate) fn release_asset(path: &str, progress: &dyn Fn(usize)) -> Res<Vec<u8>> {
        let api = Self {
            base: "https://github.com".into(),
            ..Default::default()
        };
        api.request_inner(path, "GET", None, false, None, Some(progress))
    }
    pub(crate) fn service(&self, path: &str, headers: &str, body: Option<Value>) -> Res<Value> {
        let b = self.request_inner(
            path,
            if body.is_some() { "POST" } else { "GET" },
            body,
            false,
            Some(headers),
            None,
        )?;
        if b.is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_slice(&b).map_err(|_| "Unexpected service response".into())
    }
    fn request_inner(
        &self,
        path: &str,
        verb: &str,
        body: Option<Value>,
        auth: bool,
        headers: Option<&str>,
        progress: Option<&dyn Fn(usize)>,
    ) -> Res<Vec<u8>> {
        let first = self.attempt(path, verb, body.clone(), auth, headers, progress);
        match first {
            // A release download reports progress and has its own retry button.
            Err(e) if progress.is_none() && fynvi_core::net::may_retry(verb, &e) => {
                self.attempt(path, verb, body, auth, headers, progress)
            }
            result => result,
        }
    }
    fn attempt(
        &self,
        path: &str,
        verb: &str,
        body: Option<Value>,
        auth: bool,
        headers: Option<&str>,
        progress: Option<&dyn Fn(usize)>,
    ) -> Res<Vec<u8>> {
        if self.cancelled() {
            return Err(CANCELLED.into());
        }
        if auth && self.is_expired() {
            return Err(SESSION_EXPIRED.into());
        }
        unsafe {
            let (host, port, prefix, ssl) = parse(&self.base)?;
            let class = if path.contains("/RemoteImages?") || self.base == "https://image.tmdb.org"
            {
                1
            } else if path.starts_with("/Sessions/Playing") {
                2
            } else {
                0
            };
            let mode = if auth && !self.proxy {
                WINHTTP_ACCESS_TYPE_NO_PROXY
            } else {
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY
            };
            let asset = headers.is_none()
                && !auth
                && self.base == "https://github.com"
                && path.starts_with("/Eggbert76/Fynvi-Jellyfin/releases/download/");
            let _permit = request_permit(self, path, class, asset)?;
            let s = pooled_session(mode, class)?;
            let started = std::time::Instant::now();
            let connect_host = if host.contains(':') {
                format!("[{host}]")
            } else {
                host.to_owned()
            };
            let c = handle(WinHttpConnect(s, w(&connect_host).as_ptr(), port, 0))?;
            let r = handle(WinHttpOpenRequest(
                c.0,
                w(verb).as_ptr(),
                w(&(prefix.to_owned() + path)).as_ptr(),
                null(),
                null(),
                null(),
                if ssl { WINHTTP_FLAG_SECURE } else { 0 },
            ))?;
            // No cookies may be carried between profiles in the shared session.
            // Only public installer downloads need GitHub's HTTPS asset redirect.

            let flag = WINHTTP_DISABLE_COOKIES | if asset { 0 } else { WINHTTP_DISABLE_REDIRECTS };
            if WinHttpSetOption(
                r.0,
                WINHTTP_OPTION_DISABLE_FEATURE,
                &flag as *const _ as _,
                4,
            ) == 0
            {
                return Err(fail());
            }
            let data = body.map(|x| x.to_string()).unwrap_or_default();
            let n = data.len() as u32;
            let hdr = w(&if let Some(h) = headers {
                format!("Content-Type: application/json\r\n{h}")
            } else if auth {
                format!(
                    "Authorization: {}\r\nContent-Type: application/json\r\n",
                    self.auth()
                )
            } else {
                "Accept: application/vnd.github+json\r\n".into()
            });
            if WinHttpSendRequest(
                r.0,
                hdr.as_ptr(),
                hdr.len() as u32 - 1,
                data.as_ptr() as _,
                n,
                n,
                0,
            ) == 0
                || WinHttpReceiveResponse(r.0, null_mut()) == 0
            {
                return Err(fail());
            }
            if self.cancelled() {
                return Err(CANCELLED.into());
            }
            let mut code = 0u32;
            if WinHttpQueryHeaders(
                r.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                &mut code as *mut _ as _,
                &mut 4,
                null_mut(),
            ) == 0
            {
                return Err(fail());
            }
            if headers.is_some() && !(200..300).contains(&code) {
                return Err(format!("HTTP {code}"));
            }
            if code == 401 {
                if auth && !self.token.is_empty() {
                    self.expired.store(true, Ordering::Release);
                    crate::diagnostics::event("session_expired");
                    return Err(SESSION_EXPIRED.into());
                }
                return Err(if path == "/Users/AuthenticateByName" {
                    "Sign-in rejected. Check your username and password."
                } else {
                    "Authentication required by the server."
                }
                .into());
            }
            if code == 403 {
                return Err("Access denied by the server. Check your account permissions.".into());
            }
            if code == 407 {
                return Err("Proxy authentication required. Check Windows proxy settings.".into());
            }
            if !(200..300).contains(&code) {
                return Err(format!(
                    "Server returned HTTP {code}. Check your server address."
                ));
            }
            let mut buf = [0u8; 16384];
            let mut out = vec![];
            loop {
                if self.cancelled() {
                    return Err(CANCELLED.into());
                }
                if started.elapsed().as_secs()
                    >= if asset {
                        180
                    } else if class == 2 {
                        12
                    } else {
                        35
                    }
                {
                    return Err("Request deadline exceeded.".into());
                }
                let mut n = 0;
                if WinHttpReadData(r.0, buf.as_mut_ptr() as _, 16384, &mut n) == 0 {
                    return Err(fail());
                }
                if n == 0 {
                    break;
                }
                out.extend_from_slice(&buf[..n as usize]);
                if let Some(progress) = progress {
                    progress(out.len())
                }
                if out.len() > if asset { 64 * 1024 * 1024 } else { 24_000_000 } {
                    return Err("Response too large".into());
                }
            }
            Ok(out)
        }
    }
    pub fn get(&self, path: &str) -> Res<Value> {
        serde_json::from_slice(&self.raw(path, None)?)
            .map_err(|_| "Expected Jellyfin data. Check the server URL.".into())
    }
    #[cfg(test)]
    pub fn login(base: String, name: String, password: String) -> Res<Api> {
        Self::login_with_proxy(base, name, password, false)
    }
    pub fn login_with_proxy(base: String, name: String, password: String, proxy: bool) -> Res<Api> {
        let mut api = Api {
            base: normalize(&base)?,
            proxy,
            device: format!(
                "fynvi-{:x}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ),
            ..Default::default()
        };
        let a: Value = serde_json::from_slice(&api.raw(
            "/Users/AuthenticateByName",
            Some(json!({"Username":name.trim(),"Pw":password})),
        )?)
        .map_err(|_| "Invalid Jellyfin response")?;
        api.user = txt(&a["User"], "Id").into();
        api.token = txt(&a, "AccessToken").into();
        if [&api.user, &api.token].iter().any(|s| {
            s.is_empty()
                || !s
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        }) {
            return Err("Invalid session".into());
        }
        Ok(api)
    }
    pub fn home_with_spotlight(&self, recent: &Value) -> Res<Vec<Section>> {
        // Race the optional random sample against the normal Home requests.
        // Never swap in a late batch while someone is selecting a title.
        let (tx, rx) = channel();
        let api = self.clone();
        thread::spawn(move || {
            let items = api.list(&format!(
                "/Items?UserId={}&Recursive=true&IncludeItemTypes=Movie,Series&SortBy=Random&Limit=24&Fields=Overview,Genres,ItemCounts,RemoteTrailers,Studios,MediaStreams,LocalTrailerCount",
                api.user
            ));
            let _ = tx.send(items);
        });
        let mut rows = self.page(&Page::Home)?;
        let sample = rx
            .recv_timeout(std::time::Duration::from_millis(200))
            .unwrap_or_default();
        let latest = rows
            .iter()
            .find(|r| r.0 == "Recently added")
            .map_or(&[][..], |r| r.1.as_slice());
        let picks = choose_spotlight(sample, latest, recent);
        if !picks.is_empty() {
            rows.push(("Spotlight".into(), picks));
        }
        Ok(rows)
    }
    pub fn page(&self, page: &Page) -> Res<Vec<Section>> {
        let u = &self.user;
        let list = |path: String| self.list_checked(&path);
        let mut sections = vec![];
        match page {
            Page::Home => {
                let fields="Overview,Genres,ItemCounts,RemoteTrailers,Studios,MediaStreams,LocalTrailerCount";
                let (latest, resume, next) = thread::scope(|s| {
                    let resume=s.spawn(||list(format!("/UserItems/Resume?UserId={u}&MediaTypes=Video&Limit=18&Fields={fields}")));
                    let next = s.spawn(|| {
                        list(format!("/Shows/NextUp?UserId={u}&Limit=18&Fields={fields}"))
                    });
                    let latest=list(format!("/Items?UserId={u}&Recursive=true&IncludeItemTypes=Movie,Series&SortBy=DateCreated&SortOrder=Descending&Limit=24&Fields={fields}"));
                    (
                        latest,
                        resume.join().unwrap_or_else(|_| Err(CANCELLED.into())),
                        next.join().unwrap_or_else(|_| Err(CANCELLED.into())),
                    )
                });
                sections = home_rows(latest, resume, next)?;
            }
            Page::Browse(title, filter, start) => {
                let v=self.get(&format!("/Items?UserId={u}&Recursive=true&EnableUserData=true&Fields=Overview,Genres,ItemCounts,RemoteTrailers,Studios,MediaStreams,LocalTrailerCount&Limit=60&StartIndex={start}&{filter}"))?;
                let items = v["Items"]
                    .as_array()
                    .cloned()
                    .ok_or("Jellyfin returned an unexpected library response. Try again.")?;
                let total = v["TotalRecordCount"].as_u64().unwrap_or(0);
                sections.push((format!("{title}    /    {total}"), items))
            }
            Page::Series(id, title) => {
                let eps = list(format!(
                    "/Shows/{}/Episodes?UserId={u}&Fields=Overview,Genres,ItemCounts,RemoteTrailers,Studios,MediaStreams,LocalTrailerCount",
                    enc(id)
                ))?;
                for e in eps {
                    let label = format!("{title}    /    Season {}", num(&e, "ParentIndexNumber"));
                    if sections.last().is_none_or(|s| s.0 != label) {
                        sections.push((label, vec![]))
                    }
                    sections.last_mut().unwrap().1.push(e)
                }
            }
        }
        Ok(sections)
    }
}
#[test]
fn paths() {
    assert_eq!(
        parse("https://example.org/jellyfin").unwrap(),
        ("example.org", 443, "/jellyfin".into(), true)
    );
    assert!(parse("http://foo@bar").is_err());
    assert_eq!(
        normalize("media_box.home:8920/web/").unwrap(),
        "https://media_box.home:8920"
    );
    assert_eq!(
        parse("http://[::1]:8096/jellyfin").unwrap(),
        ("::1", 8096, "/jellyfin".into(), false)
    );
    assert!(parse("http://[not-ipv6]:80").is_err());
    assert!(parse("http://example.org:0").is_err());
    assert!(normalize("ftp://example.org").is_err());
    assert!(normalize("example.org?token=x").is_err());
    assert_eq!(enc("A & B"), "A%20%26%20B")
}

#[cfg(test)]
fn spotlight_picks(sample: Vec<Value>, latest: &[Value]) -> Vec<Value> {
    choose_spotlight(sample, latest, &Value::Null)
}
fn choose_spotlight(mut sample: Vec<Value>, latest: &[Value], recent: &Value) -> Vec<Value> {
    use std::hash::{BuildHasher, RandomState};
    let mut seen = std::collections::HashSet::new();
    let mut fresh = |v: &Value| {
        let id = txt(v, "Id");
        matches!(txt(v, "Type"), "Movie" | "Series") && !id.is_empty() && seen.insert(id.to_owned())
    };
    sample.retain(&mut fresh);
    // Also shuffle locally for servers that ignore SortBy=Random.
    let order = RandomState::new();
    let rank = |v: &Value| order.hash_one(txt(v, "Id"));
    sample.sort_by_cached_key(rank);
    if sample.len() < 7 || recent.is_array() {
        let mut fallback: Vec<_> = latest.iter().filter(|v| fresh(v)).cloned().collect();
        fallback.sort_by_cached_key(rank);
        sample.extend(fallback);
    }
    if let Some(ids) = recent.as_array() {
        sample.sort_by_key(|v| {
            ids.iter()
                .position(|id| id == &v["Id"])
                .map_or(0, |i| ids.len() - i)
        });
    }
    sample.truncate(7);
    sample
}

#[test]
fn spotlight_draws_unique_titles_without_reordering_recent_items() {
    let latest: Vec<_> = (0..24)
        .map(|i| json!({"Id":i.to_string(),"Type":"Movie"}))
        .collect();
    let before = latest.clone();
    let show = json!({"Id":"older","Type":"Series"});
    let picks = spotlight_picks(
        vec![
            show.clone(),
            show.clone(),
            json!({"Type":"Episode","Id":"ep"}),
        ],
        &latest,
    );
    assert_eq!(picks[0], show);
    assert_eq!(picks.len(), 7);
    assert_eq!(
        picks
            .iter()
            .map(|v| txt(v, "Id"))
            .collect::<std::collections::HashSet<_>>()
            .len(),
        7
    );
    assert_eq!(spotlight_picks(vec![], &latest).len(), 7);
    assert_eq!(spotlight_picks(vec![], &latest[..2]).len(), 2);
    assert_eq!(latest, before);
}

fn clean_home(rows: &mut Vec<Section>) {
    let mut seen = std::collections::HashSet::new();
    for (name, items) in rows.iter_mut() {
        if name == "Next up" || name == "Continue watching" {
            items.retain(|v| seen.insert(txt(v, "Id").to_owned()));
        }
    }
    rows.retain(|s| !s.1.is_empty());
}
#[test]
fn auth_and_ipv6_fixture() {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    let listener = TcpListener::bind("[::1]:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let worker = thread::spawn(move || {
        for (path, status, response) in [
            (
                "/System/Info/Public",
                "200 OK",
                r#"{"Version":"10.11.0","ServerName":"fixture"}"#,
            ),
            ("/Users/Me", "401 Unauthorized", "{}"),
            ("/Users/AuthenticateByName", "401 Unauthorized", "{}"),
            ("/Users/Me", "403 Forbidden", "{}"),
        ] {
            let (mut s, _) = listener.accept().unwrap();
            s.set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .unwrap();
            let mut reader = BufReader::new(&s);
            let mut hdr = String::new();
            while !hdr.ends_with("\r\n\r\n") {
                assert!(reader.read_line(&mut hdr).unwrap() > 0);
            }
            assert_eq!(hdr.split_whitespace().nth(1), Some(path));
            // Drain the login POST before closing, otherwise Windows can reset
            // the connection before the client receives the 401 response.
            let len = hdr
                .lines()
                .filter_map(|line| line.split_once(':'))
                .find(|(name, _)| name.eq_ignore_ascii_case("Content-Length"))
                .map_or(0, |(_, value)| value.trim().parse::<usize>().unwrap());
            assert!(len < 16384);
            reader.read_exact(&mut vec![0; len]).unwrap();
            write!(s,"HTTP/1.1 {status}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{response}",response.len()).unwrap();
        }
    });
    Api::connection_test(&base, false).unwrap();
    let api = Api {
        base: base.clone(),
        token: "fixture".into(),
        ..Default::default()
    };
    let clone = api.clone();
    assert_eq!(api.get("/Users/Me").unwrap_err(), SESSION_EXPIRED);
    assert!(clone.is_expired());
    // An expired clone must not issue another HTTP request.
    assert_eq!(clone.get("/Users/Me").unwrap_err(), SESSION_EXPIRED);
    let err = Api::login(base.clone(), "fixture".into(), "bad".into())
        .err()
        .unwrap();
    assert!(err.contains("username and password"));
    let fresh = Api {
        base,
        token: "fixture".into(),
        ..Default::default()
    };
    assert!(fresh
        .get("/Users/Me")
        .unwrap_err()
        .contains("Access denied"));
    assert!(!fresh.is_expired());
    worker.join().unwrap();
}
#[test]
fn cancelled_requests() {
    let api = Api {
        base: "http://invalid.invalid".into(),
        cancel: Some(Arc::new(AtomicBool::new(true))),
        ..Default::default()
    };
    assert_eq!(api.get("/Items").unwrap_err(), CANCELLED);
}
#[test]
fn separate_rows() {
    let a = json!({"Id":"1"});
    let b = json!({"Id":"2"});
    let mut rows = vec![
        ("Continue watching".into(), vec![a.clone()]),
        ("Next up".into(), vec![a, b.clone()]),
    ];
    clean_home(&mut rows);
    assert_eq!(rows[1].1, vec![b]);
}

#[test]
fn spotlight_favours_unseen() {
    let list: Vec<_> = (0..14)
        .map(|i| json!({"Id":i.to_string(),"Type":"Series"}))
        .collect();
    let old = json!(["0", "1", "2", "3", "4", "5", "6"]);
    let fresh = choose_spotlight(list, &[], &old);
    assert_eq!(fresh.len(), 7);
    assert!(fresh
        .iter()
        .all(|v| !old.as_array().unwrap().contains(&v["Id"])));
}
fn home_rows(
    latest: Res<Vec<Value>>,
    resume: Res<Vec<Value>>,
    next: Res<Vec<Value>>,
) -> Res<Vec<Section>> {
    let mut rows = vec![];
    let latest = latest?;
    for (label, result) in [("Continue watching", resume), ("Next up", next)] {
        let items = result?;
        if !items.is_empty() {
            rows.push((label.into(), items));
        }
    }
    rows.push(("Recently added".into(), latest));
    clean_home(&mut rows);
    Ok(rows)
}
#[test]
fn foundation_home_requires_complete_rows() {
    assert!(home_rows(Ok(vec![]), Err("offline".into()), Ok(vec![])).is_err());
    let rows = home_rows(
        Ok(vec![json!({"Id":"one","Type":"Movie"})]),
        Ok(vec![]),
        Ok(vec![]),
    )
    .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0, "Recently added");
}

#[test]
fn refinement_malformed_library_is_not_empty() {
    use std::io::{BufRead, BufReader, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let api = Api {
        base: format!("http://{}", listener.local_addr().unwrap()),
        ..Default::default()
    };
    let worker = thread::spawn(move || {
        for body in [
            r#"{"Status":"Unavailable"}"#,
            r#"{"Items":[],"TotalRecordCount":0}"#,
        ] {
            let (mut socket, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(&socket);
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                    break;
                }
            }
            drop(reader);
            write!(
                socket,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            )
            .unwrap();
        }
    });
    let page = Page::Browse("Movies".into(), "IncludeItemTypes=Movie".into(), 0);
    let malformed = api.page(&page);
    let empty = api.page(&page);
    worker.join().unwrap();
    assert!(malformed.is_err());
    assert!(empty.unwrap()[0].1.is_empty());
}

#[test]
fn engine_dropped_timed_out_and_expired_requests() {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::time::{Duration, Instant};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let api = Api {
        base: format!("http://{}", listener.local_addr().unwrap()),
        token: "fixture".into(),
        ..Default::default()
    };
    let seen = Arc::new(std::sync::Mutex::new(vec![]));
    let log = seen.clone();
    thread::spawn(move || {
        let mut held = vec![];
        for socket in listener.incoming() {
            let mut s = socket.unwrap();
            let mut reader = BufReader::new(s.try_clone().unwrap());
            let mut head = String::new();
            while !head.ends_with("\r\n\r\n") {
                if reader.read_line(&mut head).unwrap() == 0 {
                    break;
                }
            }
            let len = head
                .lines()
                .filter_map(|line| line.split_once(':'))
                .find(|(name, _)| name.eq_ignore_ascii_case("Content-Length"))
                .map_or(0, |(_, value)| value.trim().parse::<usize>().unwrap());
            reader.read_exact(&mut vec![0; len]).unwrap();
            let path = head.split_whitespace().nth(1).unwrap_or("").to_owned();
            let earlier = {
                let mut log = log.lock().unwrap();
                log.push(path.clone());
                log.iter().filter(|p| **p == path).count() - 1
            };
            let (status, body) = match path.as_str() {
                "/once" if earlier > 0 => ("200 OK", r#"{"ok":true}"#),
                "/expired" => ("401 Unauthorized", "{}"),
                "/Items/1/RemoteImages?slow" => {
                    held.push(s); // Keep the connection open without replying.
                    continue;
                }
                _ => continue, // Close without replying.
            };
            write!(
                s,
                "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    let count = |path: &str| seen.lock().unwrap().iter().filter(|p| *p == path).count();
    // One dropped reply is invisible; a second one is reported, not looped.
    assert_eq!(api.get("/once").unwrap()["ok"], true);
    assert_eq!(count("/once"), 2);
    assert_eq!(api.get("/down").unwrap_err(), fynvi_core::net::DROPPED);
    assert_eq!(count("/down"), 2);
    // A write may have been applied, so it is sent once only.
    assert!(api.raw("/write", Some(json!({}))).is_err());
    assert_eq!(count("/write"), 1);
    // Timeouts are reported after one wait. Windows ends this 4 s limit anywhere
    // from 4 to over 8 s, so the count below proves there was no repeat and the
    // clock only rules out the ordinary 18 s limit.
    let start = Instant::now();
    let slow = "/Items/1/RemoteImages?slow";
    assert_ne!(api.get(slow).unwrap_err(), fynvi_core::net::DROPPED);
    assert!(start.elapsed() < Duration::from_secs(15));
    assert_eq!(count(slow), 1);
    assert_eq!(api.get("/expired").unwrap_err(), SESSION_EXPIRED);
    assert_eq!(api.get("/expired").unwrap_err(), SESSION_EXPIRED);
    assert_eq!(count("/expired"), 1);
}
