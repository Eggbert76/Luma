use std::{fs, io::Write, path::Path};
use windows::{core::PCWSTR, Win32::Security::Cryptography::*};
const RELEASE_API: &str = "/repos/Eggbert76/Luma-Jellyfin/releases/latest";

const REBRAND_API: &str = "/repos/Eggbert76/Fynvi-Jellyfin/releases/latest";
const REBRAND_PAGE: &str = "https://github.com/Eggbert76/Fynvi-Jellyfin/releases/latest";
const PREVIEW_API: &str = "/repos/Eggbert76/Fynvi-Jellyfin/releases?per_page=30";
const PREVIEW_PAGE: &str = "https://github.com/Eggbert76/Fynvi-Jellyfin/releases";
const MAX_INSTALLER: usize = 64 * 1024 * 1024;
/// Alpha builds install beside Fynvi under their own identity, so neither
/// channel may replace one.
pub const MANUAL: &str = "Alpha builds are updated manually. Your stable installation is separate.";
pub fn manual() -> bool {
    env!("CARGO_PKG_VERSION_PRE").starts_with("alpha")
}
/// Say what went wrong in terms of GitHub; server errors mention Jellyfin.
fn reason(error: String) -> String {
    if error.starts_with("Access denied") || error.contains("HTTP 429") {
        "GitHub is limiting requests from this connection. Try again later."
    } else if error.contains("HTTP ") {
        "GitHub returned an error. Try again later."
    } else {
        "Could not reach GitHub. Check your internet connection, then try again."
    }
    .into()
}
fn fetch(preview: bool) -> Result<Vec<u8>, String> {
    use crate::server::Api;
    if preview {
        Api::public_get(PREVIEW_API)
    } else {
        Api::public_get(REBRAND_API).or_else(|_| Api::public_get(RELEASE_API))
    }
    .map_err(reason)
}
pub fn public_status(preview: bool) -> Result<(String, bool), String> {
    if manual() {
        return Err(MANUAL.into());
    }
    release_status(&fetch(preview)?, env!("CARGO_PKG_VERSION"), preview)
}
pub fn open_release(preview: bool) {
    let page = if preview { PREVIEW_PAGE } else { REBRAND_PAGE };
    unsafe {
        let _ = windows::Win32::UI::Shell::ShellExecuteW(
            None,
            windows::core::w!("open"),
            PCWSTR(crate::w(page).as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
        );
    }
}
/// The release a channel offers. Stable is GitHub's latest full release;
/// preview is the highest version among full releases, betas and candidates.
fn offered(bytes: &[u8], preview: bool) -> Result<(serde_json::Value, [u32; 5]), String> {
    let feed: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|_| "GitHub sent an unreadable reply. Try again.")?;
    let parse = |r: &serde_json::Value| {
        let tag = r["tag_name"].as_str()?;
        version(tag.strip_prefix('v').unwrap_or(tag))
    };
    if preview {
        feed.as_array()
            .into_iter()
            .flatten()
            .filter(|r| r["draft"] != true)
            .filter_map(|r| Some((r.clone(), parse(r)?)))
            .max_by_key(|(_, v)| *v)
            .ok_or("No release was found on GitHub.".into())
    } else {
        let v = parse(&feed)
            .filter(|v| v[3] == FINAL && feed["prerelease"] != true)
            .ok_or("GitHub did not name a stable release. Try again later.")?;
        Ok((feed, v))
    }
}
fn release_status(bytes: &[u8], installed: &str, preview: bool) -> Result<(String, bool), String> {
    let (release, offered) = offered(bytes, preview)?;
    let current = version(installed).ok_or("Invalid installed version")?;
    let tag = release["tag_name"].as_str().unwrap_or_default();
    Ok((tag.to_owned(), offered > current))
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
            release_status(&bytes, "2.2.0", false).unwrap(),
            (tag.to_string(), newer)
        );
    }
    for bad in [
        "{}",
        "not json",
        r#"{"tag_name":"v2.3.0-beta"}"#,
        r#"{"tag_name":"v2.3.0-beta.1"}"#,
        r#"{"tag_name":"v2.3.0","prerelease":true}"#,
    ] {
        assert!(release_status(bad.as_bytes(), "2.2.0", false).is_err());
    }
    assert_eq!(
        RELEASE_API,
        "/repos/Eggbert76/Luma-Jellyfin/releases/latest"
    );
}
const FINAL: u32 = 3;
/// `X.Y.Z`, or `X.Y.Z-beta.N` and `-rc.N`, in release order. Anything else,
/// alphas included, is never offered as an update.
fn version(s: &str) -> Option<[u32; 5]> {
    let number = |s: &str| {
        s.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| s.parse::<u32>().ok())?
    };
    let (core, pre) = s.split_once('-').map_or((s, None), |(a, b)| (a, Some(b)));
    let core: [u32; 3] = core
        .split('.')
        .map(number)
        .collect::<Option<Vec<_>>>()?
        .try_into()
        .ok()?;
    let (stage, n) = match pre {
        None => (FINAL, 0),
        Some(pre) => match pre.split_once('.')? {
            ("beta", n) => (1, number(n)?),
            ("rc", n) => (2, number(n)?),
            _ => return None,
        },
    };
    Some([core[0], core[1], core[2], stage, n])
}
#[test]
fn engine_release_channels_never_go_backwards() {
    let order = [
        "4.4.1",
        "4.5.0-beta.1",
        "4.5.0-beta.10",
        "4.5.0-rc.1",
        "4.5.0",
        "4.5.1-beta.1",
    ];
    assert!(order.windows(2).all(|v| version(v[0]) < version(v[1])));
    for bad in [
        "4.5",
        "+4.5.0",
        "4.5.0-alpha.1",
        "4.5.0-beta",
        "4.5.0-beta.1.2",
        "4.5.0-",
        "",
    ] {
        assert!(version(bad).is_none(), "{bad}");
    }
    let feed = |tags: &[&str]| {
        serde_json::json!(tags
            .iter()
            .map(|t| serde_json::json!({"tag_name":t,"draft":t.starts_with("v9")}))
            .collect::<Vec<_>>())
        .to_string()
        .into_bytes()
    };
    let check =
        |tags: &[&str], installed: &str| release_status(&feed(tags), installed, true).unwrap();
    // GitHub lists by date, so a later 4.4 fix may come first. Drafts are ignored.
    let tags = [
        "v9.0.0",
        "v4.4.2",
        "v4.5.0-beta.2",
        "v4.5.0-beta.1",
        "v4.5.0-alpha.9",
    ];
    assert_eq!(check(&tags, "4.4.1"), ("v4.5.0-beta.2".into(), true));
    assert!(!check(&tags, "4.5.0-beta.2").1);
    assert!(!check(&tags, "4.5.0").1);
    assert!(check(&["v4.5.0"], "4.5.0-rc.3").1);
    // Leaving the preview channel keeps the preview until a newer stable exists.
    for (tag, newer) in [("v4.4.2", false), ("v4.5.0", true)] {
        let stable = serde_json::json!({"tag_name":tag}).to_string();
        let status = release_status(stable.as_bytes(), "4.5.0-beta.2", false).unwrap();
        assert_eq!(status.1, newer);
    }
    assert!(release_status(&feed(&[]), "4.4.1", true).is_err());
    assert!(
        reason("Server returned HTTP 500. Check your server address.".into()).contains("GitHub")
    );
}
fn valid(v: &str, exe: &[u8], sig: &[u8]) -> bool {
    verified_payload(&format!("Luma/{v}/"), exe, sig)
}
fn verified_payload(domain: &str, exe: &[u8], sig: &[u8]) -> bool {
    if sig.len() != 384 || exe.len() > MAX_INSTALLER || !exe.starts_with(b"MZ") {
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
            (v[3] == FINAL && v > current).then_some((v, entry.path()))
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
struct Offer {
    path: String,
    name: String,
    version: String,
    digest: String,
    size: usize,
}
fn asset(bytes: &[u8], preview: bool) -> Result<Offer, String> {
    let (tag, newer) = release_status(bytes, env!("CARGO_PKG_VERSION"), preview)?;
    if !newer {
        return Err("You already have this version or a newer one.".into());
    }
    let (release, _) = offered(bytes, preview)?;
    let version = tag.strip_prefix('v').unwrap_or(&tag).to_owned();
    let name = format!("Fynvi-{version}-Setup.exe");
    let item = release["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|a| a["name"] == name)
        .ok_or("This release has no Windows installer yet. Try again later.")?;
    let digest = item["digest"]
        .as_str()
        .and_then(|d| d.strip_prefix("sha256:"))
        .filter(|d| d.len() == 64 && d.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("GitHub has no SHA-256 for this installer, so it cannot be verified.")?
        .to_ascii_lowercase();
    let size = item["size"].as_u64().unwrap_or(0) as usize;
    if size == 0 || size > MAX_INSTALLER {
        return Err("This installer has an unexpected size and was not downloaded.".into());
    }
    Ok(Offer {
        path: format!("/Eggbert76/Fynvi-Jellyfin/releases/download/{tag}/{name}"),
        name,
        version,
        digest,
        size,
    })
}
/// Both checks are required: GitHub's digest, and the pinned publisher key.
fn verify(offer: &Offer, exe: &[u8], signature: &[u8]) -> Result<(), String> {
    if exe.len() != offer.size {
        return Err("The download was incomplete. Try again.".into());
    }
    if digest(exe).as_deref() != Some(offer.digest.as_str()) {
        return Err("The download does not match GitHub’s SHA-256 and was discarded.".into());
    }
    if !verified_payload(
        &format!("Fynvi/installer/{}/", offer.version),
        exe,
        signature,
    ) {
        return Err("The installer is not signed by the Fynvi publisher and was discarded.".into());
    }
    Ok(())
}
pub fn download(preview: bool, progress: impl Fn(usize, usize)) -> Result<Download, String> {
    use crate::server::Api;
    if manual() {
        return Err(MANUAL.into());
    }
    let offer = asset(&fetch(preview)?, preview)?;
    // An independent pinned publisher signature is mandatory for in-app execution.
    let signature = Api::release_asset(&format!("{}.sig", offer.path), &|_| {}).map_err(|e| {
        if e.contains("HTTP 404") {
            "This release has no publisher signature, so Fynvi will not install it.".into()
        } else {
            reason(e)
        }
    })?;
    let bytes = Api::release_asset(&offer.path, &|n| progress(n, offer.size)).map_err(reason)?;
    verify(&offer, &bytes, &signature)?;
    let unsaved = |_| "The installer could not be saved. Check free disk space.".to_owned();
    let dir = crate::hub::root().join("Updates");
    fs::create_dir_all(&dir).map_err(|e| unsaved(e.to_string()))?;
    let file = dir.join(&offer.name);
    // Repair corrupt/partial old downloads via an atomic replacement.
    if fs::read(&file).ok().as_deref() != Some(bytes.as_slice()) {
        crate::session::atomic_write(&file, &bytes).map_err(|e| unsaved(e.to_string()))?;
    }
    Ok(Download {
        file,
        digest: offer.digest,
        version: offer.version,
        signature,
    })
}
impl Download {
    /// On failure, also says whether this verified file can still be installed.
    pub fn install(&self) -> Result<(), (&'static str, bool)> {
        const CHANGED: (&str, bool) = (
            "The downloaded installer changed on disk. Download it again.",
            false,
        );
        let bytes = fs::read(&self.file).map_err(|_| CHANGED)?;
        if version(&self.version) <= version(env!("CARGO_PKG_VERSION"))
            || digest(&bytes).as_ref() != Some(&self.digest)
            || !verified_payload(
                &format!("Fynvi/installer/{}/", self.version),
                &bytes,
                &self.signature,
            )
        {
            return Err(CHANGED);
        }
        let file = crate::w(self.file.to_str().ok_or(CHANGED)?);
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
        if result.0 as usize > 32 {
            Ok(())
        } else {
            Err((
                "Setup did not start, or its Windows prompt was declined. Select Install to try again.",
                true,
            ))
        }
    }
}
#[test]
fn foundation_installer_signature() {
    assert!(!verified_payload(
        "Fynvi/installer/4.2.0/",
        b"MZfake",
        &[0; 384]
    ));
    // Points at a published installer beside its .sig, for example 4.4.0's.
    if let Ok(path) = std::env::var("FYNVI_SIGNED_INSTALLER_TEST") {
        let exe = fs::read(&path).unwrap();
        let sig = fs::read(format!("{path}.sig")).unwrap();
        let name = Path::new(&path).file_name().unwrap().to_str().unwrap();
        let v = name.strip_prefix("Fynvi-").unwrap();
        let v = v.strip_suffix("-Setup.exe").unwrap();
        let offer = |version: &str, exe: &[u8]| Offer {
            path: String::new(),
            name: name.into(),
            version: version.into(),
            digest: digest(exe).unwrap(),
            size: exe.len(),
        };
        let genuine = offer(v, &exe);
        assert_eq!(verify(&genuine, &exe, &sig), Ok(()));
        let refused = |offer: &Offer, exe: &[u8], sig: &[u8]| verify(offer, exe, sig).unwrap_err();
        assert!(refused(&genuine, &exe[1..], &sig).contains("incomplete"));
        let mut changed = exe.clone();
        changed[100] ^= 1;
        assert!(refused(&genuine, &changed, &sig).contains("SHA-256"));
        // Altered on GitHub too, so the digest agrees: the signature decides.
        assert!(refused(&offer(v, &changed), &changed, &sig).contains("not signed"));
        assert!(refused(&genuine, &exe, &[]).contains("not signed"));
        assert!(refused(&genuine, &exe, &[7; 384]).contains("not signed"));
        // An older signed installer renamed as a newer version.
        assert!(refused(&offer("99.0.0", &exe), &exe, &sig).contains("not signed"));
    }
}
#[test]
fn update_assets() {
    let sha = digest(b"abc").unwrap();
    assert_eq!(
        sha,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let mut r = serde_json::json!({"tag_name":"v99.2.0","assets":[{"name":"Fynvi-99.2.0-Setup.exe","digest":format!("sha256:{sha}"),"size":3}]});
    let error = |r: &serde_json::Value| asset(r.to_string().as_bytes(), false).err();
    // An alpha build is never offered an update.
    if manual() {
        assert!(error(&r).is_some());
        return;
    }
    assert_eq!(error(&r), None);
    let whole = r.clone();
    r["assets"][0]["digest"] = serde_json::Value::Null;
    assert!(error(&r).unwrap().contains("SHA-256"));
    r = whole.clone();
    r["assets"][0]["size"] = serde_json::json!(MAX_INSTALLER + 1);
    assert!(error(&r).unwrap().contains("size"));
    r = whole.clone();
    r["assets"][0]["name"] = "Other.exe".into();
    assert!(error(&r).unwrap().contains("no Windows installer"));
    r = whole;
    r["tag_name"] = "v1.0.0".into();
    assert!(error(&r).unwrap().contains("already"));
}
