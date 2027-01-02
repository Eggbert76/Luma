use super::*;
use std::{
    io::{Read, Write},
    time::Instant,
};
use windows::Win32::{
    Foundation::HWND as Handle,
    Graphics::{
        Direct2D::{Common::*, *},
        Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
    },
    System::Com::*,
    UI::{Input::XboxController::*, Shell::*},
};
pub struct Gpu {
    target: ID2D1HwndRenderTarget,
    frame: ID2D1Bitmap,
    pub size: (i32, i32),
}
impl Gpu {
    pub unsafe fn new(h: HWND, size: (i32, i32)) -> windows::core::Result<Self> {
        let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let pixel = D2D_SIZE_U {
            width: size.0 as _,
            height: size.1 as _,
        };
        let format = D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_IGNORE,
        };
        let target = factory.CreateHwndRenderTarget(
            &D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_HARDWARE,
                pixelFormat: format,
                dpiX: 96.,
                dpiY: 96.,
                ..Default::default()
            },
            &D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd: Handle(h),
                pixelSize: pixel,
                // The UI clock schedules submissions; don't block a second
                // time in EndDraw waiting for a refresh. DWM composites them.
                presentOptions: D2D1_PRESENT_OPTIONS_IMMEDIATELY,
            },
        )?;
        let frame = target.CreateBitmap(
            pixel,
            None,
            0,
            &D2D1_BITMAP_PROPERTIES {
                pixelFormat: format,
                dpiX: 96.,
                dpiY: 96.,
            },
        )?;
        Ok(Self {
            target,
            frame,
            size,
        })
    }
    pub unsafe fn display(&self, bits: *mut std::ffi::c_void, pitch: u32, rows: i32) -> bool {
        if rows > 0 {
            GdiFlush();
            let rect = D2D_RECT_U {
                left: 0,
                top: 0,
                right: self.size.0 as u32,
                bottom: rows.clamp(1, self.size.1) as u32,
            };
            if self.frame.CopyFromMemory(Some(&rect), bits, pitch).is_err() {
                return false;
            }
        }
        self.target.BeginDraw();
        self.target.DrawBitmap(
            &self.frame,
            None,
            1.,
            D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
            None,
        );
        self.target.EndDraw(None, None).is_ok()
    }
}
const DISCORD_APP_ID: &str = "1587456057171648657";
#[allow(clippy::too_many_arguments)]
pub fn activity(
    title: &str,
    episode: &str,
    paused: bool,
    pos: i64,
    duration: i64,
    speed: f64,
    art: &str,
    private: bool,
) -> Value {
    let state = if paused { "Paused" } else { "Watching" };
    if private {
        return json!({"type":3,"details":"Fynvi","state":state});
    }
    let mut a = json!({"type":3,"details":title.chars().take(110).collect::<String>(),"state":if episode.is_empty(){state.to_owned()}else{format!("{state} · {episode}").chars().take(120).collect()}});
    if !paused && duration > pos && pos >= 0 {
        let now = services::now();
        a["timestamps"] = json!({"start":now-(pos as f64/1e7/speed) as i64,"end":now+((duration-pos)as f64/1e7/speed)as i64});
    }
    if art.starts_with("https://image.tmdb.org/t/p/w500/") {
        a["assets"] = json!({"large_image":art,"large_text":"Fynvi"})
    }
    a
}
#[test]
fn discord_payload() {
    let data = activity("Demo", "S03 E05", false, 10, 1000000000, 1., "", false);
    assert!(data["timestamps"]["end"].is_number());
    assert!(txt(&data, "state").contains("S03 E05"));
    let hidden = activity(
        "Demo",
        "S03 E05",
        false,
        10,
        1000000000,
        1.,
        "https://image.tmdb.org/t/p/w500/a.jpg",
        true,
    );
    assert_eq!(
        hidden,
        json!({"type":3,"details":"Fynvi","state":"Watching"})
    );
}
pub fn presence(initial: Value) -> Sender<Value> {
    let (tx, rx) = channel::<Value>();
    thread::spawn(move || {
        let Some(mut p) = (0..10).find_map(|i| {
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(format!(r"\\.\pipe\discord-ipc-{i}"))
                .ok()
        }) else {
            return;
        };
        let mut rpc = |op: u32, data: Value| -> std::io::Result<()> {
            let b = data.to_string();
            let mut packet = op.to_le_bytes().to_vec();
            packet.extend((b.len() as u32).to_le_bytes());
            packet.extend(b.as_bytes());
            p.write_all(&packet)?;
            let mut hdr = [0; 8];
            p.read_exact(&mut hdr)?;
            let n = u32::from_le_bytes(hdr[4..].try_into().unwrap()).min(65536);
            p.read_exact(&mut vec![0; n as usize])
        };
        if rpc(0, json!({"v":1,"client_id":DISCORD_APP_ID})).is_err() {
            return;
        }
        let mut paused = Some(initial);
        let mut nonce = 0;
        loop {
            nonce += 1;
            let activity = &paused;
            if rpc(1,json!({"cmd":"SET_ACTIVITY","args":{"pid":std::process::id(),"activity":activity},"nonce":nonce.to_string()})).is_err()||paused.is_none(){break}
            paused = rx.recv().ok();
        }
    });
    tx
}
#[derive(Default)]
pub struct Desktop {
    pub gpu: Option<Gpu>,
    pub failed: bool,
    task: Option<ITaskbarList3>,
    show: bool,
    buttons: u16,
    poll: Option<Instant>,
    pad: bool,
}
impl Desktop {
    pub unsafe fn update(&mut self, h: HWND, u: &mut Ui) {
        let visible = u.deck.is_some();
        if self.show != visible {
            let first = self.task.is_none();
            self.show = visible;
            if first {
                self.task =
                    CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, CLSCTX_INPROC_SERVER)
                        .ok()
                        .filter(|t| t.HrInit().is_ok());
            }
            if let Some(t) = &self.task {
                let buttons = [
                    (37, "Back 10 seconds"),
                    (32, "Play / pause"),
                    (39, "Forward 10 seconds"),
                ]
                .map(|(k, s)| {
                    let mut b = THUMBBUTTON {
                        dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
                        iId: 9000 + k,
                        dwFlags: if visible { THBF_ENABLED } else { THBF_HIDDEN },
                        ..Default::default()
                    };
                    let mut and = [255u8; 32];
                    let mut xor = [0u8; 32];
                    for y in 2i32..14 {
                        for x in 1i32..15 {
                            let a = if k == 37 { 15 - x } else { x };
                            if if k == 32 {
                                matches!(x,4..=6|9..=11)
                            } else {
                                a % 7 < 6 - (y - 8).abs()
                            } {
                                let i = (y * 2 + x / 8) as usize;
                                let m = 128 >> (x % 8);
                                and[i] &= !m;
                                xor[i] |= m;
                            }
                        }
                    }
                    b.hIcon = windows::Win32::UI::WindowsAndMessaging::HICON(CreateIcon(
                        null_mut(),
                        16,
                        16,
                        1,
                        1,
                        and.as_ptr(),
                        xor.as_ptr(),
                    ));
                    let name = w(s);
                    b.szTip[..name.len()].copy_from_slice(&name);
                    b
                });
                if first {
                    let _ = t.ThumbBarAddButtons(Handle(h), &buttons);
                } else {
                    let _ = t.ThumbBarUpdateButtons(Handle(h), &buttons);
                }
                for b in buttons {
                    DestroyIcon(b.hIcon.0);
                }
            }
        }
        if (!u.hub.enabled("controller") && u.hub.config["cinema"] != true)
            || GetForegroundWindow() != h
            || self
                .poll
                .is_some_and(|t| t.elapsed().as_millis() < if self.pad { 20 } else { 1200 })
        {
            return;
        }
        self.poll = Some(Instant::now());
        let mut s = XINPUT_STATE::default();
        self.pad = XInputGetState(0, &mut s) == 0;
        if !self.pad {
            return;
        }
        let mask = s.Gamepad.wButtons.0;
        let pressed = mask & !self.buttons;
        self.buttons = mask;
        if pressed == 0 {
            return;
        }
        if visible {
            for (b, k) in [
                (4096, 32),
                (8192, 27),
                (1, 38),
                (2, 40),
                (4, 37),
                (8, 39),
                (16, 70),
                (16384, 83),
                (32768, 74),
            ] {
                if pressed & b != 0 {
                    PostMessageW(h, WM_KEYDOWN, k, 0);
                }
            }
            return;
        }
        if u.hub.ctx.popup.is_some() {
            for (b, k) in [(1, 38), (2, 40), (4096, 13), (8192, 27)] {
                if pressed & b != 0 {
                    PostMessageW(h, WM_KEYDOWN, k, 0);
                }
            }
            return;
        }
        if pressed & 16 != 0 {
            PostMessageW(h, WM_KEYDOWN, 119, 0);
            return;
        }
        if pressed & 8192 != 0 {
            PostMessageW(h, WM_KEYDOWN, 27, 0);
            return;
        }
        if pressed & 768 != 0 {
            PostMessageW(h, WM_KEYDOWN, if pressed & 256 != 0 { 33 } else { 34 }, 0);
            return;
        }
        let (x, y) = u.mouse;
        let mut r = RECT::default();
        GetClientRect(h, &mut r);
        let mut pt = (x, y);
        if pressed & 15 != 0 {
            let (dx, dy) = match pressed & 15 {
                1 => (0, -1),
                2 => (0, 1),
                4 => (-1, 0),
                _ => (1, 0),
            };
            if let Some((_, a, b)) = u
                .hits
                .iter()
                .filter_map(|([l, t, w, h], _)| {
                    let (a, b) = (l + w / 2, t + h / 2);
                    let forward = (a - x) * dx + (b - y) * dy;
                    let side = ((a - x) * dy - (b - y) * dx).abs();
                    (forward > 6 && b >= 0 && b < r.bottom).then_some((forward + side * 3, a, b))
                })
                .min()
            {
                pt = (a, b)
            } else if dy != 0 {
                PostMessageW(h, WM_KEYDOWN, if dy > 0 { 34 } else { 33 }, 0);
                return;
            }
        }
        let l = (pt.0 & 65535) as isize | ((pt.1 as isize) << 16);
        PostMessageW(
            h,
            if pressed & 4096 != 0 {
                WM_LBUTTONUP
            } else {
                WM_MOUSEMOVE
            },
            0,
            l,
        );
    }
}
