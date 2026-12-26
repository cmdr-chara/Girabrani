//! Offline matching of exported playlists against local track metadata.
use std::borrow::Cow;
use std::collections::HashMap;
use std::io::{self, ErrorKind, Read};

/// Match (title, artist) pairs in playlist order. Only the first occurrence of
/// each unambiguous local track is kept. All other rows count as skipped.
pub fn match_tracks(rows: &[(String, String)]) -> (Vec<usize>, usize) {
    let mut index = TrackIndex::local();
    for (title, artist) in rows {
        index.push(title, artist);
    }
    (index.ids, index.skipped)
}

fn key(title: &str, artist: &str) -> Option<(String, String)> {
    let normalize = |text: &str| {
        super::fold(text)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let title = normalize(title);
    let artist = normalize(artist);
    if title.is_empty() || artist.is_empty() || artist == "—" {
        return None;
    }
    Some((title, artist))
}

#[derive(Default)]
struct TrackIndex {
    unique: HashMap<(String, String), Option<usize>>,
    ids: Vec<usize>,
    skipped: usize,
}

impl TrackIndex {
    fn local() -> Self {
        let mut index = Self::default();
        for id in 0..super::local_count() {
            if let Some(track) = super::local_track(id) {
                index.insert(id, &track.title, &track.artist);
            }
        }
        index
    }

    fn insert(&mut self, id: usize, title: &str, artist: &str) {
        if let Some(pair) = key(title, artist) {
            self.unique
                .entry(pair)
                .and_modify(|id| *id = None)
                .or_insert(Some(id));
        }
    }

    fn push(&mut self, title: &str, artist: &str) {
        // Consume the match so a repeated row can't duplicate a draft entry.
        let id = key(title, artist).and_then(|pair| self.unique.remove(&pair).flatten());
        if let Some(id) = id {
            self.ids.push(id);
        } else {
            self.skipped += 1;
        }
    }
}

/// Read CSV or tab-separated text. Unsupported indicates that the export
/// lacks title and artist columns (for example, YouTube Takeout video IDs).
pub fn import(input: impl Read) -> io::Result<(Vec<usize>, usize)> {
    let text = decode(input)?;
    parse(&text)
}

fn decode(input: impl Read) -> io::Result<String> {
    const LIMIT: u64 = 8 * 1024 * 1024;
    let mut bytes = Vec::new();
    if input.take(LIMIT + 1).read_to_end(&mut bytes)? as u64 > LIMIT {
        return Err(ErrorKind::InvalidData.into());
    }

    // Music/iTunes exports tab-separated Unicode text, usually UTF-16LE.
    let decode_word: fn([u8; 2]) -> u16 = match bytes.as_slice() {
        [0xff, 0xfe, ..] | [_, 0, _, 0, ..] => u16::from_le_bytes,
        [0xfe, 0xff, ..] | [0, _, 0, _, ..] => u16::from_be_bytes,
        _ => return String::from_utf8(bytes).map_err(|_| ErrorKind::InvalidData.into()),
    };
    let (pairs, remainder) = bytes.as_chunks::<2>();
    if !remainder.is_empty() {
        return Err(ErrorKind::InvalidData.into());
    }
    char::decode_utf16(pairs.iter().copied().map(decode_word))
        .collect::<Result<_, _>>()
        .map_err(|_| ErrorKind::InvalidData.into())
}

fn columns(fields: &[Cow<'_, str>]) -> Option<(usize, usize)> {
    let headers: Vec<_> = fields
        .iter()
        .map(|field| {
            super::fold(field)
                .chars()
                .filter(char::is_ascii_alphanumeric)
                .collect::<String>()
        })
        .collect();
    let column = |names: &[&str]| {
        names
            .iter()
            .find_map(|name| headers.iter().position(|header| header == *name))
    };
    let title = column(&[
        "tracktitle",
        "trackname",
        "songtitle",
        "songname",
        "videotitle",
        "title",
        "titolobrano",
        "titolodelbrano",
        "nomebrano",
        "nomedelbrano",
        "titolo",
        "track",
        "song",
        "brano",
        "name",
        "nome",
    ]);
    let artist = column(&[
        "trackartist",
        "trackartists",
        "trackartistname",
        "trackartistnames",
        "songartist",
        "artistname",
        "artistnames",
        "artistsname",
        "artistsnames",
        "artist",
        "artists",
        "nomeartista",
        "nomedellartista",
        "artista",
        "artisti",
    ]);
    Some((title?, artist?))
}

fn parse(text: &str) -> io::Result<(Vec<usize>, usize)> {
    let text = text.trim_start_matches(['\u{feff}', '\r', '\n']);
    let text = match text.split_once(['\r', '\n']) {
        Some((line, rest)) if line.to_ascii_lowercase().starts_with("sep=") => {
            rest.trim_start_matches(['\r', '\n'])
        }
        _ => text,
    };
    let mut fields = Vec::new();
    for separator in ['\t', ',', ';'] {
        let mut input = text;
        if record(&mut input, separator, &mut fields).is_err() {
            continue;
        }
        let Some((title, artist)) = columns(&fields) else {
            continue;
        };
        let width = fields.len();
        let mut index = TrackIndex::local();
        while !input.is_empty() {
            record(&mut input, separator, &mut fields)?;
            if fields.len() == 1 && fields[0].trim().is_empty() {
                continue;
            }
            // A stray unquoted separator can shift an unrelated column into
            // the artist position. Don't match structurally broken rows.
            if fields.len() != width {
                index.skipped += 1;
            } else {
                index.push(&fields[title], &fields[artist]);
            }
        }
        return Ok((index.ids, index.skipped));
    }
    Err(ErrorKind::Unsupported.into())
}

// Borrow fields from the decoded buffer unless a doubled quote needs unescaping.
// Quoted CSV fields can contain separators and physical line breaks.
fn record<'a>(
    input: &mut &'a str,
    separator: char,
    fields: &mut Vec<Cow<'a, str>>,
) -> io::Result<()> {
    fields.clear();
    loop {
        if fields.len() == 1024 {
            return Err(ErrorKind::InvalidData.into());
        }
        let current = *input;
        if let Some(quoted) = current.trim_start_matches(' ').strip_prefix('"') {
            let mut rest = quoted;
            loop {
                let (_, tail) = rest.split_once('"').ok_or(ErrorKind::InvalidData)?;
                if let Some(more) = tail.strip_prefix('"') {
                    rest = more;
                    continue;
                }
                let value = &quoted[..quoted.len() - tail.len() - 1];
                fields.push(if value.contains('"') {
                    Cow::Owned(value.replace("\"\"", "\""))
                } else {
                    Cow::Borrowed(value)
                });
                *input = tail.trim_start_matches(' ');
                break;
            }
        } else {
            let end = current
                .find([separator, '\r', '\n'])
                .unwrap_or(current.len());
            fields.push(Cow::Borrowed(&current[..end]));
            *input = &current[end..];
        }
        if let Some(next) = input.strip_prefix(separator) {
            *input = next;
        } else if input.is_empty() || input.starts_with(['\r', '\n']) {
            *input = input.trim_start_matches(['\r', '\n']);
            return Ok(());
        } else {
            return Err(ErrorKind::InvalidData.into());
        }
    }
}
