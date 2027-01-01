mod http;
mod install;
use cursorlite::{Language, file, wide};
pub use install::install;
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    ptr::{null, null_mut},
    sync::Arc,
    time::{Duration, SystemTime},
};
use windows_sys::{Win32::UI::Shell::ShellExecuteW, core::w};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const REPO: &str = "/lorymasia/CursorLite";
const MAX_SIZE: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Error {
    Network,
    Verify,
    Install,
    Recovery,
    Busy,
}
impl Error {
    pub fn message(self, l: Language) -> &'static str {
        match self {
            Self::Network => l.text(
                "GitHub non disponibile. Riprova più tardi.",
                "GitHub is unavailable. Try again later.",
            ),
            Self::Verify => l.text(
                "Verifica del file non riuscita. Aggiornamento annullato.",
                "File verification failed. Update cancelled.",
            ),
            Self::Install => l.text(
                "Installazione non riuscita. Verifica i permessi della cartella.",
                "Installation failed. Check folder permissions.",
            ),
            Self::Recovery => l.text(
                "Ripristino automatico non riuscito. Controlla la copia .bak accanto a CursorLite.",
                "Automatic recovery failed. Check the .bak copy next to CursorLite.",
            ),
            Self::Busy => l.text(
                "Torna alle impostazioni e riprova con il motore attivo.",
                "Return to Settings and retry with the engine running.",
            ),
        }
    }
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    size: usize,
    digest: Option<String>,
    browser_download_url: String,
}
#[derive(Clone, Debug)]
pub struct Update {
    pub version: Version,
    size: usize,
    hash: String,
}
pub struct Download(Vec<u8>);

fn windows_x64(bytes: &[u8]) -> bool {
    if !bytes.starts_with(b"MZ") {
        return false;
    }
    let Some(offset) = bytes.get(60..64).and_then(|b| <[u8; 4]>::try_from(b).ok()) else {
        return false;
    };
    let pos = u32::from_le_bytes(offset) as usize;
    bytes.get(pos..).is_some_and(|pe| {
        pe.starts_with(b"PE\0\0\x64\x86") && pe.get(24..26) == Some(&[0x0b, 0x02])
    })
}
fn digest(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::from("sha256:");
    for byte in Sha256::digest(bytes) {
        write!(&mut out, "{byte:02x}").unwrap();
    }
    out
}
fn parse(data: &[u8], installed: &str) -> Result<Option<Update>, Error> {
    let release: Release = serde_json::from_slice(data).map_err(|_| Error::Verify)?;
    let v = release.tag_name.strip_prefix('v').ok_or(Error::Verify)?;
    let version = Version::parse(v).map_err(|_| Error::Verify)?;
    if release.draft || release.prerelease || !version.pre.is_empty() || !version.build.is_empty() {
        return Err(Error::Verify);
    }
    if version <= Version::parse(installed).map_err(|_| Error::Verify)? {
        return Ok(None);
    }
    let asset = release
        .assets
        .into_iter()
        .find(|a| a.name == "CursorLite.exe")
        .ok_or(Error::Verify)?;
    let hash = asset.digest.ok_or(Error::Verify)?;
    if !(1..=MAX_SIZE).contains(&asset.size)
        || asset.browser_download_url
            != format!("https://github.com{REPO}/releases/download/v{version}/CursorLite.exe")
        || !hash
            .strip_prefix("sha256:")
            .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(Error::Verify);
    }
    Ok(Some(Update {
        version,
        size: asset.size,
        hash,
    }))
}
fn latest(installed: &str) -> Result<Option<Update>, Error> {
    parse(
        &http::get(
            "api.github.com",
            &format!("/repos{REPO}/releases/latest"),
            512 * 1024,
            false,
        )?,
        installed,
    )
}
pub fn due() -> bool {
    file()
        .with_extension("last-check")
        .metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_none_or(|age| age >= Duration::from_secs(86400))
}
pub fn check() -> Result<Option<Update>, Error> {
    let stamp = file().with_extension("last-check");
    if let Some(dir) = stamp.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let _ = fs::write(stamp, []);
    latest(VERSION)
}
impl Update {
    pub fn notes(&self) {
        let url = wide(&format!(
            "https://github.com{REPO}/releases/tag/v{}",
            self.version
        ));
        unsafe {
            ShellExecuteW(null_mut(), w!("open"), url.as_ptr(), null(), null(), 1);
        }
    }
    fn verify(&self, bytes: Vec<u8>) -> Result<Arc<Download>, Error> {
        if bytes.len() != self.size || !windows_x64(&bytes) || digest(&bytes) != self.hash {
            return Err(Error::Verify);
        }
        Ok(Arc::new(Download(bytes)))
    }
    pub fn download(&self) -> Result<Arc<Download>, Error> {
        let path = format!("{REPO}/releases/download/v{}/CursorLite.exe", self.version);
        self.verify(http::get("github.com", &path, self.size, true)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Vec<u8> {
        let mut bytes = vec![0; 90];
        bytes[..2].copy_from_slice(b"MZ");
        bytes[60] = 64;
        bytes[64..70].copy_from_slice(b"PE\0\0\x64\x86");
        bytes[88..].copy_from_slice(&[0x0b, 0x02]);
        bytes
    }
    fn sample() -> serde_json::Value {
        serde_json::json!({"draft":false,"prerelease":false,"tag_name":"v1.10.0","assets":[{
            "name":"CursorLite.exe","size":90,"digest":digest(&fixture()),
            "browser_download_url":"https://github.com/lorymasia/CursorLite/releases/download/v1.10.0/CursorLite.exe"
        }]})
    }
    #[test]
    fn stable_upgrade_only() {
        let data = sample().to_string();
        assert!(parse(data.as_bytes(), "1.10.0").unwrap().is_none());
        assert!(parse(data.as_bytes(), "2.0.0").unwrap().is_none());
        let release = parse(data.as_bytes(), "1.2.0").unwrap().unwrap();
        assert!(release.verify(fixture()).is_ok());
        let mut changed = fixture();
        changed[42] = 1;
        assert!(release.verify(changed).is_err());
        assert!(!windows_x64(b"MZ"));
        assert!(release.verify(b"MZo".to_vec()).is_err());
    }
    #[test]
    fn reject_invalid_sources() {
        for (field, val) in [
            ("/draft", true.into()),
            ("/prerelease", true.into()),
            ("/tag_name", "v2/other".into()),
            ("/assets/0/digest", serde_json::Value::Null),
            ("/assets/0/size", (MAX_SIZE + 1).into()),
            (
                "/assets/0/browser_download_url",
                "https://example.org".into(),
            ),
        ] {
            let mut r = sample();
            *r.pointer_mut(field).unwrap() = val;
            assert!(parse(r.to_string().as_bytes(), "1.0.0").is_err());
        }
    }
    #[test]
    #[ignore = "requires GitHub access"]
    fn public_download() {
        let release = latest("0.0.0").unwrap().unwrap();
        let data = release.download().unwrap();
        println!("Verified {} ({} bytes)", release.version, data.0.len());
    }
}
