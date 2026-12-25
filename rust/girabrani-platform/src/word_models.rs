//! The models that find sung words, downloaded only when the listener asks.
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read, Write},
    path::Path,
    time::Duration,
};

const FROM: &str =
    "https://huggingface.co/Mes51/potlyrics-align/resolve/c30e0817def29f3689809105a268ead3450a17d9";

struct Model {
    name: &'static str,
    size: u64,
    sha256: &'static str,
}

const MODELS: [Model; 2] = [
    Model {
        name: "htdemucs.onnx",
        size: 85_126_406,
        sha256: "bcb958a7d78ee82a393cc7de7c97e2a48788c0366905a8094ec335101130216e",
    },
    Model {
        name: "mms.onnx",
        size: 356_188_094,
        sha256: "63937a0ba6b7bd1e3145b4b13696491a08855ec8f67b61465a22a8866aaa2421",
    },
];

/// Whether every model is in `folder`.
pub fn has_word_models(folder: &Path) -> bool {
    MODELS.iter().all(|model| {
        fs::metadata(folder.join(model.name)).is_ok_and(|file| file.len() == model.size)
    })
}

/// Downloads the models into `folder`, which appears only once both are checked.
/// `progress` gets a percentage and stops the download by returning false.
pub fn download_word_models(folder: &Path, mut progress: impl FnMut(u8) -> bool) -> io::Result<()> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        // Hugging Face hands large files over to its storage host.
        .max_redirects(3)
        .timeout_connect(Some(Duration::from_secs(12)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(Duration::from_secs(2 * 60 * 60)))
        .build()
        .into();
    install(folder, &MODELS, &mut progress, |name| {
        let response = agent
            .get(format!("{FROM}/{name}"))
            .call()
            .map_err(io::Error::other)?;
        Ok(response.into_body().into_reader())
    })
}

fn install<R: Read>(
    folder: &Path,
    models: &[Model],
    progress: &mut impl FnMut(u8) -> bool,
    open: impl Fn(&str) -> io::Result<R>,
) -> io::Result<()> {
    let partial = folder.with_extension("partial");
    let _ = fs::remove_dir_all(&partial);
    fs::create_dir_all(&partial)?;
    let total: u64 = models.iter().map(|model| model.size).sum();
    let mut done = 0;
    let fetched = models.iter().try_for_each(|model| {
        let file = fs::File::create(partial.join(model.name))?;
        fetch(model, open(model.name)?, file, |count| {
            done += count;
            progress((done * 100 / total).min(100) as u8)
        })
    });
    let installed = fetched.and_then(|()| {
        let _ = fs::remove_dir_all(folder);
        fs::rename(&partial, folder)
    });
    if installed.is_err() {
        let _ = fs::remove_dir_all(&partial);
    }
    installed
}

fn fetch(
    model: &Model,
    from: impl Read,
    mut to: fs::File,
    mut arrived: impl FnMut(u64) -> bool,
) -> io::Result<()> {
    let mut from = from.take(model.size + 1);
    let mut digest = Sha256::new();
    let mut chunk = vec![0; 256 * 1024];
    loop {
        let count = from.read(&mut chunk)?;
        if count == 0 {
            break;
        }
        digest.update(&chunk[..count]);
        to.write_all(&chunk[..count])?;
        if !arrived(count as u64) {
            return Err(io::ErrorKind::Interrupted.into());
        }
    }
    let digest: String = digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if digest != model.sha256 {
        return Err(io::Error::other("the model does not match its checksum"));
    }
    to.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_complete_and_correct_download_is_installed() {
        let folder =
            std::env::temp_dir().join(format!("girabrani-word-models-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let models = [Model {
            name: "one",
            size: 5,
            sha256: "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824",
        }];
        assert!(install(&folder, &models, &mut |_| true, |_| Ok(&b"wrong"[..])).is_err());
        assert!(install(&folder, &models, &mut |_| false, |_| Ok(&b"hello"[..])).is_err());
        assert!(!folder.exists() && !folder.with_extension("partial").exists());
        let mut last = 0;
        let mut progress = |percent| {
            last = percent;
            true
        };
        install(&folder, &models, &mut progress, |_| Ok(&b"hello"[..])).unwrap();
        assert_eq!(last, 100);
        assert_eq!(fs::read(folder.join("one")).unwrap(), b"hello");
        assert!(!has_word_models(&folder));
        fs::remove_dir_all(folder).unwrap();
    }
}
