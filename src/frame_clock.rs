//! A message-pump-integrated, one-shot animation clock. The ordinary WM_TIMER
//! remains responsible for networking, playback, and idle housekeeping.
use super::*;
use std::time::{Duration, Instant};
use windows_sys::Win32::System::Threading::*;

pub const FRAME: u32 = WM_APP + 41;

fn period(hz: u32) -> Duration {
    Duration::from_nanos(1_000_000_000 / u64::from(if (30..=360).contains(&hz) { hz } else { 60 }))
}

unsafe fn refresh_rate(h: HWND) -> u32 {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(
        MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST),
        &mut info.monitorInfo,
    ) != 0
    {
        let mut mode = DEVMODEW {
            dmSize: std::mem::size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        if EnumDisplaySettingsW(info.szDevice.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode) != 0 {
            return mode.dmDisplayFrequency;
        }
    }
    60
}

// Keep the original cadence, skipping missed slots rather than running a
// burst of stale frames or adding the render duration to every interval.
fn next_deadline(last: Instant, now: Instant, interval: Duration) -> Instant {
    let next = last + interval;
    if next > now {
        return next;
    }
    let remainder = now.duration_since(last).as_nanos() % interval.as_nanos();
    now + Duration::from_nanos((interval.as_nanos() - remainder) as u64)
}

pub struct FrameClock {
    handle: HANDLE,
    due: Option<Instant>,
    armed: bool,
    interval: Duration,
    checked: Instant,
    burst: u8,
}

impl FrameClock {
    pub unsafe fn new() -> Self {
        Self {
            handle: CreateWaitableTimerExW(
                null(),
                null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS,
            ),
            due: None,
            armed: false,
            interval: period(60),
            checked: Instant::now(),
            burst: 0,
        }
    }

    pub fn active(&self) -> bool {
        self.due.is_some() && !self.handle.is_null()
    }

    pub unsafe fn sync(&mut self, h: HWND, moving: bool) {
        if self.handle.is_null() {
            return;
        }
        if !moving {
            if self.due.take().is_some() {
                CancelWaitableTimer(self.handle);
            }
            self.armed = false;
            self.burst = 0;
            return;
        }
        let now = Instant::now();
        if self.due.is_none() || now.duration_since(self.checked) >= Duration::from_secs(1) {
            let interval = period(refresh_rate(h));
            if self.interval != interval {
                self.armed = false;
                self.due = None;
            }
            self.interval = interval;
            self.checked = Instant::now();
        }
        if self.armed {
            return;
        }
        let now = Instant::now();
        let deadline = self.due.map_or(now + self.interval, |last| {
            next_deadline(last, now, self.interval)
        });
        let ticks = -((deadline
            .saturating_duration_since(now)
            .as_nanos()
            .div_ceil(100))
        .max(1) as i64);
        if SetWaitableTimer(self.handle, &ticks, 0, None, null(), 0) == 0 {
            CloseHandle(self.handle);
            self.handle = null_mut();
            self.due = None;
            return;
        }
        self.due = Some(deadline);
        self.armed = true;
    }

    unsafe fn frame(&mut self, h: HWND, msg: &mut MSG) -> bool {
        self.armed = false;
        self.burst = 0;
        *msg = MSG {
            hwnd: h,
            message: FRAME,
            ..Default::default()
        };
        true
    }

    pub unsafe fn message(&mut self, h: HWND, msg: &mut MSG) -> bool {
        if !self.active() {
            return GetMessageW(msg, null_mut(), 0, 0) > 0;
        }
        loop {
            // Let input through before a frame, but don't let a flood of
            // mouse events starve a ready animation indefinitely.
            if self.burst >= 4 && WaitForSingleObject(self.handle, 0) == WAIT_OBJECT_0 {
                return self.frame(h, msg);
            }
            if PeekMessageW(msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                self.burst = self.burst.saturating_add(1);
                return msg.message != WM_QUIT;
            }
            match MsgWaitForMultipleObjectsEx(
                1,
                &self.handle,
                u32::MAX,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            ) {
                WAIT_OBJECT_0 => return self.frame(h, msg),
                WAIT_FAILED => {
                    CloseHandle(self.handle);
                    self.handle = null_mut();
                    self.due = None;
                    return GetMessageW(msg, null_mut(), 0, 0) > 0;
                }
                _ => {}
            }
        }
    }
}

impl Drop for FrameClock {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                CancelWaitableTimer(self.handle);
                CloseHandle(self.handle);
            }
        }
    }
}

#[test]
fn cadence_skips_missed_frames() {
    let start = Instant::now();
    for hz in [60, 120, 144, 165, 240, 360] {
        let step = period(hz);
        assert_eq!(next_deadline(start, start, step), start + step);
        assert_eq!(
            next_deadline(start, start + step * 5, step),
            start + step * 6
        );
        assert_eq!(
            next_deadline(start, start + step * 5 + step / 2, step),
            start + step * 6
        );
    }
    assert_eq!(period(0), period(60));
    assert_eq!(period(1), period(60));
    assert!(period(165) < Duration::from_millis(7));
}

#[test]
fn timer_arms_and_releases_when_idle() {
    unsafe {
        let mut clock = FrameClock::new();
        if clock.handle.is_null() {
            // Supported fallback: older Windows has no high-res timer.
            assert!(!clock.active());
            return;
        }
        clock.sync(null_mut(), true);
        assert!(clock.active());
        clock.interval = period(165);
        clock.checked = Instant::now();
        for _ in 0..8 {
            assert_eq!(WaitForSingleObject(clock.handle, 1000), WAIT_OBJECT_0);
            let mut msg = MSG::default();
            assert!(clock.frame(null_mut(), &mut msg));
            assert_eq!(msg.message, FRAME);
            clock.sync(null_mut(), true);
        }
        clock.sync(null_mut(), false);
        assert!(!clock.active());
        assert!(!clock.armed);
    }
}
