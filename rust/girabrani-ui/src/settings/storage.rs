//! Versioned library data shares one atomic preference write with the original integer fields.
use super::*;
use girabrani_library::{MatchMode, Playlist, Rule, duration_ms};
use rune::{FileDialogOptions, rune_json};
use std::io::{Read, Write};

pub(crate) struct Backup {
    data: Snapshot,
    lyrics: Option<crate::PerTrack<crate::lyrics::TrackLyrics>>,
}

// Match slot IDs to their source files without exporting absolute paths.
fn media_ids() -> Value {
    (0..girabrani_library::track_count())
        .map_while(girabrani_library::local_track)
        .map(|track| {
            (
                track
                    .path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                track.duration_ms,
            )
        })
        .collect::<Vec<_>>()
        .to_prefs_value()
        .unwrap()
}

fn backup_data(save: session::Save) -> Snapshot {
    let mut data = save.into_snapshot();
    data.remove("output-device");
    data.remove("output-eq-v1");
    data.remove("output-rates-v1");
    data.remove("cover-cache");
    data.remove("video-covers-v1");
    data.remove(crate::player::video::STORE);
    data.remove("page-designs-v1");
    data.remove("page-titles-v1");
    data.remove("page-credits-v1");
    data.remove("fonts-v1");
    data.remove(crate::pages::listener::STORE);
    data.remove(crate::pages::listener::GOAL);
    data.remove(crate::pages::listener::HOURS);
    data.remove(crate::pages::listener::DISTINCT);
    data.insert("media-v1".into(), media_ids());
    data
}

impl State {
    pub(crate) fn apply_backup(&mut self, backup: Backup) {
        self.pages.artwork.clear(None);
        self.pages.motion = Default::default();
        // Playlists are replaced, so their positions no longer name the same ones.
        self.pages.designs.forget_lists();
        self.restore(&backup.data);
        #[cfg(target_os = "android")]
        self.publish_artwork();
        if let Some(lyrics) = backup.lyrics {
            for (current, restored) in self.lyrics.iter_mut().zip(lyrics.items) {
                current.restore_import(restored);
            }
            self.player.has_session = false;
            self.player.playing_addition = false;
            self.additions.clear();
            self.placed.clear();
            self.restore_session(&backup.data);
            if !self.player.has_session {
                self.selected = 0;
                self.sync_playback(0, girabrani_platform::Status::Paused, 0);
                self.player.has_session = false;
            }
            if let Some(output) = &self.output {
                output.request_in_order(
                    self.selected,
                    false,
                    Some(self.player.elapsed()),
                    &self.queue,
                );
            }
        }
        self.save_settings();
    }
}

// Keep the v1 manual (0), integer and search encodings. Only groups use an
// array, with the match mode followed by two or more simple rules.
type SavedList = (String, Vec<usize>, Value);

fn encode_rule(rule: &Rule) -> Value {
    match rule {
        Rule::Favorites => Value::Int(6),
        Rule::Minimum(n) => Value::Int(i64::from(*n)),
        Rule::Unrated => Value::Int(7),
        Rule::NeverPlayed => Value::Int(8),
        Rule::MostPlayed => Value::Int(9),
        Rule::Recent => Value::Int(10),
        Rule::Search(query) => Value::String(query.clone()),
        Rule::Group { mode, rules } => {
            let tag = match mode {
                MatchMode::All => "all",
                MatchMode::Any => "any",
            };
            let mut items = vec![Value::String(tag.into())];
            items.extend(rules.iter().map(encode_rule));
            Value::Array(items)
        }
    }
}

fn decode_condition(value: &Value) -> Option<Rule> {
    if let Value::String(query) = value {
        return (!query.trim().is_empty() && query.len() <= 256)
            .then(|| Rule::Search(query.clone()));
    }
    Some(match u8::from_prefs_value(value)? {
        n @ 1..=5 => Rule::Minimum(n),
        6 => Rule::Favorites,
        7 => Rule::Unrated,
        8 => Rule::NeverPlayed,
        9 => Rule::MostPlayed,
        10 => Rule::Recent,
        _ => return None,
    })
}

