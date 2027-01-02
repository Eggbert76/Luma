use super::*;
use std::{fs, path::PathBuf};
use windows_sys::Win32::Security::Cryptography::*;
fn path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")?;
    Some(hub::root().join("session.bin"))
}
pub(crate) fn protect(mut bytes: Vec<u8>, encrypt: bool) -> Option<Vec<u8>> {
    unsafe {
        let input = CRYPT_INTEGER_BLOB {
            cbData: bytes.len() as _,
            pbData: bytes.as_mut_ptr(),
        };
        let mut out = CRYPT_INTEGER_BLOB::default();
        let ok = if encrypt {
            CryptProtectData(&input, null(), null(), null(), null(), 1, &mut out)
        } else {
            CryptUnprotectData(&input, null_mut(), null(), null(), null(), 1, &mut out)
        };
        if ok == 0 {
            return None;
        }
        let data = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData as _);
        Some(data)
    }
}

// Flush a unique sibling temporary file before replacing the prior value.
pub(crate) fn atomic_write(path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let tmp = path.with_extension(format!(
        "{}.{}.tmp",
        std::process::id(),
        SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let result = (|| {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

pub fn save_named(a: &Api, label: &str) -> Option<()> {
    let file = path()?;
    fs::create_dir_all(file.parent()?).ok()?;
    let data = json!([a.base, a.user, a.token, a.device, label]).to_string();
    atomic_write(&file, &protect(data.into_bytes(), true)?).ok()
}

pub fn load_named() -> Option<(Api, String)> {
    let bytes = fs::read(path()?).ok()?;
    let mut fields: Vec<String> = serde_json::from_slice(&protect(bytes, false)?).ok()?;
    let label = if fields.len() == 5 {
        fields.pop()?
    } else {
        String::new()
    };
    let [base, user, token, device]: [String; 4] = fields.try_into().ok()?;
    Some((
        Api {
            base,
            user,
            token,
            device,
            ..Default::default()
        },
        label,
    ))
}
pub fn forget() {
    if let Some(p) = path() {
        let _ = fs::remove_file(p);
    }
}
#[test]
fn round_trip() {
    let x = b"sample session".to_vec();
    let enc = protect(x.clone(), true).unwrap();
    assert_ne!(enc, x);
    assert_eq!(protect(enc, false).unwrap(), x)
}
pub fn prefs() -> [bool; 5] {
    path()
        .and_then(|p| fs::read(p.with_file_name("display.json")).ok())
        .and_then(|b| serde_json::from_slice::<Vec<bool>>(&b).ok())
        .map(|saved| std::array::from_fn(|i| saved.get(i).copied().unwrap_or(true)))
        .unwrap_or([true; 5])
}
pub fn store(v: [bool; 5]) {
    if let Some(p) = path() {
        let _ = atomic_write(
            &p.with_file_name("display.json"),
            json!(v).to_string().as_bytes(),
        );
    }
}

fn archive(id: &str) -> Option<PathBuf> {
    if id.len() != 16 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    Some(path()?.with_file_name(format!("profile-{id}.bin")))
}
pub fn park(api: &Api, label: &str) -> Option<()> {
    let p = archive(&hub::key(api))?;
    let data = json!([api.base, api.user, api.token, api.device, label]).to_string();
    atomic_write(&p, &protect(data.into_bytes(), true)?).ok()
}
pub fn unpark(id: &str) -> Option<(Api, String)> {
    let bytes = fs::read(archive(id)?).ok()?;
    let [base, user, token, device, label]: [String; 5] =
        serde_json::from_slice(&protect(bytes, false)?).ok()?;
    let a = Api {
        base,
        user,
        token,
        device,
        ..Default::default()
    };
    (hub::key(&a) == id).then_some((a, label))
}
pub fn remove_profile(id: &str) {
    if let Some(p) = archive(id) {
        let _ = fs::remove_file(p);
    }
}
pub fn profiles() -> Vec<(String, Act)> {
    let mut out = vec![];
    if let Some(dir) = path().and_then(|p| fs::read_dir(p.parent()?).ok()) {
        for f in dir.flatten() {
            let n = f.file_name();
            let Some(id) = n
                .to_str()
                .and_then(|s| s.strip_prefix("profile-"))
                .and_then(|s| s.strip_suffix(".bin"))
            else {
                continue;
            };
            if let Some((api, label)) = unpark(id) {
                out.push((
                    format!("{label}   ·   {}", api.base),
                    Act::Profile(id.to_owned()),
                ));
            }
        }
    }
    out
}
#[test]
fn foundation_atomic_write_overwrites() {
    let p = std::env::temp_dir().join(format!("fynvi-atomic-{}", std::process::id()));
    atomic_write(&p, b"first").unwrap();
    atomic_write(&p, b"second").unwrap();
    assert_eq!(fs::read(&p).unwrap(), b"second");
    fs::remove_file(p).unwrap();
}
