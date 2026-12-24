//! The Japanese dictionary behind lyric readings, downloaded only when the listener asks.
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Cursor, Read},
    path::Path,
    time::Duration,
};

// Published by lindera for the version pinned in girabrani-lyrics. Change them together.
const URL: &str =
    "https://github.com/lindera/lindera/releases/download/v7.4.2/lindera-ipadic-7.4.2.zip";
const SHA256: [u8; 32] = [
    0x35, 0x1e, 0x03, 0xfb, 0x1b, 0x03, 0x38, 0x1e, 0x61, 0xc4, 0x41, 0x66, 0xdf, 0xb1, 0xb6, 0xb4,
    0x96, 0xc0, 0x16, 0xa6, 0x9d, 0x8c, 0x26, 0x1b, 0x2c, 0xfe, 0x19, 0xd3, 0xa3, 0x0b, 0x64, 0x46,
];
const SIZE: usize = 10_519_913;
const FILES: [&str; 10] = [
    "NOTICE.txt",
    "char_def.bin",
    "dict.trie",
    "dict.vals",
    "dict.valsidx",
    "dict.words",
    "dict.wordsidx",
    "matrix.mtx",
    "metadata.json",
    "unk.bin",
];

/// Downloads the dictionary into `folder`, reporting the percentage as it goes.
/// The folder appears only once every file is in place.
pub fn download_dictionary(folder: &Path, progress: impl FnMut(u8)) -> io::Result<()> {
    install(&fetch(progress)?, SHA256, folder)
}

fn fetch(mut progress: impl FnMut(u8)) -> io::Result<Vec<u8>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        // GitHub hands release files over to its storage host.
        .max_redirects(3)
        .timeout_connect(Some(Duration::from_secs(12)))
        .timeout_global(Some(Duration::from_secs(300)))
        .build()
        .into();
    let mut response = agent.get(URL).call().map_err(io::Error::other)?;
    let mut reader = response.body_mut().as_reader().take(SIZE as u64 + 1);
    let mut archive = Vec::with_capacity(SIZE);
    let mut chunk = vec![0; 64 * 1024];
    let mut shown = 0;
    loop {
        let count = reader.read(&mut chunk)?;
        if count == 0 {
            return Ok(archive);
        }
        archive.extend_from_slice(&chunk[..count]);
        let percent = (archive.len() * 100 / SIZE).min(100) as u8;
        if percent != shown {
            shown = percent;
            progress(percent);
        }
    }
}

fn install(archive: &[u8], expected: [u8; 32], folder: &Path) -> io::Result<()> {
    let digest: [u8; 32] = Sha256::digest(archive).into();
    if digest != expected {
        return Err(io::Error::other(
            "the dictionary does not match its checksum",
        ));
    }
    let partial = folder.with_extension("partial");
    let _ = fs::remove_dir_all(&partial);
    fs::create_dir_all(&partial)?;
    let unpacked = unpack(archive, &partial).and_then(|()| {
        let _ = fs::remove_dir_all(folder);
        fs::rename(&partial, folder)
    });
    if unpacked.is_err() {
        let _ = fs::remove_dir_all(&partial);
    }
    unpacked
}

fn unpack(archive: &[u8], folder: &Path) -> io::Result<()> {
    let mut archive = zip::ZipArchive::new(Cursor::new(archive)).map_err(io::Error::other)?;
    // Only the names the reader expects, so an archive never chooses where to write.
    for name in FILES {
        let mut entry = archive
            .by_name(&format!("lindera-ipadic/{name}"))
            .map_err(io::Error::other)?;
        io::copy(&mut entry, &mut fs::File::create(folder.join(name))?)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_damaged_download_leaves_the_installed_dictionary_alone() {
        let root =
            std::env::temp_dir().join(format!("girabrani-dictionary-{}", std::process::id()));
        let folder = root.join("dictionary");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("unk.bin"), b"kept").unwrap();
        assert!(install(b"not the archive", SHA256, &folder).is_err());
        // The right checksum over something that is not an archive cleans up after itself.
        let digest = Sha256::digest(b"broken").into();
        assert!(install(b"broken", digest, &folder).is_err());
        assert_eq!(fs::read(folder.join("unk.bin")).unwrap(), b"kept");
        assert!(!folder.with_extension("partial").exists());
        fs::remove_dir_all(root).unwrap();
    }

    /// Needs the network: `cargo test -p girabrani-platform -- --ignored dictionary`.
    #[test]
    #[ignore]
    fn the_published_dictionary_downloads_and_unpacks() {
        let root = std::env::temp_dir().join(format!("girabrani-published-{}", std::process::id()));
        let folder = root.join("dictionary");
        fs::create_dir_all(&root).unwrap();
        let mut last = 0;
        download_dictionary(&folder, |percent| last = percent).unwrap();
        assert_eq!(last, 100);
        assert!(FILES.iter().all(|name| folder.join(name).is_file()));
        fs::remove_dir_all(root).unwrap();
    }
}
