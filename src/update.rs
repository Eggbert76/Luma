use std::{fs, io::Write, path::Path};
use windows::{core::PCWSTR, Win32::Security::Cryptography::*};
const RELEASE_API: &str = "/repos/Eggbert76/Luma-Jellyfin/releases/latest";

const REBRAND_API: &str = "/repos/Eggbert76/Fynvi-Jellyfin/releases/latest";
const REBRAND_PAGE: &str = "https://github.com/Eggbert76/Fynvi-Jellyfin/releases/latest";
pub fn public_status() -> Result<(String, bool), String> {
    if !env!("CARGO_PKG_VERSION_PRE").is_empty() {
        return Err(
            "Alpha builds are updated manually; stable releases will not replace this preview."
                .into(),
        );
    }
    let bytes = crate::server::Api::public_get(REBRAND_API)
        .or_else(|_| crate::server::Api::public_get(RELEASE_API))?;
    release_status(&bytes, env!("CARGO_PKG_VERSION"))
}
pub fn open_release() {
    unsafe {
        let _ = windows::Win32::UI::Shell::ShellExecuteW(
            None,
            windows::core::w!("open"),
            PCWSTR(crate::w(REBRAND_PAGE).as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
        );
    }
}
fn release_status(bytes: &[u8], installed: &str) -> Result<(String, bool), String> {
    let release: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|_| "Invalid release response")?;
    let tag = release["tag_name"]
        .as_str()
        .ok_or("Missing release version")?;
    let parsed = version(tag.strip_prefix('v').unwrap_or(tag)).ok_or("Invalid release version")?;
    let current = version(installed).ok_or("Invalid installed version")?;
    Ok((tag.to_owned(), parsed > current))
}
#[test]
fn public_release_status() {
    for (tag, newer) in [
        ("v2.2.1", true),
        ("v2.2.0", false),
        ("v2.1.99", false),
        ("v2.10.0", true),
    ] {
        let bytes = serde_json::to_vec(&serde_json::json!({"tag_name":tag})).unwrap();
        assert_eq!(
            release_status(&bytes, "2.2.0").unwrap(),
            (tag.to_string(), newer)
        );
    }
    for bad in ["{}", "not json", r#"{"tag_name":"v2.3.0-beta"}"#] {
        assert!(release_status(bad.as_bytes(), "2.2.0").is_err());
    }
    assert_eq!(
        RELEASE_API,
        "/repos/Eggbert76/Luma-Jellyfin/releases/latest"
    );
}
fn version(s: &str) -> Option<[u32; 3]> {
    let p: Vec<_> = s
        .split('.')
        .map(str::parse::<u32>)
        .collect::<Result<_, _>>()
        .ok()?;
    p.try_into().ok()
}
fn valid(v: &str, exe: &[u8], sig: &[u8]) -> bool {
    verified_payload(&format!("Luma/{v}/"), exe, sig)
}
fn verified_payload(domain: &str, exe: &[u8], sig: &[u8]) -> bool {
    if sig.len() != 384 || exe.len() > 64 * 1024 * 1024 || !exe.starts_with(b"MZ") {
        return false;
    }
    // Keep the existing signing domain so prior publisher tooling stays compatible.
    let mut data = domain.as_bytes().to_vec();
    data.extend_from_slice(exe);
    unsafe {
        let mut alg = BCRYPT_ALG_HANDLE::default();
        let mut key = BCRYPT_KEY_HANDLE::default();
        let mut hash = [0u8; 32];
        if BCryptOpenAlgorithmProvider(
            &mut alg,
            BCRYPT_SHA256_ALGORITHM,
            PCWSTR::null(),
            Default::default(),
        )
        .is_err()
        {
            return false;
        }
        let ok = BCryptHash(alg, None, &data, &mut hash).is_ok();
        let _ = BCryptCloseAlgorithmProvider(alg, 0);
        if !ok
            || BCryptOpenAlgorithmProvider(
                &mut alg,
                BCRYPT_RSA_ALGORITHM,
                PCWSTR::null(),
                Default::default(),
            )
            .is_err()
        {
            return false;
        }
        let imported = BCryptImportKeyPair(
            alg,
            None,
            BCRYPT_RSAPUBLIC_BLOB,
            &mut key,
            include_bytes!("publisher.bin"),
            0,
        )
        .is_ok();
        let mut verified = false;
        if imported {
            let info = BCRYPT_PKCS1_PADDING_INFO {
                pszAlgId: BCRYPT_SHA256_ALGORITHM,
            };
            verified = BCryptVerifySignature(
                key,
                Some(&info as *const _ as _),
                &hash,
                sig,
                BCRYPT_PAD_PKCS1,
            )
            .is_ok();
            let _ = BCryptDestroyKey(key);
        }
        let _ = BCryptCloseAlgorithmProvider(alg, 0);
        verified
    }
}
pub fn launch() -> Option<()> {
    if !env!("CARGO_PKG_VERSION_PRE").is_empty() {
        return None;
    }
    let root = crate::hub::root();
    let config: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("options.json")).ok()?).ok()?;
    let folder = Path::new(config["updates"].as_str()?);
    if !folder.is_absolute() {
        return None;
    }
    let current = version(env!("CARGO_PKG_VERSION"))?;
    let (v, path) = fs::read_dir(folder)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let v = version(
                name.strip_prefix("Fynvi-")
                    .or_else(|| name.strip_prefix("Luma-"))?
                    .strip_suffix(".exe")?,
            )?;
            (v > current).then_some((v, entry.path()))
        })
        .max()?;
    let v = format!("{}.{}.{}", v[0], v[1], v[2]);
    let signature = path.with_extension("exe.sig");
    if fs::metadata(&signature).ok()?.len() != 384
        || fs::metadata(&path).ok()?.len() > 64 * 1024 * 1024
    {
        return None;
    }
    let exe = fs::read(path).ok()?;
    if !valid(&v, &exe, &fs::read(signature).ok()?) {
        return None;
    }
    let cache = root.join("Releases");
    fs::create_dir_all(&cache).ok()?;
    let file = cache.join(format!("Fynvi-{v}.exe"));
    if !file.exists() {
        let mut handle = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&file)
            .ok()?;
        handle.write_all(&exe).ok()?;
    }
    if fs::read(&file).ok()? != exe {
        return None;
    }
    let mut child = std::process::Command::new(file);
    if let Some(runtime) = crate::runtime::paths("libmpv-2.dll")
        .into_iter()
        .find(|p| p.is_file())
    {
        if let Some(dir) = runtime.parent() {
            child.env("LUMA_INSTALLED_RUNTIME_DIR", dir);
        }
    }
    child.spawn().ok()?;
    Some(())
}
#[test]
fn signed_release() {
    assert!(version("1.10.0") > version("1.9.0"));
    assert!(!valid("1.0.0", b"MZbroken", &[0; 384]));
    if let Ok(exe) = std::env::var("LUMA_SIGNED_TEST") {
        let bytes = fs::read(&exe).unwrap();
        let sig = fs::read(format!("{exe}.sig")).unwrap();
        assert!(valid(env!("CARGO_PKG_VERSION"), &bytes, &sig));
        assert!(!valid("999.0.0", &bytes, &sig));
    }
}

