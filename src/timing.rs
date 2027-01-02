//! Opt-in local timing, used to compare releases. Nothing is recorded unless
//! FYNVI_TIMING names a new file. Lines hold only a fixed code and numbers.
use std::{
    fs::File,
    io::{BufWriter, Write},
    path::Path,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::FILETIME,
    System::{
        SystemInformation::GetSystemTimePreciseAsFileTime,
        Threading::{GetCurrentProcess, GetProcessTimes},
    },
};
static LOG: OnceLock<Option<Mutex<Log>>> = OnceLock::new();

pub fn mark(code: &'static str, value: u64) {
    let log = LOG.get_or_init(|| {
        let path = std::env::var_os("FYNVI_TIMING")?;
        Log::open(Path::new(&path)).map(Mutex::new)
    });
    if let Some(Ok(mut log)) = log.as_ref().map(Mutex::lock) {
        log.mark(code, value);
    }
}

// Time since Windows created the process, so startup includes loading the exe.
fn process_age() -> Duration {
    let ticks = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
    let (mut created, mut now) = (FILETIME::default(), FILETIME::default());
    let (mut exit, mut kernel, mut user) = Default::default();
    unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exit,
            &mut kernel,
            &mut user,
        );
        GetSystemTimePreciseAsFileTime(&mut now);
    }
    Duration::from_nanos(ticks(now).saturating_sub(ticks(created)) * 100)
}

struct Log {
    file: BufWriter<File>,
    opened: Instant,
    age: Duration,
}
impl Log {
    fn open(path: &Path) -> Option<Self> {
        if !path.is_absolute() {
            return None;
        }
        Some(Self {
            file: BufWriter::new(File::create_new(path).ok()?),
            opened: Instant::now(),
            age: process_age(),
        })
    }
    fn mark(&mut self, code: &'static str, value: u64) {
        let at = (self.age + self.opened.elapsed()).as_micros();
        let _ = writeln!(self.file, "{at} {code} {value}");
        // Frames are frequent: leave them buffered until the next other mark.
        if !matches!(code, "frame" | "scroll") {
            let _ = self.file.flush();
        }
    }
}
#[cfg(test)]
fn record(path: &std::path::Path, marks: &[(&'static str, u64)]) -> Option<String> {
    let mut log = Log::open(path)?;
    for (code, value) in marks {
        log.mark(code, *value);
    }
    drop(log);
    std::fs::read_to_string(path).ok()
}
#[test]
fn records_marks_since_process_start() {
    let path = std::env::temp_dir().join(format!("fynvi-timing-{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let text = record(&path, &[("load_start", 0), ("scroll", 4200)]).unwrap_or_default();
    // An existing file is never overwritten.
    let again = record(&path, &[("exit", 0)]);
    let _ = std::fs::remove_file(&path);
    let rows: Vec<Vec<&str>> = text.lines().map(|l| l.split(' ').collect()).collect();
    assert_eq!(rows.len(), 2, "{text}");
    assert_eq!(rows[0][1..], ["load_start", "0"]);
    assert_eq!(rows[1][1..], ["scroll", "4200"]);
    let times: Vec<u64> = rows.iter().map(|r| r[0].parse().unwrap()).collect();
    assert!(times[0] > 0 && times[0] <= times[1]);
    assert!(again.is_none());
}
#[test]
fn needs_an_absolute_path() {
    assert!(Log::open(std::path::Path::new("timing.txt")).is_none());
}