fn decode_rule(value: &Value) -> Option<Option<Rule>> {
    if let Value::Array(items) = value {
        let (Value::String(tag), conditions) = items.split_first()? else {
            return None;
        };
        let mode = match tag.as_str() {
            "all" => MatchMode::All,
            "any" => MatchMode::Any,
            _ => return None,
        };
        if conditions.len() < 2 {
            return None;
        }
        let rules = conditions
            .iter()
            .map(decode_condition)
            .collect::<Option<_>>()?;
        return Some(Some(Rule::Group { mode, rules }));
    }
    if u8::from_prefs_value(value) == Some(0) {
        return Some(None);
    }
    decode_condition(value).map(Some)
}
type SavedTrack = (String, String, String, Option<usize>);
type Library = (
    Vec<SavedTrack>,
    Vec<SavedList>,
    Vec<(usize, u32)>,
    Vec<usize>,
    Vec<String>,
    ([i8; 10], i32),
);

fn decode(value: &Value) -> Option<Library> {
    let data = Library::from_prefs_value(value)?;
    let (tracks, lists, marks, pins, history, (gains, offset)) = &data;
    let valid_ids = |ids: &[usize]| {
        let mut seen = std::collections::HashSet::new();
        ids.iter()
            .all(|&i| i < girabrani_library::track_count() && seen.insert(i))
    };
    let valid = tracks.len() == girabrani_library::track_count()
        && tracks.iter().all(|(title, composer, year, cover)| {
            !title.trim().is_empty()
                && title.len() <= 256
                && composer.len() <= 256
                && (year.is_empty() || year.len() == 4 && year.bytes().all(|x| x.is_ascii_digit()))
                && cover.is_none_or(|i| i < girabrani_library::track_count())
        })
        && lists.iter().all(|(name, ids, rule)| {
            !name.trim().is_empty()
                && name.len() <= 256
                && valid_ids(ids)
                && decode_rule(rule).is_some()
        })
        && marks.iter().all(|&(i, pos)| {
            i < girabrani_library::track_count() && (duration_ms(i) == 0 || pos <= duration_ms(i))
        })
        && valid_ids(pins)
        && history.len() <= 8
        && history.iter().all(|q| q.len() <= 256)
        && gains.iter().all(|g| (-12..=12).contains(g))
        && (-5000..=5000).contains(offset);
    valid.then_some(data)
}

impl State {
    pub(super) fn library_snapshot(&self) -> Value {
        let tracks = (0..girabrani_library::track_count())
            .map(|i| {
                let title = self.catalog.tracks().get(i).map_or_else(
                    || {
                        #[cfg(any(test, feature = "capture"))]
                        if girabrani_library::local_track(i).is_none() {
                            return girabrani_library::ALBUM[i].0;
                        }
                        girabrani_library::local_track(i).map_or("", |t| &t.title)
                    },
                    |track| track.title.as_str(),
                );
                (
                    title,
                    &self.pages.composers[i],
                    &self.pages.years[i],
                    self.pages.covers[i],
                )
            })
            .collect::<Vec<_>>();
        let lists = self
            .pages
            .lists
            .iter()
            .map(|list| {
                let rule = list.rule.as_ref().map_or(Value::Int(0), encode_rule);
                (&list.name, &list.tracks, rule)
            })
            .collect::<Vec<_>>();
        (
            tracks,
            lists,
            &self.pages.marked,
            &self.pages.pins,
            &self.pages.searches,
            (self.settings.gains, self.settings.offset_ms),
        )
            .to_prefs_value()
            .expect("finite library fields")
    }

    pub(super) fn restore_library(&mut self, value: &Value) {
        let Some((tracks, lists, marks, pins, searches, (gains, offset))) = decode(value) else {
            return;
        };
        if self.catalog.tracks().is_empty() {
            self.catalog = girabrani_library::Catalog::album();
        }
        for (i, (title, composer, year, cover)) in tracks.into_iter().enumerate() {
            self.catalog.rename(i, title);
            self.pages.composers[i] = composer;
            self.pages.years[i] = year;
            self.pages.covers[i] = cover;
        }
        self.pages.lists = lists
            .into_iter()
            .map(|(name, tracks, rule)| Playlist {
                name,
                tracks,
                rule: decode_rule(&rule).expect("validated playlist rule"),
            })
            .collect();
        self.pages.marked = marks;
        self.pages.pins = pins;
        self.pages.searches = searches;
        self.settings.gains = gains;
        self.settings.offset_ms = offset;
    }

