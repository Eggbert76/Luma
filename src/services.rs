use super::*;
use std::{
    fs,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
const AUTH: &str = "https://auth.trakt.tv";
const TRAKT: &str = "https://api.trakt.tv";
pub type Menu = Vec<(String, Act)>;
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
fn path(api: &Api) -> std::path::PathBuf {
    hub::root().join(format!("connections-{}.bin", hub::key(api)))
}
fn read_keys(api: &Api) -> Value {
    fs::read(path(api))
        .ok()
        .and_then(|b| session::protect(b, false))
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(json!({}))
}
static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn write(api: &Api, v: &Value) -> Res<()> {
    let b =
        session::protect(v.to_string().into_bytes(), true).ok_or("Windows encryption failed")?;
    let file = path(api);
    fs::create_dir_all(hub::root())
        .and_then(|_| session::atomic_write(&file, &b))
        .map_err(|_| "Could not save connection".into())
}
fn valid(s: &str) -> bool {
    !s.is_empty() && s.len() <= 1024 && s.bytes().all(|c| c.is_ascii_graphic())
}
pub fn save(api: &Api, k: &str, value: &str, url: &str) -> Res<()> {
    let _guard = LOCK.lock().unwrap();
    let mut v = read_keys(api);
    if !value.is_empty() && !valid(value) {
        return Err("Check the value and remove spaces.".into());
    }
    if k == "seerr_key" {
        if !value.is_empty() && parse(url).is_err() {
            return Err("Configure the Seerr server first.".into());
        }
        v["origin"] = json!(url);
    } else {
        v["token"] = Value::Null;
    }
    v[k] = json!(value);
    write(api, &v)
}
fn call(base: &str, path: &str, headers: &str, body: Option<Value>) -> Res<Value> {
    Api {
        base: base.into(),
        proxy: true,
        ..Default::default()
    }
    .service(path, headers, body)
}
fn oauth(keys: &Value, route: &str, mut body: Value) -> Res<Value> {
    let id = txt(keys, "trakt_id");
    if !valid(id) {
        return Err("Add your Trakt client ID in Integrations.".into());
    }
    body["client_id"] = json!(id);
    if route != "/oauth/device/code" && valid(txt(keys, "trakt_secret")) {
        body["client_secret"] = keys["trakt_secret"].clone()
    }
    call(AUTH, route, "", Some(body))
}
fn store_token(api: &Api, old: &Value, token: Value) -> Res<()> {
    if !valid(txt(&token, "access_token")) {
        return Err("Invalid Trakt response".into());
    }
    let _lock = LOCK.lock().unwrap();
    let mut keys = read_keys(api);
    if keys["trakt_id"] != old["trakt_id"]
        || keys["token"] != old["token"]
        || keys["trakt_secret"] != old["trakt_secret"]
    {
        return Err("Account changed".into());
    }
    keys["token"] = token;
    write(api, &keys)
}
fn device(
    api: &Api,
    tx: &Sender<Msg>,
    serial: u64,
    stop: &std::sync::atomic::AtomicBool,
) -> Res<String> {
    let keys = read_keys(api);
    let code = oauth(&keys, "/oauth/device/code", json!({}))?;
    let url = txt(&code, "verification_url");
    if ![
        "https://auth.trakt.tv/activate",
        "https://trakt.tv/activate",
    ]
    .contains(&url.trim_end_matches('/'))
        || !valid(txt(&code, "user_code"))
        || !valid(txt(&code, "device_code"))
    {
        return Err("Invalid activation code".into());
    }
    let _ = tx.send(Msg::Link(
        serial,
        format!("{}   ·   {}", url, txt(&code, "user_code")),
    ));
    let start = Instant::now();
    let mut wait = num(&code, "interval").clamp(5, 60) as u64;
    let expiry = num(&code, "expires_in").clamp(1, 1800) as u64;
    loop {
        thread::sleep(Duration::from_secs(wait));
        if stop.load(std::sync::atomic::Ordering::Acquire) || start.elapsed().as_secs() >= expiry {
            return Err("Link expired. Connect again.".into());
        }
        match oauth(
            &keys,
            "/oauth/device/token",
            json!({"code":code["device_code"]}),
        ) {
            Ok(token) => {
                if !stop.load(std::sync::atomic::Ordering::Acquire) {
                    store_token(api, &keys, token)?;
                }
                return Ok("Trakt connected".into());
            }
            Err(e) if e == "HTTP 400" => continue,
            Err(e) if e == "HTTP 429" => wait = (wait + 5).min(90),
            Err(e) => return Err(format!("Trakt link failed · {e}")),
        }
    }
}
fn trakt(api: &Api, path: &str, body: Option<Value>) -> Res<Value> {
    static REFRESH: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let guard = REFRESH.lock().unwrap();
    let keys = read_keys(api);
    let mut token = keys["token"].clone();
    let id = txt(&keys, "trakt_id");
    if !valid(id) || !valid(txt(&token, "access_token")) {
        return Err("Connect Trakt in Settings first.".into());
    }
    if num(&token, "created_at").saturating_add(num(&token, "expires_in")) < now() + 120 {
        token = oauth(
            &keys,
            "/oauth/token",
            json!({"refresh_token":token["refresh_token"],"grant_type":"refresh_token","redirect_uri":"urn:ietf:wg:oauth:2.0:oob"}),
        )?;
        store_token(api, &keys, token.clone())?;
    }
    drop(guard);
    call(
        TRAKT,
        path,
        &format!(
            "trakt-api-version: 2\r\ntrakt-api-key: {id}\r\nAuthorization: Bearer {}\r\n",
            txt(&token, "access_token")
        ),
        body,
    )
}
fn seerr(api: &Api, url: &str, path: &str, body: Option<Value>) -> Res<Value> {
    let keys = read_keys(api);
    let key = txt(&keys, "seerr_key");
    if !valid(key) || url.is_empty() || keys["origin"] != url {
        return Err("Set a Seerr URL and API key in Integrations.".into());
    }
    call(
        url.trim_end_matches('/'),
        &format!("/api/v1{path}"),
        &format!("X-Api-Key: {key}\r\n"),
        body,
    )
}
pub fn poster(api: &Api, url: &str, id: &str) -> Option<String> {
    let m = api
        .get(&format!("/Users/{}/Items/{}", api.user, enc(id)))
        .ok()?;
    let kind = if m["Type"] == "Series" { "tv" } else { "movie" };
    let n = ids(&m)["tmdb"].as_u64()?;
    let media = seerr(api, url, &format!("/{kind}/{n}"), None).ok()?;
    let path = txt(&media, "posterPath").strip_prefix('/')?;
    if !path.ends_with(".jpg")
        || !path
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
    {
        return None;
    }
    Some(format!("https://image.tmdb.org/t/p/w500/{path}"))
}
fn action(k: &'static str, v: Value) -> Act {
    Act::Service(k, v)
}
fn catalogue(data: &Value, requests: bool) -> Menu {
    data["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let m = if requests { &r["media"] } else { r };
            let kind = txt(m, "mediaType");
            if !matches!(kind, "movie" | "tv") {
                return None;
            }
            let id = num(m, if requests { "tmdbId" } else { "id" });
            if id <= 0 {
                return None;
            }
            let mut title = txt(m, if kind == "tv" { "name" } else { "title" }).to_string();
            if title.is_empty() {
                title = format!("{} #{id}", if kind == "tv" { "Series" } else { "Movie" })
            }
            let status = if requests {
                match num(r, "status") {
                    1 => "Pending",
                    2 => "Approved",
                    3 => "Declined",
                    4 => "Failed",
                    _ => "Request",
                }
            } else {
                match num(&m["mediaInfo"], "status") {
                    2 => "Pending",
                    3 => "Processing",
                    4 => "Partial",
                    5 => "Available",
                    _ => {
                        if kind == "tv" {
                            "TV"
                        } else {
                            "Film"
                        }
                    }
                }
            };
            Some((
                format!("{status}   ·   {title}"),
                action("inspect", json!({"kind":kind,"id":id,"title":title})),
            ))
        })
        .collect()
}
fn find(api: &Api, v: &Value) -> Res<Option<Value>> {
    let kind = if v["kind"] == "tv" { "Series" } else { "Movie" };
    let list=api.get(&format!("/Items?UserId={}&IncludeItemTypes={kind}&Recursive=true&AnyProviderIdEquals=tmdb.{}&Fields=ProviderIds,Overview&Limit=5",api.user,num(v,"id")))?;
    Ok(list["Items"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|m| txt(&m["ProviderIds"], "Tmdb") == num(v, "id").to_string())
        .cloned())
}
pub enum Reply {
    Menu(Menu),
    Open(Value),
    Text(String),
}
fn browse(api: &Api, url: &str, k: &str, v: Value) -> Res<Reply> {
    let menu = match k {
        "trend" | "requests" | "query" => {
            let path = match k {
                "trend" => "/discover/trending".into(),
                "requests" => "/request?take=20&skip=0&sort=added".into(),
                _ => format!("/search?query={}", enc(v.as_str().unwrap_or_default())),
            };
            catalogue(&seerr(api, url, &path, None)?, k == "requests")
        }
        "inspect" => {
            if let Some(item) = find(api, &v)? {
                return Ok(Reply::Open(item));
            }
            let kind = txt(&v, "kind");
            let m = seerr(api, url, &format!("/{kind}/{}", num(&v, "id")), None)?;
            let title = txt(&m, if kind == "tv" { "name" } else { "title" });
            let status = num(&m["mediaInfo"], "status");
            if matches!(status, 2 | 3 | 5) {
                return Ok(Reply::Text(format!(
                    "{} · {title}",
                    match status {
                        2 => "Pending",
                        3 => "Processing",
                        _ => "Available in Seerr",
                    }
                )));
            }
            if kind == "tv" {
                m["seasons"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|s| {
                        let n = s["seasonNumber"].as_i64()?;
                        if n < 1 {
                            return None;
                        }
                        let mut data = v.clone();
                        data["season"] = json!(n);
                        data["title"] = json!(title);
                        Some((
                            format!("Request season {n} · {title}"),
                            action("confirm", data),
                        ))
                    })
                    .collect()
            } else {
                vec![(format!("Request film · {title}"), action("confirm", v))]
            }
        }
        "request" => {
            let mut body = json!({"mediaId":v["id"],"mediaType":v["kind"]});
            if v["kind"] == "tv" {
                body["seasons"] = json!([v["season"]]);
            }
            seerr(api, url, "/request", Some(body))?;
            return Ok(Reply::Text("Request sent to Seerr".into()));
        }
        "watchlist" | "movies" | "shows" => {
            let path = match k {
                "watchlist" => "/sync/watchlist?limit=40",
                "movies" => "/recommendations/movies?limit=30",
                _ => "/recommendations/shows?limit=30",
            };
            let data = trakt(api, path, None)?;
            data.as_array()
                .into_iter()
                .flatten()
                .filter_map(|r| {
                    let (m, kind) = if r["movie"].is_object() {
                        (&r["movie"], "movie")
                    } else if r["show"].is_object() {
                        (&r["show"], "tv")
                    } else if k == "shows" {
                        (r, "tv")
                    } else {
                        (r, "movie")
                    };
                    let id = m["ids"]["tmdb"].as_i64()?;
                    Some((
                        txt(m, "title").into(),
                        action("inspect", json!({"id":id,"kind":kind,"title":m["title"]})),
                    ))
                })
                .collect()
        }
        _ => return Err("Unknown service".into()),
    };
    Ok(Reply::Menu(menu))
}

