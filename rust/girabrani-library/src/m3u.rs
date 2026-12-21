//! UTF-8 playlists. Mobile document providers grant access to the playlist
//! only, so entries refer to names in the private collection.
use std::collections::{HashMap, HashSet};
use std::io::{self, ErrorKind, Read};
use std::path::{Component, Path, PathBuf};

pub fn entries(text: &str) -> impl Iterator<Item = Option<&str>> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let remote = line.contains("://") || line.starts_with(r"\\") || line.starts_with("//");
            (!remote).then_some(line)
        })
}

pub fn push_entry(text: &mut String, line: &str) -> io::Result<()> {
    if line.is_empty() || line.contains(['\n', '\r']) || line.trim_end() != line {
        return Err(ErrorKind::InvalidInput.into());
    }
    if line.starts_with('#') || line.trim_start() != line {
        text.push_str("./");
    }
    text.push_str(line);
    text.push('\n');
    Ok(())
}

fn name(id: usize) -> Option<&'static str> {
    let path = &super::local_track(id)?.path;
    let root = path
        .ancestors()
        .skip(1)
        .find(|dir| dir.file_name().is_some_and(|name| name == "Music"));
    path.strip_prefix(root?).ok()?.to_str()
}

pub fn export_names(ids: &[usize]) -> io::Result<String> {
    let mut text = String::from("#EXTM3U\n");
    for &id in ids {
        let file = name(id).ok_or(ErrorKind::InvalidInput)?;
        if file.contains('\\') {
            return Err(ErrorKind::InvalidInput.into());
        }
        push_entry(&mut text, file)?;
    }
    Ok(text)
}

pub fn import_names(input: impl Read) -> io::Result<(Vec<usize>, usize)> {
    let names = (0..super::local_count())
        .map(|id| name(id).unwrap_or_default().to_owned())
        .collect::<Vec<_>>();
    import_paths(input, Path::new(""), &names, &HashMap::new())
}

/// Resolve references only against authorized music. A basename is sufficient
/// for a playlist picked separately, provided it identifies just one track.
pub fn import_paths(
    input: impl Read,
    source: &Path,
    names: &[String],
    selected: &HashMap<PathBuf, usize>,
) -> io::Result<(Vec<usize>, usize)> {
    const LIMIT: u64 = 8 * 1024 * 1024;
    let mut text = String::new();
    if input.take(LIMIT + 1).read_to_string(&mut text)? as u64 > LIMIT {
        return Err(ErrorKind::InvalidData.into());
    }
    let mut files = HashMap::new();
    let mut unique = HashMap::new();
    for (id, name) in names.iter().enumerate() {
        let path = Path::new(name);
        files.insert(path, id);
        if let Some(base) = path.file_name() {
            unique
                .entry(base)
                .and_modify(|id| *id = None)
                .or_insert(Some(id));
        }
    }
    let lookup = |line: &str| {
        let line = line.replace('\\', "/");
        let path = Path::new(&line);
        let mut relative = source.parent().unwrap_or(Path::new("")).to_owned();
        for part in path.components() {
            match part {
                Component::Normal(name) => relative.push(name),
                Component::ParentDir => {
                    relative.pop();
                }
                Component::CurDir => {}
                _ => relative.clear(),
            }
        }
        selected
            .get(&relative)
            .or_else(|| files.get(relative.as_path()))
            .copied()
            .or_else(|| unique.get(path.file_name()?).copied().flatten())
    };
    let mut ids = Vec::new();
    let mut seen = HashSet::new();
    let mut skipped = 0;
    for entry in entries(&text) {
        if let Some(id) = entry.and_then(lookup) {
            if seen.insert(id) {
                ids.push(id);
            }
        } else {
            skipped += 1;
        }
    }
    Ok((ids, skipped))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_playlist_matches_private_names_and_preserves_order() {
        let files = ["Luna.flac", "#Blu.mp3", "Città.wav"].map(str::to_owned);
        let mut text = String::from("\u{feff}#EXTM3U\r\n#EXTINF:17,Città\r\n");
        push_entry(&mut text, "Album\\Città.wav").unwrap();
        push_entry(&mut text, "#Blu.mp3").unwrap();
        text.push_str("https://example.org/Luna.flac\nmissing.wav\nCittà.wav\n../Luna.flac\n");
        assert_eq!(
            import_paths(text.as_bytes(), Path::new(""), &files, &HashMap::new()).unwrap(),
            (vec![2, 1, 0], 2)
        );
        assert!(push_entry(&mut text, "x\nLuna.flac").is_err());
    }
}