    pub(crate) fn transfer(&mut self, tx: &mut Tx, export: bool) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        self.pages.busy = true;
        self.pages.backup = None;
        self.pages.transfer = None;
        let data = export.then(|| session::Save::new(self));
        let options = FileDialogOptions::default().filter("Girabrani", &["json"]);
        let answer = move |s: &mut State, result: rune::FileHandleResult, _: &mut Tx| {
            let file = match result {
                Ok(Some(file)) => file,
                other => {
                    s.pages.busy = false;
                    if other.is_err() {
                        s.pages.transfer = Some(false);
                    }
                    return;
                }
            };
            std::thread::spawn(move || {
                let result = if let Some(data) = data {
                    write_backup(&backup_data(data), &file).map(|_| None)
                } else {
                    file.reader().ok().and_then(read_backup).map(Some)
                };
                handle.update(move |s, _| {
                    s.pages.busy = false;
                    match result {
                        Some(Some(snapshot)) => s.pages.backup = Some(snapshot),
                        other => s.pages.transfer = Some(other.is_some()),
                    }
                });
            });
        };
        if export {
            tx.pick_save_file(options, answer);
        } else {
            tx.pick_file(options, answer);
        }
    }
}

const FORMAT: &str = "girabrani-rune-v1";
const MAX_BACKUP: usize = 8 * 1024 * 1024;
fn write_backup(data: &Snapshot, file: &rune::FileHandle) -> Option<()> {
    let value = (FORMAT, data).to_prefs_value().ok()?;
    let bytes = rune_json::to_vec(&value).ok()?;
    if bytes.len() > MAX_BACKUP {
        return None;
    }
    let mut writer = file.writer().ok()?;
    writer.write_all(&bytes).ok()?;
    writer.flush().ok()
}