#[derive(Default)]
pub struct State {
    pub serial: u64,
    pub link: String,
    pub cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub request: u64,
}
impl State {
    pub fn reset(&mut self) {
        self.cancel
            .store(true, std::sync::atomic::Ordering::Release);
        self.cancel = Default::default();
        self.link.clear();
        self.serial += 1;
        self.request += 1;
    }
}
impl Ui {
    pub unsafe fn service_action(&mut self, k: &'static str, v: Value) {
        let Some(api) = self.api.clone() else { return };
        let url = txt(&self.hub.config, "seerr").to_owned();
        let tx = self.tx.clone();
        match k {
            "connect" => {
                self.hub.services.reset();
                let s = &mut self.hub.services;
                let stop = s.cancel.clone();
                let serial = s.serial;
                s.link = "Contacting Trakt…".into();
                thread::spawn(move || {
                    let result = device(&api, &tx, serial, &stop).unwrap_or_else(|e| e);
                    let _ = tx.send(Msg::Link(serial, result));
                });
            }
            "disconnect" => {
                self.hub.services.reset();
                let _lock = LOCK.lock().unwrap();
                let mut keys = read_keys(&api);
                keys["token"] = Value::Null;
                self.hub.services.link = if write(&api, &keys).is_ok() {
                    "Disconnected locally".into()
                } else {
                    "Could not save changes".into()
                };
            }
            "seerr" => {
                let query = read(self.edits[3]);
                let mut list = vec![
                    ("Trending".into(), action("trend", Value::Null)),
                    ("Request status".into(), action("requests", Value::Null)),
                    ("Open Seerr web".into(), Act::Option(3, String::new())),
                ];
                if !query.trim().is_empty() {
                    list.insert(
                        0,
                        (format!("Search · {query}"), action("query", json!(query))),
                    );
                } else {
                    list.insert(0, ("Enter title in Search first".into(), Act::Focus));
                }
                self.choices(list)
            }
            "trakt" => self.choices(vec![
                ("Watchlist".into(), action("watchlist", Value::Null)),
                ("Recommended films".into(), action("movies", Value::Null)),
                ("Recommended shows".into(), action("shows", Value::Null)),
            ]),
            "confirm" => {
                let season = v["season"]
                    .as_i64()
                    .map_or(String::new(), |n| format!(" · Season {n}"));
                self.choices(vec![
                    ("Cancel".into(), Act::Service("cancel", Value::Null)),
                    (
                        format!("Confirm request · {}{season}", txt(&v, "title")),
                        action("request", v),
                    ),
                ]);
            }
            "cancel" => {}
            _ => {
                self.hub.services.request += 1;
                let seq = self.hub.services.request;
                let gen = self.gen;
                self.hub.fx.toast(if k == "request" {
                    "Sending request…"
                } else {
                    "Loading titles…"
                });
                thread::spawn(move || {
                    let reply = browse(&api, &url, k, v);
                    let _ = tx.send(Msg::Service(gen, seq, reply));
                });
            }
        }
    }
}
fn ids(item: &Value) -> Value {
    let mut out = json!({});
    for (name, key) in [("Tmdb", "tmdb"), ("Tvdb", "tvdb"), ("Imdb", "imdb")] {
        let val = txt(&item["ProviderIds"], name);
        if key == "imdb" && val.starts_with("tt") {
            out[key] = json!(val)
        } else if let Ok(n) = val.parse::<u64>() {
            out[key] = json!(n)
        }
    }
    out
}
pub fn scrobble(api: Api, item: Value) -> Sender<(bool, f64)> {
    let (tx, rx) = channel::<(bool, f64)>();
    thread::spawn(move || {
        let _ = rx.recv().map(|first| {
            let Ok(full) = api.get(&format!(
                "/Users/{}/Items/{}",
                api.user,
                enc(txt(&item, "Id"))
            )) else {
                return;
            };
            let mut body = json!({});
            let key = match txt(&full, "Type") {
                "Movie" => "movie",
                "Episode" => "episode",
                _ => return,
            };
            let provider = ids(&full);
            if provider == json!({}) {
                return;
            }
            body[key] = json!({"ids":provider});
            let mut previous = None;
            for (paused, p) in std::iter::once(first).chain(rx.iter()) {
                body["progress"] = json!(p.clamp(0., 100.));
                if previous != Some(paused) {
                    let _ = trakt(
                        &api,
                        if paused {
                            "/scrobble/pause"
                        } else {
                            "/scrobble/start"
                        },
                        Some(body.clone()),
                    );
                    previous = Some(paused);
                }
            }
            let _ = trakt(&api, "/scrobble/stop", Some(body));
        });
    });
    tx
}
#[test]
fn separate_credentials() {
    use std::io::{Read, Write};
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let api = Api {
        base: format!("http://{}", server.local_addr().unwrap()),
        token: "never-send-this".into(),
        ..Default::default()
    };
    let mock = thread::spawn(move || {
        let (mut stream, _) = server.accept().unwrap();
        let mut header = String::new();
        while !header.ends_with("\r\n\r\n") {
            let mut b = [0];
            stream.read_exact(&mut b).unwrap();
            header.push(b[0] as char);
        }
        stream
            .write_all(
                b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )
            .unwrap();
        header
    });
    assert_eq!(
        api.service("/api/v1/request", "X-Api-Key: demo\r\n", None)
            .unwrap_err(),
        "HTTP 401"
    );
    let h = mock.join().unwrap().to_lowercase();
    assert!(
        h.contains("x-api-key: demo")
            && !h.contains("never-send-this")
            && !h.contains("authorization:")
    );
    assert!(!api.is_expired());
}
#[test]
fn mapping() {
    let v =
        json!({"results":[{"mediaType":"tv","name":"Demo","id":4},{"mediaType":"person","id":5}]});
    let rows = catalogue(&v, false);
    assert_eq!(rows.len(), 1);
    assert!(matches!(&rows[0].1,Act::Service("inspect",v) if v["kind"]=="tv"&&v["id"]==4));
    assert_eq!(
        ids(&json!({"ProviderIds":{"Tmdb":"45","Imdb":"tt95"}})),
        json!({"tmdb":45,"imdb":"tt95"})
    );
    assert!(!valid("abc\r\nbad"));
}
