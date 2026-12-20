//! UTF-8 playlists. Mobile document providers grant access to the playlist
//! only, so entries refer to names in the private collection.
use std::collections::{HashMap, HashSet};
use std::io::{self, ErrorKind, Read};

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
    super::local_track(id)?.path.file_name()?.to_str()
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
    const LIMIT: u64 = 8 * 1024 * 1024;
    let mut text = String::new();
    if input.take(LIMIT + 1).read_to_string(&mut text)? as u64 > LIMIT {
        return Err(ErrorKind::InvalidData.into());
    }
    let files = (0..super::local_count()).filter_map(|id| Some((name(id)?, id)));
    Ok(resolve(&text, files.collect()))
}

fn resolve(text: &str, files: HashMap<&str, usize>) -> (Vec<usize>, usize) {
    let mut ids = Vec::new();
    let mut seen = HashSet::new();
    let mut skipped = 0;
    for entry in entries(text) {
        let file = entry.and_then(|path| path.rsplit(['/', '\\']).next());
        if let Some(&id) = file.and_then(|name| files.get(name)) {
            if seen.insert(id) {
                ids.push(id);
            }
        } else {
            skipped += 1;
        }
    }
    (ids, skipped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_playlist_matches_private_names_and_preserves_order() {
        let files = HashMap::from([("Luna.flac", 0), ("#Blu.mp3", 1), ("Città.wav", 2)]);
        let mut text = String::from("\u{feff}#EXTM3U\r\n#EXTINF:17,Città\r\n");
        push_entry(&mut text, "Album\\Città.wav").unwrap();
        push_entry(&mut text, "#Blu.mp3").unwrap();
        text.push_str("https://example.org/Luna.flac\nmissing.wav\nCittà.wav\n../Luna.flac\n");
        assert_eq!(resolve(&text, files), (vec![2, 1, 0], 2));
        assert!(push_entry(&mut text, "x\nLuna.flac").is_err());
    }
}
