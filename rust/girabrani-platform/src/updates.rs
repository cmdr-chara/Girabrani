//! Stable releases from the public Girabrani repository.
use semver::Version;
use serde_json::Value;
use std::{io, time::Duration};

pub const RELEASES: &str = "https://github.com/cmdr-chara/Girabrani/releases/latest";
const API: &str = "https://api.github.com/repos/cmdr-chara/Girabrani/releases/latest";

#[derive(Debug)]
pub struct Release {
    pub version: Version,
    pub package: Option<Package>,
}

#[derive(Debug)]
pub struct Package {
    pub(crate) url: String,
    pub(crate) digest: String,
    pub(crate) size: u64,
}

pub fn check() -> io::Result<Option<Release>> {
    // The static release asset keeps shared networks off GitHub's anonymous API quota.
    let manifest = format!("{RELEASES}/download/Girabrani-updates.json");
    let result = match fetch(&manifest, 4) {
        Err(
            ureq::Error::Io(_)
            | ureq::Error::Timeout(_)
            | ureq::Error::HostNotFound
            | ureq::Error::StatusCode(500..=599),
        ) => {
            std::thread::sleep(Duration::from_secs(2));
            fetch(&manifest, 4)
        }
        result => result,
    };
    match result {
        Err(ureq::Error::StatusCode(404)) => fetch(API, 0),
        result => result,
    }
    .map_err(io::Error::other)
    .and_then(|data| {
        parse(
            &serde_json::from_slice(&data)?,
            &Version::parse(env!("CARGO_PKG_VERSION")).unwrap(),
        )
    })
}

fn fetch(url: &str, redirects: u32) -> Result<Vec<u8>, ureq::Error> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(redirects)
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into();
    let mut response = agent
        .get(url)
        .header(
            "User-Agent",
            concat!("Girabrani/", env!("CARGO_PKG_VERSION")),
        )
        .call()?;
    response
        .body_mut()
        .with_config()
        .limit(1024 * 1024)
        .read_to_vec()
}

fn parse(data: &Value, current: &Version) -> io::Result<Option<Release>> {
    if data["draft"] != false || data["prerelease"] != false {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let tag = data["tag_name"]
        .as_str()
        .ok_or(io::ErrorKind::InvalidData)?;
    let version = Version::parse(tag.strip_prefix('v').unwrap_or(tag))
        .map_err(|_| io::ErrorKind::InvalidData)?;
    if !version.pre.is_empty() || !version.build.is_empty() || version <= *current {
        return Ok(None);
    }
    let name = match std::env::consts::OS {
        "macos" => format!("Girabrani-Setup-macos-{}.zip", std::env::consts::ARCH),
        "windows" => format!("Girabrani-Setup-windows-{}.exe", std::env::consts::ARCH),
        "linux" if !cfg!(target_env = "ohos") => {
            format!("Girabrani-Setup-linux-{}", std::env::consts::ARCH)
        }
        _ => {
            return Ok(Some(Release {
                version,
                package: None,
            }));
        }
    };
    // Only accept exact release paths. Redirects to GitHub storage happen after this check.
    let url = format!("https://github.com/cmdr-chara/Girabrani/releases/download/{tag}/{name}");
    let assets = data["assets"]
        .as_array()
        .ok_or(io::ErrorKind::InvalidData)?;
    let package = assets
        .iter()
        .find(|a| a["name"] == name && a["browser_download_url"] == url && a["state"] == "uploaded")
        .and_then(|asset| {
            let digest = asset["digest"].as_str()?.strip_prefix("sha256:")?;
            let size = asset["size"].as_u64()?;
            if digest.len() != 64
                || !digest.bytes().all(|c| c.is_ascii_hexdigit())
                || !(1..=256 * 1024 * 1024).contains(&size)
            {
                return None;
            }
            Some(Package {
                url,
                digest: digest.to_ascii_lowercase(),
                size,
            })
        });
    Ok(Some(Release { version, package }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn stable_versions_only() {
        let current = Version::new(0, 1, 9);
        let mut data = json!({"draft":false,"prerelease":false,"tag_name":"v0.1.10","assets":[]});
        assert_eq!(
            parse(&data, &current).unwrap().unwrap().version,
            Version::new(0, 1, 10)
        );
        for tag in ["0.1.9", "v0.1.8", "v1.0.0-beta.1", "v0.1.9+build"] {
            data["tag_name"] = json!(tag);
            assert!(parse(&data, &current).unwrap().is_none());
        }
        data["tag_name"] = json!("v0.2.0");
        for flag in ["draft", "prerelease"] {
            data[flag] = json!(true);
            assert!(parse(&data, &current).is_err());
            data[flag] = json!(false);
        }
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn matches_only_the_expected_verified_asset() {
        let name = format!("Girabrani-Setup-macos-{}.zip", std::env::consts::ARCH);
        let current = Version::new(0, 1, 0);
        let mut data = json!({"draft":false,"prerelease":false,"tag_name":"v0.1.1",
            "assets":[{"state":"uploaded","name":name,"size":100,"digest":format!("sha256:{}", "a".repeat(64)),
            "browser_download_url":format!("https://github.com/cmdr-chara/Girabrani/releases/download/v0.1.1/{name}")}]});
        assert!(parse(&data, &current).unwrap().unwrap().package.is_some());
        for field in ["name", "size", "digest", "browser_download_url", "state"] {
            let mut bad = data.clone();
            bad["assets"][0][field] = json!("invalid");
            assert!(parse(&bad, &current).unwrap().unwrap().package.is_none());
        }
        data["assets"] = json!([]);
        assert!(parse(&data, &current).unwrap().unwrap().package.is_none());
    }
}
