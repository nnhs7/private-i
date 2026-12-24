use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

pub const CANCELLED: &str = "cancelled";

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().timeout_connect(Some(Duration::from_secs(30))).user_agent("PrivateI").build().into()
}

pub struct Release {
    pub version: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

pub fn latest_release(repo: &str) -> Result<Option<Release>> {
    let body = agent().get(format!("https://api.github.com/repos/{repo}/releases/latest")).header("Accept", "application/vnd.github+json").call()?.into_body().read_to_string()?;
    Ok(parse_release(&serde_json::from_str(&body)?))
}

fn parse_release(v: &serde_json::Value) -> Option<Release> {
    let version = v["tag_name"].as_str()?.trim_start_matches('v').to_string();
    let asset = v["assets"].as_array()?.iter().find(|a| a["name"].as_str().is_some_and(|n| n.ends_with("_x64-setup.exe")))?;
    Some(Release {
        version,
        url: asset["browser_download_url"].as_str()?.to_string(),
        size: asset["size"].as_u64()?,
        sha256: asset["digest"].as_str()?.strip_prefix("sha256:")?.to_string(),
    })
}

pub fn run_installer(path: &Path) -> Result<()> {
    std::process::Command::new(path).args(["/P", "/UPDATE", "/R"]).spawn()?;
    Ok(())
}

fn part_path(dest: &Path) -> PathBuf {
    let mut p = dest.as_os_str().to_owned();
    p.push(".part");
    p.into()
}

fn sha256_hex(path: &Path) -> Result<String> {
    let mut f = File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

pub fn download(url: &str, dest: &Path, size: u64, sha256: &str, cancel: &AtomicBool, mut progress: impl FnMut(u64)) -> Result<()> {
    let part = part_path(dest);
    let mut have = fs::metadata(&part).map_or(0, |m| m.len());
    if have > size {
        have = 0;
    }
    if have < size {
        let resp = agent().get(url).header("Range", format!("bytes={have}-")).call()?;
        if resp.status() != 206 {
            have = 0;
        }
        let mut file = OpenOptions::new().create(true).write(true).truncate(false).open(&part)?;
        file.set_len(have)?;
        file.seek(SeekFrom::End(0))?;
        let mut body = resp.into_body().into_reader();
        let mut buf = vec![0; 1 << 20];
        progress(have);
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(CANCELLED.into());
            }
            let n = body.read(&mut buf)?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])?;
            have += n as u64;
            progress(have);
        }
        file.sync_all()?;
        if have != size {
            return Err(format!("download stopped at {have} of {size} bytes").into());
        }
    }
    if sha256_hex(&part)? != sha256 {
        fs::remove_file(&part)?;
        return Err("downloaded file failed the SHA-256 check".into());
    }
    fs::rename(&part, dest)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_json_is_parsed() {
        let v = serde_json::json!({
            "tag_name": "v0.4.0",
            "assets": [
                {"name": "x.sig", "size": 1, "browser_download_url": "u0", "digest": "sha256:00"},
                {"name": "Private.I_0.4.0_x64-setup.exe", "size": 9, "browser_download_url": "u1", "digest": "sha256:ab"}
            ]
        });
        let r = parse_release(&v).unwrap();
        assert_eq!((r.version.as_str(), r.url.as_str(), r.size, r.sha256.as_str()), ("0.4.0", "u1", 9, "ab"));
        assert!(parse_release(&serde_json::json!({"tag_name": "v1", "assets": []})).is_none());
    }

    #[test]
    fn complete_part_is_verified_without_network() {
        let dir = std::env::temp_dir().join(format!("privatei-net-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("m.gguf");
        let data = b"hello";
        let good = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
        let none = AtomicBool::new(false);

        fs::write(part_path(&dest), data).unwrap();
        assert!(download("http://invalid.invalid/", &dest, 5, &"0".repeat(64), &none, |_| {}).is_err());
        assert!(!part_path(&dest).exists());

        fs::write(part_path(&dest), data).unwrap();
        download("http://invalid.invalid/", &dest, 5, good, &none, |_| {}).unwrap();
        assert_eq!(fs::read(&dest).unwrap(), data);
        assert!(!part_path(&dest).exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}
