//! Fonts installed on the device or imported by the listener, for the app, lyrics and pages.
use super::*;
use crate::settings::Snapshot;
use rune::prefs::{FromPrefsValue, ToPrefsValue};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

const STORE: &str = "fonts-v1";
const LIMIT: u64 = 32_000_000;
const ROW: f32 = 60.;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Use {
    App,
    Lyrics,
    Title,
    Credit,
    Verses,
}

impl Use {
    pub(super) fn title(self, t: &Strings) -> &'static str {
        match self {
            Self::App => t.app_font,
            Self::Lyrics => t.lyrics_font,
            Self::Title => t.title_font,
            Self::Credit => t.credit_font,
            Self::Verses => t.page_lyrics_font,
        }
    }
}

#[derive(Default)]
pub(crate) struct Fonts {
    pub app: Option<String>,
    pub lyrics: Option<String>,
    /// Family name and the cached file it comes from.
    imported: Vec<(String, String)>,
    installed: &'static [rune::text::InstalledFamily],
    query: TextEdit,
    revision: u64,
    loading: bool,
    failed: bool,
}

/// Family names become CSS lists, where these characters separate or quote families.
pub(super) fn valid(name: &str) -> bool {
    !name.trim().is_empty() && name.len() <= 128 && !name.contains([',', '"', '\''])
}

fn folder(covers: &Path) -> PathBuf {
    covers.with_file_name("fonts")
}

impl Fonts {
    pub(crate) fn save(&self, data: &mut Snapshot) {
        let saved = (&self.app, &self.lyrics, &self.imported);
        data.insert(STORE.into(), saved.to_prefs_value().unwrap());
    }

    /// Reads and registers the imported fonts, so call it off the UI thread.
    pub(crate) fn load(covers: Option<&Path>, data: &Snapshot) -> Self {
        type Saved = (Option<String>, Option<String>, Vec<(String, String)>);
        let Some((app, lyrics, imported)) = data.get(STORE).and_then(Saved::from_prefs_value)
        else {
            return Self::default();
        };
        let imported = imported
            .into_iter()
            .filter(|(family, file)| {
                valid(family)
                    && file.len() == 16
                    && file.bytes().all(|b| b.is_ascii_hexdigit())
                    && covers
                        .and_then(|dir| fs::read(folder(dir).join(file)).ok())
                        .is_some_and(|bytes| rune::text::add_font(bytes).contains(family))
            })
            .collect();
        Self {
            app: app.filter(|name| valid(name)),
            lyrics: lyrics.filter(|name| valid(name)),
            imported,
            ..Self::default()
        }
    }

    /// Puts the app font behind every window's sans slot.
    pub(crate) fn apply(&self) {
        let (sans, mono) = (crate::SANS, crate::MONO);
        match &self.app {
            Some(name) => rune::text::choose_families(&format!("\"{name}\", {sans}"), mono),
            None => rune::text::choose_families(sans, mono),
        }
    }

    pub(super) fn cancel(&mut self) {
        self.revision += 1;
        self.loading = false;
        self.failed = false;
        self.query = TextEdit::default();
    }

    fn matches(&self) -> Vec<Option<&str>> {
        let query = self.query.text.trim().to_lowercase();
        let named = self
            .imported
            .iter()
            .map(|(name, _)| name.as_str())
            .chain(
                self.installed
                    .iter()
                    .map(|family| family.name())
                    .filter(|name| !self.imported.iter().any(|(own, _)| own == name)),
            )
            .filter(|name| valid(name) && name.to_lowercase().contains(&query))
            .map(Some);
        query
            .is_empty()
            .then_some(None)
            .into_iter()
            .chain(named)
            .collect()
    }
}

fn current(s: &State, target: Use) -> Option<&str> {
    match target {
        Use::App => s.pages.fonts.app.as_deref(),
        Use::Lyrics => s.pages.fonts.lyrics.as_deref(),
        Use::Title | Use::Credit | Use::Verses => design::font(s, target),
    }
}

