use super::*;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Instant,
};
pub const W: i32 = 960;
pub const H: i32 = 540;
#[derive(Clone)]
pub struct Job {
    pub frames: SyncSender<Vec<u32>>,
    pub cancel: Arc<AtomicBool>,
    pub sent: Arc<AtomicBool>,
    pub sample: Arc<AtomicBool>,
    pub software: bool,
}
impl Job {
    pub fn stopped(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}
fn stream(api: &Api, key: &str) -> String {
    format!("{}/Videos/{}/stream?Static=true", api.base, enc(key))
}
fn play(api: &Api, item: &Value, job: Job) {
    let id = txt(item, "Id");
    let mut tried = std::collections::HashSet::new();
    let attempt = |key: &str| {
        if !job.stopped() {
            let _ = player::preview(&stream(api, key), &api.auth(), job.clone());
        }
        job.stopped() || job.sent.load(Ordering::Relaxed)
    };
    if txt(item, "Type") == "Episode" {
        job.sample.store(true, Ordering::Relaxed);
        attempt(id);
        return;
    }
    for route in ["LocalTrailers", "SpecialFeatures", "ThemeVideos"] {
        if item["LocalTrailerCount"].as_i64() == Some(0) {
            break;
        }
        if job.stopped() {
            return;
        }
        let path = format!(
            "/Items/{}/{route}?UserId={}&InheritFromParent=false",
            enc(id),
            api.user
        );
        let Ok(data) = api.get(&path) else { continue };
        if let Some(list) = data.as_array().or_else(|| data["Items"].as_array()) {
            for item in list {
                if route == "SpecialFeatures"
                    && txt(item, "ExtraType") != "Trailer"
                    && txt(item, "Type") != "Trailer"
                {
                    continue;
                }
                let key = txt(item, "Id");
                if key != id
                    && !key.is_empty()
                    && txt(item, "LocationType") != "Remote"
                    && tried.insert(key.to_owned())
                    && attempt(key)
                {
                    return;
                }
            }
        }
    }
    if job.stopped() {
        return;
    }
    // Only use server item IDs. Never pass Jellyfin headers to external links.
    job.sample.store(true, Ordering::Relaxed);
    match txt(item, "Type") {
        "Movie" => {
            attempt(id);
        }
        "Series" => {
            let path = format!(
                "/Shows/{}/Episodes?UserId={}&IsMissing=false&Limit=40",
                enc(id),
                api.user
            );
            if let Ok(data) = api.get(&path) {
                if let Some(rows) = data["Items"].as_array() {
                    let mut candidates: Vec<_> = rows
                        .iter()
                        .filter(|ep| {
                            !txt(ep, "Id").is_empty()
                                && !matches!(txt(ep, "LocationType"), "Virtual" | "Remote")
                                && ep["IsMissing"] != true
                                && ep["ParentIndexNumber"].as_i64() != Some(0)
                        })
                        .collect();
                    candidates
                        .sort_by_key(|ep| (num(ep, "ParentIndexNumber"), num(ep, "IndexNumber")));
                    for ep in candidates.into_iter().take(3) {
                        if attempt(txt(ep, "Id")) {
                            break;
                        }
                    }
                }
            }
        }
        _ => {}
    }
}
struct Frame {
    bitmap: HBITMAP,
    bits: *mut u32,
}
impl Frame {
    unsafe fn new() -> Option<Self> {
        let mut info = BITMAPINFO::default();
        let h = &mut info.bmiHeader;
        h.biSize = 40;
        h.biWidth = W;
        h.biHeight = -H;
        h.biPlanes = 1;
        h.biBitCount = 32;
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bitmap.is_null() {
            None
        } else {
            Some(Self {
                bitmap,
                bits: bits.cast(),
            })
        }
    }
    unsafe fn update(&self, pixels: &[u32]) {
        if pixels.len() == (W * H) as usize {
            GdiFlush();
            std::ptr::copy_nonoverlapping(pixels.as_ptr(), self.bits, pixels.len())
        }
    }
    unsafe fn draw(&self, dc: HDC, [x, y, a, b]: Box4, opacity: u8, tint: Option<u32>) {
        let src = CreateCompatibleDC(dc);
        let prev = SelectObject(src, self.bitmap);
        let sw = W.min(H * a / b);
        let sh = H.min(W * b / a);
        let saved = SaveDC(dc);
        let clip = CreateRoundRectRgn(x, y, x + a + 1, y + b + 1, 22, 22);
        SelectClipRgn(dc, clip);
        if let Some(colour) = tint {
            cinema_fade(
                &Brush(src),
                [(W - sw) / 2, (H - sh) / 2, sw, sh],
                (b / 3).max(170) * sh / b,
                colour,
            );
        }
        if opacity == 255 {
            SetStretchBltMode(dc, COLORONCOLOR);
            StretchBlt(
                dc,
                x,
                y,
                a,
                b,
                src,
                (W - sw) / 2,
                (H - sh) / 2,
                sw,
                sh,
                SRCCOPY,
            );
        } else {
            AlphaBlend(
                dc,
                x,
                y,
                a,
                b,
                src,
                (W - sw) / 2,
                (H - sh) / 2,
                sw,
                sh,
                BLENDFUNCTION {
                    BlendOp: 0,
                    BlendFlags: 0,
                    SourceConstantAlpha: opacity,
                    AlphaFormat: 0,
                },
            );
        }
        RestoreDC(dc, saved);
        DeleteObject(clip);
        SelectObject(src, prev);
        DeleteDC(src);
    }
}
impl Drop for Frame {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.bitmap);
        }
    }
}
#[derive(Default)]
pub struct Preview {
    glow: [f32; 3],
    previous: Option<Frame>,
    id: String,
    item: Value,
    sample: Arc<AtomicBool>,
    pub failed: bool,
    pending: bool,
    cancel: Arc<AtomicBool>,
    rx: Option<Receiver<Vec<u32>>>,
    frame: Option<Frame>,
    scratch: Option<Frame>,
    start: Option<Instant>,
    requested: Option<Instant>,
    end: Option<Instant>,
    opacity: u8,
    pub paused: bool,
    pub available: bool,
}
impl Drop for Preview {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed)
    }
}
impl Preview {
    fn sample_colour(&mut self, pixels: &[u32]) {
        let mut sum = [0f32; 3];
        let mut total = 0.;
        for &p in pixels.iter().step_by(487) {
            let [b, g, r, _] = p.to_le_bytes();
            let high = r.max(g).max(b);
            let chroma = high - r.min(g).min(b);
            if high < 38 || chroma < 18 {
                continue;
            }
            let weight = chroma as f32;
            for (s, v) in sum.iter_mut().zip([r, g, b]) {
                *s += v as f32 * weight;
            }
            total += weight;
        }
        for (i, c) in self.glow.iter_mut().enumerate() {
            let target = if total > 0. {
                sum[i] / total
            } else {
                [50., 92., 132.][i]
            };
            *c += (target - *c) * 0.047;
        }
    }
    pub fn tint(&self) -> u32 {
        let [r, g, b] = self.glow.map(|c| (c * 0.21) as u32);
        style::palette().1 + (r << 16) + (g << 8) + b
    }
    pub fn elapsed(&self) -> f32 {
        self.start
            .map_or(0., |t| t.elapsed().as_secs_f32().min(30.))
    }
    #[cfg(test)]
    pub unsafe fn test_frame(&mut self) {
        self.frame = Frame::new();
        self.frame
            .as_ref()
            .unwrap()
            .update(&vec![0xfff1b875; (W * H) as usize]);
        self.opacity = 255;
    }
    #[cfg(test)]
    pub unsafe fn demo_frame(&mut self, sky: &Image) {
        let frame = Frame::new().unwrap();
        let dc = CreateCompatibleDC(null_mut());
        let old = SelectObject(dc, frame.bitmap);
        sky.show(dc, [0, 0, W, H]);
        GdiFlush();
        SelectObject(dc, old);
        DeleteDC(dc);
        self.frame = Some(frame);
        self.opacity = 255;
        self.available = true;
    }
    pub fn clear(&mut self) {
        *self = Self::default()
    }
    pub fn select(&mut self, item: &Value) {
        let id = txt(item, "Id");
        if self.id != id {
            let old = if style::reduced() {
                None
            } else {
                self.frame.take().or_else(|| self.previous.take())
            };
            let glow = self.glow;
            self.clear();
            self.previous = old;
            self.glow = glow;
            self.item = item.clone();
            self.id = id.into();
            self.pending = true;
        }
    }
    pub fn toggle(&mut self) {
        let id = self.id.clone();
        let item = self.item.take();
        let paused = !self.paused;
        self.clear();
        self.id = id;
        self.item = item;
        self.available = paused;
        self.paused = paused;
        if !paused {
            self.pending = true
        }
    }
    pub fn caption(&self) -> &'static str {
        if self.failed {
            "Preview unavailable"
        } else if self.paused {
            "Replay preview"
        } else if self.frame.is_none() {
            "Loading preview…"
        } else if !self.sample.load(Ordering::Relaxed) {
            "Muted preview"
        } else if txt(&self.item, "Type") == "Series" {
            "Episode clip"
        } else {
            "Film clip"
        }
    }
    pub fn stopped(&self) -> bool {
        self.paused && self.end.is_none() && !self.failed
    }
    #[cfg(test)]
    pub unsafe fn paint(&self, dc: HDC, r: Box4) {
        if let Some(frame) = &self.frame {
            frame.draw(dc, r, self.opacity, None)
        }
    }
    pub unsafe fn paint_home(&mut self, dc: HDC, r: Box4) {
        if self.opacity < 255 && !self.failed {
            if let Some(prev) = &self.previous {
                prev.draw(dc, r, 255, None);
                cinema_fade(&Brush(dc), r, (r[3] / 3).max(170), self.tint());
            }
        } else {
            self.previous = None;
        }
        if let Some(frame) = &self.frame {
            if self.scratch.is_none() {
                self.scratch = Frame::new();
            }
            if let Some(tmp) = &self.scratch {
                // Apply the fade once at video resolution, before the ultrawide upscale.
                GdiFlush();
                std::ptr::copy_nonoverlapping(frame.bits, tmp.bits, (W * H) as usize);
                tmp.draw(dc, r, self.opacity, Some(self.tint()));
            } else {
                frame.draw(dc, r, self.opacity, None);
                cinema_fade(&Brush(dc), r, (r[3] / 3).max(170), self.tint());
            }
        }
    }
    pub unsafe fn tick(&mut self, api: &Api) -> bool {
        if self.paused {
            return false;
        }
        if std::mem::take(&mut self.pending) {
            let (tx, rx) = sync_channel(1);
            self.rx = Some(rx);
            let job = Job {
                frames: tx,
                cancel: self.cancel.clone(),
                sent: Default::default(),
                sample: self.sample.clone(),
                software: false,
            };
            let mut api = api.clone();
            api.cancel = Some(job.cancel.clone());
            let item = self.item.clone();
            self.requested = Some(Instant::now());
            thread::spawn(move || play(&api, &item, job));
            return true;
        }
        let mut dirty = false;
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(pixels) => {
                    self.sample_colour(&pixels);
                    if self.frame.is_none() {
                        self.frame = Frame::new();
                        self.start = Some(Instant::now());
                    }
                    if let Some(frame) = &self.frame {
                        frame.update(&pixels);
                        if !style::reduced() {
                            let mut seed = 41u32;
                            for p in std::slice::from_raw_parts_mut(
                                frame.bits.cast::<u32>(),
                                (W * H) as usize,
                            )
                            .iter_mut()
                            .step_by(3)
                            {
                                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                                *p = (*p & 0xfffcfcfc) | ((seed >> 30) * 0x10101);
                            }
                        }
                        self.available = true;
                        dirty = true;
                    }
                }
                Err(TryRecvError::Disconnected) => {
                    self.rx = None;
                    if self.frame.is_some() {
                        self.end = Some(Instant::now())
                    } else {
                        crate::diagnostics::event("preview_failed");
                        self.failed = true;
                        self.available = true;
                        self.paused = true;
                        dirty = true;
                    }
                }
                _ => {}
            }
        }
        if self.frame.is_none()
            && self.rx.is_some()
            && self.requested.is_some_and(|t| t.elapsed().as_secs() >= 20)
        {
            self.cancel.store(true, Ordering::Relaxed);
            self.rx = None;
            self.failed = true;
            self.available = true;
            self.paused = true;
            crate::diagnostics::event("preview_timeout");
            dirty = true;
        }
        if let Some(t) = self.start {
            let elapsed = t.elapsed().as_secs_f32();
            if elapsed > 30. && self.end.is_none() {
                self.cancel.store(true, Ordering::Relaxed);
                self.rx = None;
                self.end = Some(Instant::now())
            }
            let fade = if style::reduced() {
                1.
            } else {
                (elapsed / 0.60).min(1.)
            };
            let alpha = (fade * fade * (3. - 2. * fade) * 255.) as u8;
            dirty |= self.opacity != alpha;
            self.opacity = alpha;
            if self.end.is_some() && alpha == 255 {
                self.start = None;
                self.paused = true;
                dirty = true;
            }
        }
        dirty
    }
}
impl Preview {
    pub fn selected(&self) -> bool {
        !self.id.is_empty()
    }
}
impl Preview {
    pub fn ended(&self) -> bool {
        self.end.is_some() || self.failed
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_timeout_is_recoverable() {
        let mut p = Preview::default();
        p.select(&json!({"Id":"demo","Type":"Movie"}));
        p.pending = false;
        let (_tx, rx) = sync_channel(1);
        p.rx = Some(rx);
        p.requested = Some(Instant::now() - std::time::Duration::from_secs(21));
        assert!(unsafe { p.tick(&Api::default()) });
        assert!(p.failed && p.paused && p.ended() && p.cancel.load(Ordering::Relaxed));
        p.toggle();
        assert!(!p.failed && !p.paused && p.pending);
    }
    #[test]
    fn ambient_colour_is_smoothed() {
        let mut preview = Preview::default();
        let red = [0xffff2400; 1000];
        let blue = [0xff0024ff; 1000];
        for _ in 0..60 {
            preview.sample_colour(&red)
        }
        let warm = preview.tint();
        preview.sample_colour(&blue);
        assert!((warm >> 16).abs_diff(preview.tint() >> 16) < 4);
        for _ in 0..60 {
            preview.sample_colour(&blue)
        }
        assert!(warm >> 16 > preview.tint() >> 16);
        assert!((warm & 255) < (preview.tint() & 255));
    }
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
    };
    #[test]
    fn blended_clip() {
        exercise("Movie", "extra", "Muted preview")
    }
    #[test]
    fn remote_only_series() {
        exercise("Series", "pilot", "Episode clip")
    }
    #[test]
    fn missing_movie_trailer() {
        exercise("Movie", "feature", "Film clip")
    }
    fn exercise(kind: &str, key: &'static str, caption: &str) {
        let socket = TcpListener::bind("127.0.0.1:0").unwrap();
        let api = Api {
            base: format!("http://{}", socket.local_addr().unwrap()),
            user: "user".into(),
            token: "sample".into(),
            device: "test".into(),
            ..Default::default()
        };
        let server = thread::spawn(move || {
            for stream in socket.incoming() {
                let mut s = stream.unwrap();
                let mut reader = BufReader::new(&s);
                let mut hdr = String::new();
                while !hdr.ends_with("\r\n\r\n") {
                    if reader.read_line(&mut hdr).unwrap() == 0 {
                        break;
                    }
                }
                eprintln!("{}", hdr.lines().next().unwrap_or(""));
                assert!(hdr.contains("Token=\"sample\""));
                let video = hdr.starts_with(&format!("GET /Videos/{key}/stream?"));
                let mut data = br#"[{"Id":"extra","Type":"Trailer"}]"#.to_vec();
                if video {
                    data = b"YUV4MPEG2 W64 H36 F12:1 Ip A1:1 C420jpeg\n".to_vec();
                    for i in 0..36 {
                        data.extend(b"FRAME\n");
                        data.resize(data.len() + 64 * 36, 80 + 4 * i);
                        data.resize(data.len() + 64 * 18, 128);
                    }
                } else if key != "extra" {
                    if hdr.starts_with("GET /Shows/feature/Episodes?") {
                        data=br#"{"Items":[{"Id":"special","ParentIndexNumber":0},{"Id":"pilot","ParentIndexNumber":1,"IndexNumber":1}]}"#.to_vec();
                    } else {
                        assert!(hdr.starts_with("GET /Items/feature/"));
                        data = b"[]".to_vec();
                    }
                } else {
                    assert!(hdr.starts_with("GET /Items/feature/LocalTrailers?"))
                }
                write!(s,"HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",if video{"video/x-yuv4mpeg"}else{"application/json"},data.len()).unwrap();
                s.write_all(&data).unwrap();
                if video {
                    break;
                }
            }
        });
        let mut preview = Preview::default();
        preview.select(&json!({"Id":"feature","Type":kind,"LocalTrailerCount":if kind=="Series"{Some(0)}else{None},"RemoteTrailers":[{"Url":"https://example.invalid/trailer"}]}));
        assert!(unsafe { preview.tick(&api) } && preview.rx.is_some());
        let start = Instant::now();
        let mut samples = vec![];
        let mut alpha = 0;
        unsafe {
            let dc = GetDC(null_mut());
            let mem = CreateCompatibleDC(dc);
            let bmp = CreateCompatibleBitmap(dc, 640, 320);
            let old = SelectObject(mem, bmp);
            while start.elapsed().as_secs() < 8 && !preview.paused {
                if preview.tick(&api) {
                    if preview.paused {
                        assert_eq!(preview.caption(), "Replay preview");
                    } else if preview.opacity > 0 {
                        assert_eq!(preview.caption(), caption)
                    }
                    Brush(mem).panel([0, 0, 640, 320], 0, 0);
                    preview.paint(mem, [0, 0, 640, 320]);
                    samples.push(GetPixel(mem, 320, 160) & 255);
                    alpha = alpha.max(preview.opacity);
                }
                thread::sleep(std::time::Duration::from_millis(20));
            }
            SelectObject(mem, old);
            DeleteObject(bmp);
            DeleteDC(mem);
            ReleaseDC(null_mut(), dc);
        }

        assert!(samples.len() > 10 && samples.iter().any(|v| *v > 65));
        assert_eq!(alpha, 255);
        assert!(preview.paused);
        assert_eq!(preview.opacity, 255);
        assert!(preview.frame.is_some());
        server.join().unwrap();
        preview.toggle();
        assert!(!preview.paused && preview.pending);
        let cancelled = preview.cancel.clone();
        preview.select(&json!({"Id":"other"}));
        assert!(cancelled.load(Ordering::Relaxed));
        assert!(!preview.available);
    }
}