#[derive(Clone)]
pub struct Download {
    file: std::path::PathBuf,
    digest: String,
    version: String,
    signature: Vec<u8>,
}
fn digest(bytes: &[u8]) -> Option<String> {
    unsafe {
        let mut alg = BCRYPT_ALG_HANDLE::default();
        let mut hash = [0u8; 32];
        BCryptOpenAlgorithmProvider(
            &mut alg,
            BCRYPT_SHA256_ALGORITHM,
            PCWSTR::null(),
            Default::default(),
        )
        .ok()
        .ok()?;
        let result = BCryptHash(alg, None, bytes, &mut hash);
        let _ = BCryptCloseAlgorithmProvider(alg, 0);
        result.ok().ok()?;
        Some(hash.iter().map(|b| format!("{b:02x}")).collect())
    }
}
fn asset(bytes: &[u8]) -> Option<(String, String, String)> {
    let (tag, newer) = release_status(bytes, env!("CARGO_PKG_VERSION")).ok()?;
    if !newer
        || !tag
            .bytes()
            .all(|b| b.is_ascii_digit() || b == b'.' || b == b'v')
    {
        return None;
    }
    let r: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let v = tag.strip_prefix('v').unwrap_or(&tag);
    let name = format!("Fynvi-{v}-Setup.exe");
    let item = r["assets"].as_array()?.iter().find(|a| a["name"] == name)?;
    let sha = item["digest"].as_str()?.strip_prefix("sha256:")?;
    if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some((
        format!("/Eggbert76/Fynvi-Jellyfin/releases/download/{tag}/{name}"),
        name,
        sha.to_ascii_lowercase(),
    ))
}
pub fn download(progress: impl Fn(usize, usize)) -> Option<Download> {
    let meta = crate::server::Api::public_get(REBRAND_API).ok()?;
    let (path, name, expected) = asset(&meta)?;
    let parsed: serde_json::Value = serde_json::from_slice(&meta).ok()?;
    let total = parsed["assets"]
        .as_array()?
        .iter()
        .find(|a| a["name"] == name)?["size"]
        .as_u64()? as usize;
    // An independent pinned publisher signature is mandatory for in-app execution.
    let v = name
        .strip_prefix("Fynvi-")?
        .strip_suffix("-Setup.exe")?
        .to_owned();
    if total == 0 || total > 64 * 1024 * 1024 {
        return None;
    }
    let signature = crate::server::Api::release_asset(&format!("{path}.sig"), &|_| {}).ok()?;
    if signature.len() != 384 {
        return None;
    }
    let bytes = crate::server::Api::release_asset(&path, &|n| progress(n, total)).ok()?;
    if bytes.len() != total {
        return None;
    }
    if digest(&bytes)? != expected
        || !verified_payload(&format!("Fynvi/installer/{v}/"), &bytes, &signature)
    {
        return None;
    }
    let dir = crate::hub::root().join("Updates");
    fs::create_dir_all(&dir).ok()?;
    let file = dir.join(name);
    // Repair corrupt/partial old downloads via an atomic replacement.
    if fs::read(&file).ok().as_deref() != Some(bytes.as_slice()) {
        crate::session::atomic_write(&file, &bytes).ok()?;
    }
    Some(Download {
        file,
        digest: expected,
        version: v,
        signature,
    })
}
impl Download {
    pub fn install(&self) -> Option<()> {
        let bytes = fs::read(&self.file).ok()?;
        if version(&self.version)? <= version(env!("CARGO_PKG_VERSION"))?
            || digest(&bytes)? != self.digest
            || !verified_payload(
                &format!("Fynvi/installer/{}/", self.version),
                &bytes,
                &self.signature,
            )
        {
            return None;
        }
        let file = crate::w(self.file.to_str()?);
        let result = unsafe {
            windows::Win32::UI::Shell::ShellExecuteW(
                None,
                windows::core::w!("open"),
                PCWSTR(file.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
            )
        };
        (result.0 as usize > 32).then_some(())
    }
}
#[test]
fn foundation_installer_signature() {
    assert!(!verified_payload(
        "Fynvi/installer/4.2.0/",
        b"MZfake",
        &[0; 384]
    ));
    if let Ok(path) = std::env::var("FYNVI_SIGNED_INSTALLER_TEST") {
        let exe = fs::read(&path).unwrap();
        let sig = fs::read(format!("{path}.sig")).unwrap();
        let domain = format!("Fynvi/installer/{}/", env!("CARGO_PKG_VERSION"));
        assert!(verified_payload(&domain, &exe, &sig));
        assert!(!verified_payload("Fynvi/installer/99.0.0/", &exe, &sig));
        let mut changed = exe;
        changed[100] ^= 1;
        assert!(!verified_payload(&domain, &changed, &sig));
    }
}
#[test]
fn update_assets() {
    let sha = digest(b"abc").unwrap();
    assert_eq!(
        sha,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let mut r = serde_json::json!({"tag_name":"v99.2.0","assets":[{"name":"Fynvi-99.2.0-Setup.exe","digest":format!("sha256:{sha}")}]});
    // A preview never updates itself; stable builds accept the newer asset.
    assert_eq!(
        asset(r.to_string().as_bytes()).is_some(),
        env!("CARGO_PKG_VERSION_PRE").is_empty()
    );
    r["assets"][0]["digest"] = serde_json::Value::Null;
    assert!(asset(r.to_string().as_bytes()).is_none());
}