fn read_backup(input: impl Read) -> Option<Backup> {
    let mut json = String::new();
    if input
        .take(MAX_BACKUP as u64 + 1)
        .read_to_string(&mut json)
        .ok()?
        > MAX_BACKUP
    {
        return None;
    }
    let value = rune_json::parse_owned(&json).ok()?;
    let (format, mut data) = <(String, Snapshot)>::from_prefs_value(&value)?;
    if format != FORMAT {
        return None;
    }
    decode(data.get("library-v1")?)?;
    // Earlier v1 exports predate the accessibility controls and library filters.
    for key in [
        "reduce_dock_motion",
        "sidebar_width",
        "hide_player_rating",
        "lock_screen",
        "lyric_size",
        "lyric_style",
        "lyric_view",
        "hide_controls_panel",
        "solid_player_titlebar",
        "hide_video",
        "video_mode",
        "video_blur",
        "min_rating",
        "min_seconds",
    ] {
        data.entry(key.into()).or_insert(Value::Int(0));
    }
    for key in crate::home_order::HomeOrder::keys() {
        data.entry(key).or_insert(Value::Int(0));
    }
    let mut check = State::default();
    let defaults = check.snapshot();
    for key in [
        "effects-v1",
        "language",
        "player_view",
        "minimal_player",
        "plain_mini_player",
        "tempo",
        "limiter",
        "shuffle_mode",
        "channel_mode",
        "replay_gain",
        "auto_fade",
        "fade_between_albums",
        "equal_power",
        "center_cut",
        "manual_fade",
        "track_action",
        "queue_start",
        "resume_track",
        "keep_shuffle",
        "prefer_rare",
        "random_add",
        "replace_add",
        "end_add",
        "reduce_motion",
        "auto_lyrics",
        "online_lyrics",
        "center_lyrics",
        "display_remaining",
        "wave_seek",
        "skip_silence",
        "reverse_sort",
        "secondary_sort",
    ] {
        data.entry(key.into())
            .or_insert_with(|| defaults[key].clone());
    }
    check.restore(&data);
    let lyrics = if data.contains_key("media-v1") {
        let mut clean = data.clone();
        check.lyrics = session::take_lyrics(&mut clean);
        check.restore_session(&clean);
        if backup_data(session::Save::new(&check)) != data {
            return None;
        }
        Some(check.lyrics)
    } else {
        if check.snapshot() != data || girabrani_library::local_track(0).is_some() {
            return None;
        }
        None
    };
    Some(Backup { data, lyrics })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playlist_backup_keeps_legacy_rules_and_grouped_searches() {
        assert_eq!(decode_rule(&Value::Int(0)), Some(None));
        for code in 1..=10 {
            let value = Value::Int(code);
            let rule = decode_rule(&value).unwrap().unwrap();
            assert_eq!(encode_rule(&rule), value);
        }
        let mut state = State::default();
        for (name, rule) in [
            ("Recent", Rule::Recent),
            ("Search", Rule::Search("Luce".into())),
            (
                "Both",
                Rule::Group {
                    mode: MatchMode::All,
                    rules: vec![Rule::Minimum(3), Rule::Favorites],
                },
            ),
            (
                "Either",
                Rule::Group {
                    mode: MatchMode::Any,
                    rules: vec![Rule::Search("Blue".into()), Rule::Search("Luce".into())],
                },
            ),
        ] {
            state.pages.lists.push(Playlist {
                name: name.into(),
                tracks: vec![],
                rule: Some(rule),
            });
        }
        let data = (FORMAT, state.snapshot()).to_prefs_value().unwrap();
        let bytes = rune_json::to_vec(&data).unwrap();
        let mut restored = State::default();
        restored.restore(&read_backup(&bytes[..]).unwrap().data);
        assert_eq!(restored.pages.lists, state.pages.lists);
    }

    #[test]
    fn malformed_groups_are_rejected_as_a_whole() {
        for json in [
            r#"["all"]"#,
            r#"["all", 6]"#,
            r#"["other", 6, 4]"#,
            r#"["any", 6, 0]"#,
            r#"["all", 6, 11]"#,
            r#"["any", 6, "  "]"#,
            r#"["all", 6, ["any", 4, 7]]"#,
        ] {
            assert_eq!(decode_rule(&rune_json::parse_owned(json).unwrap()), None);
        }
    }

    #[test]
    fn portable_backup_rejects_invalid_media_ids_and_preserves_old_preferences() {
        let mut s = State::default();
        s.restore(&Snapshot::from([("favorite-3".into(), Value::Int(1))]));
        assert!(s.favorites[3]);
        s.pages.marked.push((3, 4000));
        s.pages.lists.push(Playlist {
            name: "Sera".into(),
            tracks: vec![4, 1],
            rule: None,
        });
        let bytes = |s: &State| {
            rune_json::to_vec(&(FORMAT, s.snapshot()).to_prefs_value().unwrap()).unwrap()
        };
        assert_eq!(read_backup(&bytes(&s)[..]).unwrap().data, s.snapshot());
        let mut legacy = s.snapshot();
        for key in [
            "reduce_dock_motion",
            "sidebar_width",
            "hide_player_rating",
            "lock_screen",
            "lyric_size",
            "lyric_style",
            "lyric_view",
            "player_view",
            "minimal_player",
            "plain_mini_player",
            "hide_controls_panel",
            "solid_player_titlebar",
            "min_rating",
            "min_seconds",
            "secondary_sort",
        ] {
            legacy.remove(key);
        }
        let old = rune_json::to_vec(&(FORMAT, legacy).to_prefs_value().unwrap()).unwrap();
        assert_eq!(read_backup(&old[..]).unwrap().data, s.snapshot());
        s.pages.lists[0]
            .tracks
            .push(girabrani_library::track_count());
        assert!(read_backup(&bytes(&s)[..]).is_none());
    }

    #[test]
    fn session_backup_checks_queue_and_imports_before_replacing_anything() {
        let mut s = State {
            catalog: girabrani_library::Catalog::album(),
            order: Sort::Artist,
            queue: vec![2, 1],
            ..Default::default()
        };
        s.settings.secondary_sort = Some(Sort::Year);
        s.sync_playback(2, girabrani_platform::Status::Paused, 1345);
        s.lyrics[2].replace(girabrani_lyrics::read_document(&b"[00:01]verse"[..]));
        let encode =
            |data: Snapshot| rune_json::to_vec(&(FORMAT, data).to_prefs_value().unwrap()).unwrap();
        let mut data = backup_data(session::Save::new(&s));
        let mut restored = State::default();
        restored.apply_backup(read_backup(&encode(data.clone())[..]).unwrap());
        assert_eq!(restored.order, Sort::Artist);
        assert_eq!(restored.settings.secondary_sort, Some(Sort::Year));
        assert_eq!(restored.queue, [2, 1]);
        assert_eq!(restored.player.elapsed(), 1345);
        assert_eq!(restored.lyrics[2].source.as_deref(), Some("[00:01]verse"));
        data.insert("lyrics-v1".into(), Value::Int(42));
        assert!(read_backup(&encode(data)[..]).is_none());
        s.queue.push(2);
        assert!(read_backup(&encode(backup_data(session::Save::new(&s)))[..]).is_none());
    }
}
