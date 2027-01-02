//! Portable application models, endpoint validation and animation physics.
use serde_json::Value;
pub mod net;
pub mod scene;

#[test]
fn portable_endpoint_contract() {
    assert_eq!(
        normalize(" jellyfin.example.org/web/ ").unwrap(),
        "https://jellyfin.example.org"
    );
    assert_eq!(
        parse("http://[::1]:8096/jellyfin").unwrap(),
        ("::1", 8096, "/jellyfin".into(), false)
    );
    assert!(parse("https://example.org?token=secret").is_err());
    assert_eq!(enc("a b/☃"), "a%20b%2F%E2%98%83");
}

#[test]
fn portable_scroll_is_rate_independent() {
    let (mut a, mut b) = (ScrollMotion::default(), ScrollMotion::default());
    let (mut p, mut q) = (0, 0);
    for _ in 0..60 {
        p = a.step(p, 1000, 1. / 60., true);
    }
    for _ in 0..165 {
        q = b.step(q, 1000, 1. / 165., true);
    }
    assert_eq!((p, q), (1000, 1000));
}
pub type Res<T> = Result<T, String>;
pub type Section = (String, Vec<Value>);
#[derive(Clone)]
pub enum Page {
    Home,
    Browse(String, String, usize),
    Series(String, String),
}
pub fn txt<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}
pub fn num(v: &Value, k: &str) -> i64 {
    v[k].as_i64().unwrap_or(0)
}
pub fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}
pub fn parse(s: &str) -> Res<(&str, u16, String, bool)> {
    let (ssl, rest) = if let Some(s) = s.strip_prefix("https://") {
        (true, s)
    } else {
        (
            false,
            s.strip_prefix("http://")
                .ok_or("Include http:// or https://")?,
        )
    };
    let (addr, path) = rest.split_once('/').unwrap_or((rest, ""));
    let default_port = if ssl { 443 } else { 80 };
    let port_of = |s: &str| {
        s.parse::<u16>()
            .ok()
            .filter(|p| *p > 0)
            .ok_or("Invalid port")
    };
    let (host, port) = if let Some(rest) = addr.strip_prefix('[') {
        let (host, suffix) = rest.split_once(']').ok_or("Invalid IPv6 address")?;
        if host.parse::<std::net::Ipv6Addr>().is_err() {
            return Err("Invalid IPv6 address".into());
        }
        let port = if suffix.is_empty() {
            default_port
        } else {
            port_of(suffix.strip_prefix(':').ok_or("Invalid IPv6 port")?)?
        };
        (host, port)
    } else if let Some((a, b)) = addr.split_once(':') {
        (a, port_of(b)?)
    } else {
        (addr, default_port)
    };
    if host.is_empty()
        || (!addr.starts_with('[')
            && !host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)))
        || !path
            .bytes()
            .all(|b| b"/._-~%".contains(&b) || b.is_ascii_alphanumeric())
    {
        return Err("Enter your server root, without /web or query parameters".into());
    }
    Ok((
        host,
        port,
        if path.is_empty() {
            String::new()
        } else {
            format!("/{path}")
        },
        ssl,
    ))
}
pub fn normalize(s: &str) -> Res<String> {
    let s = s.trim().trim_end_matches('/');
    let s = if s.contains("://") {
        s.to_owned()
    } else {
        format!("https://{s}")
    };
    let s = s
        .trim_end_matches("/web/index.html")
        .trim_end_matches("/web")
        .trim_end_matches('/')
        .to_owned();
    parse(&s)?;
    Ok(s)
}
/// Critically damped motion keeps velocity between wheel events and retains
/// subpixel precision. A reversal discards outstanding travel immediately.
#[derive(Default)]
pub struct ScrollMotion {
    position: f64,
    pub velocity: f64,
}
impl ScrollMotion {
    pub fn reset(&mut self, at: i32) {
        self.position = at as f64;
        self.velocity = 0.;
    }
    pub fn step(&mut self, current: i32, target: i32, dt: f64, smooth: bool) -> i32 {
        if !smooth || current == target {
            self.reset(target);
            return target;
        }
        if self.position.round() as i32 != current {
            self.reset(current);
        }
        let error = self.position - target as f64;
        // Closed form critical damping: frame-rate independent, no overshoot.
        let omega = 19.;
        let t = dt.clamp(0., 0.25);
        let c = self.velocity + omega * error;
        let decay = (-omega * t).exp();
        let next_error = (error + c * t) * decay;
        let vel = (self.velocity - omega * c * t) * decay;
        let next = target as f64 + next_error;
        self.position = next.clamp(
            current.min(target) as f64 - 0.49,
            current.max(target) as f64 + 0.49,
        );
        self.velocity = vel;
        let pixel = self.position.round() as i32;
        if pixel == target || (next_error.abs() < 0.55 && vel.abs() < 12.) {
            self.reset(target);
            target
        } else {
            pixel
        }
    }
}
