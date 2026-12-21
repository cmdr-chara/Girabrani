use girabrani_library::LocalTrack;
use girabrani_lyrics::Line;
use lofty::{
    config::{ParseOptions, ParsingMode},
    file::{FileType, TaggedFileExt},
    id3::v2::{Frame, Id3v2Tag, SyncTextContentType, SynchronizedTextFrame, TimestampFormat},
    probe::Probe,
    tag::TagType,
};
use std::{fmt::Write, io::BufReader};
use symphonia::core::meta::{MetadataRevision, StandardTagKey, Value};

fn lyrics_key(key: &str) -> bool {
    let key = key.strip_prefix("TXXX:").unwrap_or(key);
    matches!(
        key.to_ascii_lowercase()
            .replace([' ', '_', '-'], "")
            .as_str(),
        "lyrics"
            | "syncedlyrics"
            | "unsyncedlyrics"
            | "synchronizedlyrics"
            | "unsynchronizedlyrics"
            | "lrc"
    )
}

fn text_lyrics(value: &str) -> Option<Vec<Line>> {
    girabrani_lyrics::read(value.trim_matches('\0').as_bytes())
}

fn synchronized(frame: &lofty::id3::v2::BinaryFrame<'_>) -> Option<Vec<Line>> {
    let lyrics =
        SynchronizedTextFrame::parse(&frame.data, ParsingMode::BestAttempt, frame.flags()).ok()?;
    if !matches!(
        lyrics.content_type,
        SyncTextContentType::Lyrics | SyncTextContentType::TextTranscription
    ) {
        return None;
    }
    // Use the same validation, cue ordering and size limits as an imported LRC.
    // MPEG frame numbers are not milliseconds. Keep their text without inventing times.
    let mut source = String::new();
    for (time, text) in lyrics.content {
        if lyrics.timestamp_format == TimestampFormat::MS {
            write!(
                source,
                "[{}:{:02}.{:03}]",
                time / 60000,
                time / 1000 % 60,
                time % 1000
            )
            .ok()?;
        }
        writeln!(source, "{}", text.trim().replace(['\r', '\n'], " ")).ok()?;
    }
    text_lyrics(&source)
}

fn id3_lyrics(track: &LocalTrack) -> Option<Vec<Line>> {
    // Symphonia skips binary SYLT frames. Read only tags, without decoding artwork.
    let options = ParseOptions::new()
        .read_properties(false)
        .read_cover_art(false);
    let reader = BufReader::new(track.open().ok()?);
    let mut file = Probe::with_file_type(reader, FileType::from_path(&track.path)?)
        .options(options)
        .read()
        .ok()?;
    let tag = Id3v2Tag::from(file.remove(TagType::Id3v2)?);
    let mut plain = None;
    for frame in &tag {
        let lines = match frame {
            Frame::Binary(binary) if frame.id().as_str() == "SYLT" => synchronized(binary),
            Frame::UnsynchronizedText(text) => text_lyrics(&text.content),
            Frame::UserText(text) if lyrics_key(&text.description) => text_lyrics(&text.content),
            _ => None,
        };
        if let Some(lines) = lines {
            if lines[0].start_ms.is_some() {
                return Some(lines);
            }
            plain.get_or_insert(lines);
        }
    }
    plain
}

/// Read tags on demand, including music copied before embedded lyrics were supported.
pub fn embedded_lyrics(track: &LocalTrack) -> Option<Vec<Line>> {
    if let Some(ext) = track.path.extension().and_then(|e| e.to_str())
        && matches!(
            ext.to_ascii_lowercase().as_str(),
            "mp3" | "wav" | "aiff" | "aif" | "aac"
        )
        && let Some(lines) = id3_lyrics(track)
    {
        return Some(lines);
    }
    let mut media = super::stream::probe_source(Box::new(track.open().ok()?)).ok()?;
    let container = media.format.metadata();
    let external = media.metadata.get();
    let tags = container
        .current()
        .into_iter()
        .chain(external.as_ref().and_then(|m| m.current()))
        .flat_map(MetadataRevision::tags);
    let mut plain = None;
    for tag in tags {
        if (tag.std_key == Some(StandardTagKey::Lyrics) || lyrics_key(&tag.key))
            && let Value::String(text) = &tag.value
            && let Some(lines) = text_lyrics(text)
        {
            if lines[0].start_ms.is_some() {
                return Some(lines);
            }
            plain.get_or_insert(lines);
        }
    }
    plain
}
