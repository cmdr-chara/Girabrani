//! Stable releases from the public Girabrani repository.
use minisign_verify::{PublicKey, Signature};
use semver::Version;
use serde_json::Value;
use std::{io, time::Duration};

pub const RELEASES: &str = "https://github.com/cmdr-chara/Girabrani/releases/latest";
const API: &str = "https://api.github.com/repos/cmdr-chara/Girabrani/releases/latest";
// Minisign public key of the offline release key. Without it, no package is ever installed.
const PUBLIC_KEY: Option<&str> = option_env!("GIRABRANI_UPDATE_PUBKEY");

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
    let (data, signed) = match fetch_retrying(&manifest) {
        // The API response is not signed, so it can only point to the release page.
        Err(ureq::Error::StatusCode(404)) => (fetch(API, 0).map_err(io::Error::other)?, false),
        result => {
            let data = result.map_err(io::Error::other)?;
            let signed = match PUBLIC_KEY {
                Some(key) => {
                    let signature =
                        fetch_retrying(&format!("{manifest}.minisig")).map_err(io::Error::other)?;
                    authenticate(&data, &signature, key)?;
                    true
                }
                None => false,
            };
            (data, signed)
        }
    };
    parse(
        &serde_json::from_slice(&data)?,
        &Version::parse(env!("CARGO_PKG_VERSION")).unwrap(),
        signed,
    )
}