fn choose(s: &mut State, target: Use, name: Option<String>, tx: &mut Tx) {
    match target {
        Use::App => {
            // New metrics must not morph out of the old line layout.
            tx.instant();
            s.pages.fonts.app = name;
            s.pages.fonts.apply();
        }
        Use::Lyrics => s.pages.fonts.lyrics = name,
        Use::Title | Use::Credit | Use::Verses => design::set_font(s, target, name),
    }
    s.save_settings();
}

fn cache(directory: &Path, input: impl Read) -> Option<(String, String)> {
    use std::hash::{DefaultHasher, Hasher};
    let mut bytes = Vec::new();
    input.take(LIMIT + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > LIMIT {
        return None;
    }
    let mut hash = DefaultHasher::new();
    hash.write(&bytes);
    let file = format!("{:016x}", hash.finish());
    let family = rune::text::add_font(bytes.clone())
        .into_iter()
        .find(|name| valid(name))?;
    fs::create_dir_all(directory).ok()?;
    let tmp = directory.join(format!("{file}.{}.tmp", std::process::id()));
    if fs::write(&tmp, bytes)
        .and_then(|_| fs::rename(&tmp, directory.join(&file)))
        .is_err()
    {
        let _ = fs::remove_file(tmp);
        return None;
    }
    Some((family, file))
}

fn import(s: &mut State, target: Use, tx: &mut Tx) {
    let Some((handle, covers)) = s.handle.clone().zip(s.pages.artwork.directory.clone()) else {
        s.pages.fonts.failed = true;
        return;
    };
    let fonts = &mut s.pages.fonts;
    fonts.revision += 1;
    fonts.loading = true;
    fonts.failed = false;
    let revision = fonts.revision;
    let options = rune::FileDialogOptions::default().filter("Font", &["ttf", "otf", "ttc"]);
    tx.pick_file(options, move |s: &mut State, result, _| {
        if s.pages.fonts.revision != revision {
            return;
        }
        let Ok(Some(file)) = result else {
            s.pages.fonts.loading = false;
            s.pages.fonts.failed = result.is_err();
            return;
        };
        std::thread::spawn(move || {
            let font = file
                .reader()
                .ok()
                .and_then(|input| cache(&folder(&covers), input));
            handle.update(move |s, tx| {
                if s.pages.fonts.revision != revision {
                    return;
                }
                s.pages.fonts.loading = false;
                let Some((family, file)) = font else {
                    s.pages.fonts.failed = true;
                    return;
                };
                s.pages.fonts.imported.retain(|(name, _)| *name != family);
                s.pages.fonts.imported.push((family.clone(), file));
                choose(s, target, Some(family), tx);
            });
        });
    });
}

fn remove(s: &mut State, name: &str, tx: &mut Tx) {
    tx.instant();
    s.pages.fonts.imported.retain(|(own, _)| own != name);
    for font in [&mut s.pages.fonts.app, &mut s.pages.fonts.lyrics] {
        if font.as_deref() == Some(name) {
            *font = None;
        }
    }
    design::drop_font(s, name);
    s.pages.fonts.apply();
    s.save_settings();
}

impl State {
    pub(super) fn prepare_fonts(&mut self) {
        self.pages.fonts.cancel();
        let Some(handle) = self.handle.clone() else {
            self.pages.fonts.installed = rune::text::installed_families();
            return;
        };
        if self.pages.fonts.installed.is_empty() {
            std::thread::spawn(move || {
                let installed = rune::text::installed_families();
                handle.update(move |s, _| s.pages.fonts.installed = installed);
            });
        }
    }
}

pub(crate) fn field(s: &State, target: Use, l: Layout, t: &Strings, width: f32) -> El {
    let value = current(s, target).unwrap_or(t.default_font);
    l.preference(target.title(t), value, crate::look::Field::Value, width)
        .key(format!("font-{target:?}"))
        .on_press(move |s: &mut State, tx: &mut Tx| s.show(Route::Fonts(target), tx))
}

fn choice(s: &State, target: Use, name: Option<&str>, l: Layout, t: &Strings) -> El {
    let selected = current(s, target) == name;
    let title = name.unwrap_or(t.default_font);
    let font = rune::TextStyle::new(18. * l.scale, 500.);
    let font = name.map_or(font, |name| font.family(rune::Family::intern(name)));
    let value = name.map(str::to_owned);
    row()
        .w_full()
        .h(ROW * l.scale)
        .px(12.)
        .gap(12.)
        .center_y()
        .radius(14.)
        .role("radio")
        .checked(selected)
        .focusable(true)
        .label(title)
        .press_fill(l.accent.alpha(0.12))
        .on_press(move |s: &mut State, tx: &mut Tx| choose(s, target, value.clone(), tx))
        .child(
            rune::text(title)
                .font(font)
                .color(l.primary)
                .truncate()
                .min_w(0.)
                .grow(1.),
        )
        .child(l.radio(selected))
}

pub(super) fn page(s: &State, target: Use, l: Layout, t: &'static Strings) -> El {
    let fonts = &s.pages.fonts;
    let names: std::sync::Arc<[Option<String>]> = fonts
        .matches()
        .into_iter()
        .map(|name| name.map(str::to_owned))
        .collect();
    let mut body = col()
        .w_full()
        .gap(10.)
        .child(field_search(fonts, l, t))
        .child(
            action(
                "import-font",
                if fonts.loading {
                    t.loading
                } else {
                    t.import_font
                },
                l,
            )
            .disabled(fonts.loading)
            .on_press(move |s: &mut State, tx: &mut Tx| import(s, target, tx)),
        );
    if fonts.failed {
        body = body.child(note(t.font_error, l));
    }
    if let Some(name) = current(s, target)
        && fonts.imported.iter().any(|(own, _)| own == name)
    {
        let name = name.to_owned();
        body = body.child(
            entry("remove-font", &format!("{} · {name}", t.remove), l)
                .on_press(move |s: &mut State, tx: &mut Tx| remove(s, &name, tx)),
        );
    }
    if names.is_empty() {
        return body.child(note(t.empty, l));
    }
    let keys = names.clone();
    body.child(
        col()
            .key("font-rows")
            .w_full()
            .growth(rune::GrowthSpec::default())
            .virtual_rows_version((&names, current(s, target)))
            .virtual_rows_key_with(
                names.len(),
                ROW * l.scale,
                move |_: &State, at, emit| {
                    crate::row_key(
                        format_args!("font-{}", keys[at].as_deref().unwrap_or_default()),
                        emit,
                    )
                },
                move |s: &State, at| choice(s, target, names[at].as_deref(), l, t),
            )
            .virtual_overscan(0.5, 0.25),
    )
}

fn field_search(fonts: &Fonts, l: Layout, t: &Strings) -> El {
    let input = rune::text_input(&fonts.query, l.search_font())
        .key("find-font")
        .label(t.find_font)
        .single_line()
        .color(l.primary)
        .placeholder(t.find_font, l.secondary)
        .on_edit(|s: &mut State| &mut s.pages.fonts.query);
    l.input_field(input, false).w_full()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_imported_font_is_registered_cached_and_restored() {
        let root = std::env::temp_dir().join(format!("girabrani-fonts-{}", std::process::id()));
        let covers = root.join("covers");
        assert!(cache(&folder(&covers), &b"not a font"[..]).is_none());
        let bytes = include_bytes!("test-font.ttf");
        let (family, file) = cache(&folder(&covers), &bytes[..]).unwrap();
        let fonts = Fonts {
            app: Some(family.clone()),
            lyrics: Some("Didot".into()),
            imported: vec![(family.clone(), file.clone())],
            ..Default::default()
        };
        let mut data = Snapshot::new();
        fonts.save(&mut data);
        let loaded = Fonts::load(Some(&covers), &data);
        assert_eq!(loaded.app.as_deref(), Some(family.as_str()));
        assert_eq!(loaded.lyrics.as_deref(), Some("Didot"));
        assert_eq!(loaded.imported, fonts.imported);
        assert_eq!(loaded.matches()[1], Some(family.as_str()));
        fs::remove_file(folder(&covers).join(file)).unwrap();
        assert!(Fonts::load(Some(&covers), &data).imported.is_empty());
        fs::remove_dir_all(root).unwrap();
    }
}