fn fetch_retrying(url: &str) -> Result<Vec<u8>, ureq::Error> {
    match fetch(url, 4) {
        Err(
            ureq::Error::Io(_)
            | ureq::Error::Timeout(_)
            | ureq::Error::HostNotFound
            | ureq::Error::StatusCode(500..=599),
        ) => {
            std::thread::sleep(Duration::from_secs(2));
            fetch(url, 4)
        }
        result => result,
    }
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

/// Checks the manifest bytes against a prehashed minisign signature from the release key.
fn authenticate(manifest: &[u8], signature: &[u8], key: &str) -> io::Result<()> {
    fn invalid<E>(_: E) -> io::Error {
        io::ErrorKind::InvalidData.into()
    }
    // Accept the bare key or the whole minisign.pub file.
    let key = key.lines().map(str::trim).rfind(|l| !l.is_empty());
    let key = PublicKey::from_base64(key.ok_or(io::ErrorKind::InvalidData)?).map_err(invalid)?;
    let signature =
        Signature::decode(std::str::from_utf8(signature).map_err(invalid)?).map_err(invalid)?;
    key.verify(manifest, &signature, false).map_err(invalid)
}

fn asset_name() -> Option<String> {
    match std::env::consts::OS {
        "macos" => Some(format!(
            "Girabrani-Setup-macos-{}.zip",
            std::env::consts::ARCH
        )),
        "windows" => Some(format!(
            "Girabrani-Setup-windows-{}.exe",
            std::env::consts::ARCH
        )),
        "linux" if !cfg!(target_env = "ohos") => {
            Some(format!("Girabrani-Setup-linux-{}", std::env::consts::ARCH))
        }
        _ => None,
    }
}

fn parse(data: &Value, current: &Version, signed: bool) -> io::Result<Option<Release>> {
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
    // Digest and size are trusted only from a manifest signed with the release key.
    let Some(name) = asset_name().filter(|_| signed) else {
        return Ok(Some(Release {
            version,
            package: None,
        }));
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

    // Test-only key pair; the private half was discarded after signing these fixtures.
    const KEY: &str = "RWTa1D2qZroohJhworBgYKPbwboaVe1lv1W244f8RwXO3fH/IP7p1rSG";
    const OTHER_KEY: &str = "RWQzybN/YyrB3oeyOcnmhllcdfRoWlUUc+soDBKe7UpFqo710kLZmwAr";
    const MANIFEST: &[u8] = b"{\"tag_name\":\"v0.1.1\"}\n";
    const SIGNATURE: &str = "untrusted comment: signature from minisign secret key
RUTa1D2qZroohAazIjrYeXT4ww/ahScvN5Hsd3l1wvdadupKp1VLnlTQsHVFs0of3kvHmRvf/mrLEdAm1pzMcsLeGQY3rbhfvgU=
trusted comment: timestamp:1798300000\tfile:Girabrani-updates.json
XuU95SP2AdEONTVxHt4B+1WFNeaWR9xQ4JrV4GqXFDyJZK+wlVfNJALgz6jd1CJ+GRK16lTCoQ0BRJ5hgea2Dw==
";

    #[test]
    fn manifest_requires_the_release_signature() {
        assert!(authenticate(MANIFEST, SIGNATURE.as_bytes(), KEY).is_ok());
        let file = format!("untrusted comment: minisign public key\n{KEY}\n");
        assert!(authenticate(MANIFEST, SIGNATURE.as_bytes(), &file).is_ok());
        let tampered = b"{\"tag_name\":\"v0.1.2\"}\n";
        assert!(authenticate(tampered, SIGNATURE.as_bytes(), KEY).is_err());
        assert!(authenticate(MANIFEST, b"", KEY).is_err());
        assert!(authenticate(MANIFEST, SIGNATURE.as_bytes(), OTHER_KEY).is_err());
        assert!(authenticate(MANIFEST, SIGNATURE.as_bytes(), "").is_err());
        let comment = SIGNATURE.replace("1798300000", "1798300001");
        assert!(authenticate(MANIFEST, comment.as_bytes(), KEY).is_err());
        // Same key id, but signed by another key.
        let forged = "untrusted comment: signature from minisign secret key
RUTa1D2qZroohFpEJ3IDRxu4YOYkbWr2UOxV9utzYbHaO8tfKXjgHSi0JQZ/3T7vQU6yT8QQy9/H2HcjMNIFII3FJ4vEMaFNdgk=
trusted comment: timestamp:1798300000\tfile:Girabrani-updates.json
PaUsQ+pn8wMRFRqos8UAuDTFMXRVg0PBQxP4lfaPlorZwgkbNtCz2TRXzKVpFLbMu7jBMjHEwxBODbZYsinoCw==
";
        assert!(authenticate(MANIFEST, forged.as_bytes(), KEY).is_err());
        // Legacy signatures sign the raw file and are refused.
        let legacy = "untrusted comment: signature from minisign secret key
RWTa1D2qZroohGOZk6fwv7J6nFZ7Suh2SzOVgUeoCSvvdGbrD8WVjz7ZfAWSIRSWwRXlHPYoCDPR/cJyr8p9ukvCAka2r0DPfwY=
trusted comment: timestamp:1798300000\tfile:Girabrani-updates.json
GCpwuCQuV2uq365nYrZiR7USkO9u94Nvqjkfm8Vut2FAP5IX5xrZ5c0VqexFrZXuu98N1DANLVhP6y2ZD+zqAg==
";
        assert!(authenticate(MANIFEST, legacy.as_bytes(), KEY).is_err());
    }

    #[test]
    fn stable_versions_only() {
        let current = Version::new(0, 1, 9);
        let mut data = json!({"draft":false,"prerelease":false,"tag_name":"v0.1.10","assets":[]});
        assert_eq!(
            parse(&data, &current, true).unwrap().unwrap().version,
            Version::new(0, 1, 10)
        );
        for tag in ["0.1.9", "v0.1.8", "v1.0.0-beta.1", "v0.1.9+build"] {
            data["tag_name"] = json!(tag);
            assert!(parse(&data, &current, true).unwrap().is_none());
        }
        data["tag_name"] = json!("v0.2.0");
        for flag in ["draft", "prerelease"] {
            data[flag] = json!(true);
            assert!(parse(&data, &current, true).is_err());
            data[flag] = json!(false);
        }
    }

    #[test]
    fn matches_only_the_expected_verified_asset() {
        let Some(name) = asset_name() else {
            return;
        };
        let current = Version::new(0, 1, 0);
        let mut data = json!({"draft":false,"prerelease":false,"tag_name":"v0.1.1",
            "assets":[{"state":"uploaded","name":name,"size":100,"digest":format!("sha256:{}", "a".repeat(64)),
            "browser_download_url":format!("https://github.com/cmdr-chara/Girabrani/releases/download/v0.1.1/{name}")}]});
        assert!(
            parse(&data, &current, true)
                .unwrap()
                .unwrap()
                .package
                .is_some()
        );
        let unsigned = parse(&data, &current, false).unwrap().unwrap();
        assert_eq!(unsigned.version, Version::new(0, 1, 1));
        assert!(unsigned.package.is_none());
        for field in ["name", "size", "digest", "browser_download_url", "state"] {
            let mut bad = data.clone();
            bad["assets"][0][field] = json!("invalid");
            assert!(
                parse(&bad, &current, true)
                    .unwrap()
                    .unwrap()
                    .package
                    .is_none()
            );
        }
        data["assets"] = json!([]);
        assert!(
            parse(&data, &current, true)
                .unwrap()
                .unwrap()
                .package
                .is_none()
        );
    }
}
