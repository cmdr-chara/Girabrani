//! How a single album, artist or playlist page looks: its color, title font, logo and alignment.
use super::{fonts::Use, *};
use crate::knob::Press;
use crate::{look::Heading, settings::Snapshot};
use rune::prefs::{FromPrefsValue, ToPrefsValue};
use std::{collections::BTreeMap, fs, path::Path};

const STORE: &str = "page-designs-v1";
const LOGO_HEIGHTS: [f32; 4] = [40., 60., 84., 112.];
const LOGO_PIXELS: [u32; 2] = [960, 336];

/// Hue, saturation and lightness, so the sliders keep their place.
type Tint = [u16; 3];

const SWATCHES: [Tint; 10] = [
    [352, 78, 44],
    [18, 82, 50],
    [42, 88, 56],
    [140, 48, 34],
    [176, 60, 32],
    [206, 74, 42],
    [232, 58, 46],
    [268, 52, 44],
    [326, 62, 46],
    [240, 8, 14],
];

const PALETTE: rune::Icon = rune::Icon {
    name: "customize-page",
    view: 24.,
    body: r#"<path d="M12 3a9 9 0 1 0 0 18c1.6 0 2.2-1.2 1.6-2.4-.7-1.4.2-2.8 1.8-2.8H18a3 3 0 0 0 3-3C21 7 17 3 12 3Z" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"/><g fill="currentColor"><circle cx="7.6" cy="11.4" r="1.4"/><circle cx="11" cy="7.4" r="1.4"/><circle cx="16" cy="8.6" r="1.4"/></g>"#,
};

#[derive(Clone, Default, PartialEq)]
struct Design {
    tint: Option<Tint>,
    font: Option<String>,
    lyrics: Option<String>,
    logo: Option<String>,
    logo_size: usize,
    centered: bool,
}

type Saved = (
    String,
    Option<Vec<u16>>,
    (Option<String>, Option<String>),
    (Option<String>, usize, bool),
);

#[derive(Default)]
pub(crate) struct Designs {
    items: BTreeMap<String, Design>,
    logos: BTreeMap<String, rune::Pixels>,
    revision: u64,
    loading: bool,
    failed: bool,
}

impl Designs {
    pub(crate) fn save(&self, data: &mut Snapshot) {
        if self.items.is_empty() {
            return;
        }
        let entries: Vec<Saved> = self
            .items
            .iter()
            .map(|(id, d)| {
                (
                    id.clone(),
                    d.tint.map(|tint| tint.to_vec()),
                    (d.font.clone(), d.lyrics.clone()),
                    (d.logo.clone(), d.logo_size, d.centered),
                )
            })
            .collect();
        data.insert(STORE.into(), entries.to_prefs_value().unwrap());
    }

    /// Decodes the saved logos, so call it off the UI thread.
    pub(crate) fn load(directory: Option<&Path>, data: &Snapshot) -> Self {
        let mut designs = Self::default();
        let entries = data
            .get(STORE)
            .and_then(Vec::<Saved>::from_prefs_value)
            .unwrap_or_default();
        for (id, tint, (font, lyrics), (logo, logo_size, centered)) in entries {
            let logo = logo.filter(|name| {
                name.len() == 16
                    && name.bytes().all(|b| b.is_ascii_hexdigit())
                    && (designs.logos.contains_key(name)
                        || directory
                            .and_then(|dir| fs::File::open(dir.join(name)).ok())
                            .and_then(covers::read)
                            .and_then(|bytes| decode(&bytes))
                            .map(|pixels| designs.logos.insert(name.clone(), pixels))
                            .is_some())
            });
            let design = Design {
                tint: tint
                    .and_then(|tint| Tint::try_from(tint).ok())
                    .filter(|&[h, s, l]| h <= 360 && s <= 100 && l <= 100),
                font: font.filter(|name| fonts::valid(name)),
                lyrics: lyrics.filter(|name| fonts::valid(name)),
                logo,
                logo_size: logo_size.min(LOGO_HEIGHTS.len() - 1),
                centered,
            };
            if design != Design::default() {
                designs.items.insert(id, design);
            }
        }
        designs
    }

    pub(crate) fn center(&mut self, id: String) {
        self.items.entry(id).or_default().centered = true;
    }

    pub(crate) fn forget_lists(&mut self) {
        self.items.retain(|id, _| !id.starts_with("list-"));
    }

    pub(super) fn cancel(&mut self) {
        self.revision += 1;
        self.loading = false;
        self.failed = false;
    }

    pub(super) fn remove_list(&mut self, index: usize, remaining: usize) {
        self.items.remove(&format!("list-{index}"));
        for i in index..remaining {
            if let Some(design) = self.items.remove(&format!("list-{}", i + 1)) {
                self.items.insert(format!("list-{i}"), design);
            }
        }
    }

    fn heading<'a>(&'a self, id: &str, name: &'a str) -> Heading<'a> {
        let design = self.items.get(id);
        Heading {
            name,
            font: design
                .and_then(|d| d.font.as_deref())
                .map(rune::Family::intern),
            logo: design.and_then(|d| {
                let logo = self.logos.get(d.logo.as_ref()?)?;
                Some((logo, LOGO_HEIGHTS[d.logo_size]))
            }),
            centered: design.is_some_and(|d| d.centered),
        }
    }

    fn color(&self, id: &str) -> Option<u32> {
        let [h, s, l] = self.items.get(id)?.tint?;
        Some(girabrani_themes::hsl(h, s, l))
    }
}

/// The color chosen for a page of its own, such as a release or a playlist.
pub(super) fn tint(s: &State, route: Route) -> Option<u32> {
    s.pages.designs.color(&motion::route_key(route)?)
}

pub(super) fn heading<'a>(s: &'a State, route: Route, name: &'a str) -> Heading<'a> {
    let id = motion::route_key(route).unwrap_or_default();
    s.pages.designs.heading(&id, name)
}

/// The color chosen for the album or artist open in the library tab.
pub(crate) fn page_tint(s: &State) -> Option<u32> {
    s.pages.designs.color(&motion::page_key(s.collection))
}

pub(crate) fn page_heading<'a>(s: &'a State, name: &'a str) -> Heading<'a> {
    s.pages
        .designs
        .heading(&motion::page_key(s.collection), name)
}

#[cfg(any(test, feature = "capture"))]
pub(crate) fn center_page(s: &mut State, page: crate::library::Page) {
    let id = motion::page_key(page);
    s.pages.designs.center(id.clone());
    s.pages.designs.items.entry(id).or_default().tint = Some(SWATCHES[8]);
}

/// The playing release's own lyrics font, or the one chosen for the app.
pub(crate) fn lyric_font(s: &State) -> Option<rune::Family> {
    let designs = &s.pages.designs.items;
    let own = if designs.is_empty() {
        None
    } else if girabrani_library::local_count() == 0 {
        designs.get("album")
    } else {
        motion::route_key(Route::Release(s.selected)).and_then(|id| designs.get(&id))
    };
    own.and_then(|d| d.lyrics.as_deref())
        .or(s.pages.fonts.lyrics.as_deref())
        .map(rune::Family::intern)
}

pub(super) fn font(s: &State, target: Use) -> Option<&str> {
    let design = s.pages.designs.items.get(&motion::collection(s))?;
    match target {
        Use::Title => design.font.as_deref(),
        _ => design.lyrics.as_deref(),
    }
}

pub(super) fn set_font(s: &mut State, target: Use, name: Option<String>) {
    edit(s, |d| match target {
        Use::Title => d.font = name,
        _ => d.lyrics = name,
    });
    s.save_settings();
}

/// Whether an imported font is still used by a page.
pub(super) fn drop_font(s: &mut State, name: &str) {
    for design in s.pages.designs.items.values_mut() {
        for font in [&mut design.font, &mut design.lyrics] {
            if font.as_deref() == Some(name) {
                *font = None;
            }
        }
    }
}

fn edit(s: &mut State, change: impl FnOnce(&mut Design)) {
    let id = motion::collection(s);
    let items = &mut s.pages.designs.items;
    let design = items.entry(id.clone()).or_default();
    change(design);
    if *design == Design::default() {
        items.remove(&id);
    }
}

pub(crate) fn button(l: Layout, t: &Strings) -> El {
    l.cover_action(&PALETTE, t.customize)
        .key("customize-page")
        .on_press(|s: &mut State, tx: &mut Tx| s.show(Route::Design, tx))
}

fn decode(bytes: &[u8]) -> Option<rune::Pixels> {
    let limits = rune::image::ImageLimits::new()
        .with_max_encoded_bytes(8 * 1024 * 1024)
        .with_max_source_side(8192)
        .with_max_source_pixels(16_777_216)
        .with_max_source_alloc(96 * 1024 * 1024);
    let [width, height] = LOGO_PIXELS;
    let (w, h, rgba) = rune::image::raster_rgba_contain(bytes, width, height, limits).ok()?;
    trim(w as usize, h as usize, &rgba)
}

/// Drops the transparent border, so logos line up with the text around them.
fn trim(w: usize, h: usize, rgba: &[u8]) -> Option<rune::Pixels> {
    let solid = |x: usize, y: usize| rgba[(y * w + x) * 4 + 3] > 8;
    let top = (0..h).find(|&y| (0..w).any(|x| solid(x, y)))?;
    let bottom = (top..h).rev().find(|&y| (0..w).any(|x| solid(x, y)))?;
    let left = (0..w).find(|&x| (top..=bottom).any(|y| solid(x, y)))?;
    let right = (left..w)
        .rev()
        .find(|&x| (top..=bottom).any(|y| solid(x, y)))?;
    let pixels: Vec<u8> = (top..=bottom)
        .flat_map(|y| &rgba[(y * w + left) * 4..(y * w + right + 1) * 4])
        .copied()
        .collect();
    let size = [right - left + 1, bottom - top + 1].map(|n| n as u32);
    Some(rune::Pixels::from_rgba(size[0], size[1], pixels))
}

fn import_logo(s: &mut State, tx: &mut Tx) {
    let Some((handle, directory)) = s.handle.clone().zip(s.pages.artwork.directory.clone()) else {
        s.pages.designs.failed = true;
        return;
    };
    let designs = &mut s.pages.designs;
    designs.cancel();
    designs.loading = true;
    let revision = designs.revision;
    let options = rune::FileDialogOptions::default().filter("PNG / JPEG", &["png", "jpg", "jpeg"]);
    tx.pick_file(options, move |s: &mut State, result, _| {
        if s.pages.designs.revision != revision {
            return;
        }
        let Ok(Some(file)) = result else {
            s.pages.designs.loading = false;
            s.pages.designs.failed = result.is_err();
            return;
        };
        std::thread::spawn(move || {
            let logo = file.reader().ok().and_then(covers::read).and_then(|bytes| {
                let pixels = decode(&bytes)?;
                Some((covers::store(&directory, &bytes)?, pixels))
            });
            handle.update(move |s, _| {
                if s.pages.designs.revision != revision {
                    return;
                }
                s.pages.designs.loading = false;
                let Some((name, pixels)) = logo else {
                    s.pages.designs.failed = true;
                    return;
                };
                s.pages.designs.logos.insert(name.clone(), pixels);
                edit(s, |d| {
                    if d.logo.is_none() {
                        d.logo_size = 1;
                    }
                    d.logo = Some(name);
                });
                s.save_settings();
            });
        });
    });
}

fn edit_tint(s: &mut State, change: impl FnOnce(&mut Tint)) {
    edit(s, |d| change(d.tint.get_or_insert(SWATCHES[5])));
}

pub(super) fn slider(
    l: Layout,
    key: &str,
    name: &'static str,
    value: u16,
    limit: u16,
    colors: &[u32],
    set: impl Fn(&mut State, u16) + Copy + 'static,
) -> El {
    let last = (colors.len() - 1).max(1) as f32;
    let at = f32::from(value) / f32::from(limit);
    let thumb = rune::Color::srgb(colors[(at * last).round() as usize % colors.len()]);
    let stops = colors
        .iter()
        .enumerate()
        .map(|(i, &color)| (i as f32 / last, rune::Color::srgb(color)))
        .collect();
    slider_between(l, key, name, value, limit, stops, thumb, set)
}

#[expect(clippy::too_many_arguments)]
pub(super) fn slider_between(
    l: Layout,
    key: &str,
    name: &'static str,
    value: u16,
    limit: u16,
    stops: Vec<(f32, rune::Color)>,
    color: rune::Color,
    set: impl Fn(&mut State, u16) + Copy + 'static,
) -> El {
    let change = move |s: &mut State, value: u16| set(s, value.min(limit));
    // Theme controls edit a draft until Save. Collection colors are still live.
    let commit = |s: &mut State| {
        if s.pages.current() != Some(Route::Theme) {
            s.save_settings();
        }
    };
    let track = el()
        .absolute(0., 12.)
        .w_full()
        .h(24.)
        .radius(12.)
        .linear_gradient(std::f32::consts::FRAC_PI_2, stops);
    let at = f32::from(value) / f32::from(limit);
    let thumb = row()
        .absolute(0., 8.)
        .w_full()
        .h(32.)
        .child(el().w(0.).grow(at))
        .child(
            l.knob(
                key,
                [32.; 2],
                [if crate::optics::PHONE { 58.5 } else { 46. }, 38.],
                true,
                el().radius(16.)
                    .fill(rune::Color::WHITE)
                    .shadow(2., 6., rune::Color::BLACK.alpha(0.28))
                    .center()
                    .child(el().size(24., 24.).radius(12.).fill(color)),
            ),
        )
        .child(el().w(0.).grow(1. - at));
    l.holds_knob(el(), key)
        .key(key)
        .w_full()
        .h(48.)
        .role("slider")
        .label(name)
        .focusable(true)
        .range_value(f64::from(value), 0., f64::from(limit))
        .range_step(1.)
        .on_step(move |s: &mut State, step, _| {
            change(s, value.saturating_add_signed(step.clamp(-60, 60) as i16));
            commit(s);
        })
        .on_set_value(move |s: &mut State, value, _| {
            change(s, value.clamp(0., f64::from(limit)) as u16);
            commit(s);
        })
        .touch_drag_axis(true)
        .on_drag(move |s: &mut State, drag, tx| {
            tx.instant();
            let at = ((drag.x - 16.) / (drag.w - 32.).max(1.)).clamp(0., 1.);
            change(s, (at * f32::from(limit)).round() as u16);
            if drag.phase == rune::Phase::Up {
                commit(s);
            }
        })
        .child(track)
        .child(thumb)
}

fn colors(l: Layout, t: &Strings, tint: Option<Tint>) -> El {
    let ring = |selected: bool, dot: El| {
        el().size(48., 48.)
            .radius(24.)
            .center()
            .role("radio")
            .checked(selected)
            .focusable(true)
            .pressed(l, 0.9)
            .press_scale_snap_reduced_motion(true)
            .border(2., l.accent.alpha(if selected { 1. } else { 0. }))
            .child(dot.size(38., 38.).radius(19.))
    };
    let mut swatches = row().w_full().flex_wrap().gap(6.).child(
        ring(
            tint.is_none(),
            el().center()
                .fill(l.accent.alpha(0.14))
                .child(rune::icon(&library::ALBUM, 20.).color(l.accent)),
        )
        .key("tint-cover")
        .label(t.from_cover)
        .on_press(|s: &mut State| {
            edit(s, |d| d.tint = None);
            s.save_settings();
        }),
    );
    for (i, swatch) in SWATCHES.into_iter().enumerate() {
        let [h, sat, light] = swatch;
        let color = rune::Color::srgb(girabrani_themes::hsl(h, sat, light));
        swatches = swatches.child(
            ring(tint == Some(swatch), el().fill(color))
                .key(format!("tint-{i}"))
                .label(format!("{} {}", t.page_color, i + 1))
                .on_press(move |s: &mut State| {
                    edit(s, |d| d.tint = Some(swatch));
                    s.save_settings();
                }),
        );
    }
    let [h, sat, light] = tint.unwrap_or(SWATCHES[5]);
    let vivid = sat.max(40);
    let hues: Vec<_> = (0..=12)
        .map(|i| girabrani_themes::hsl(i * 30, vivid, light.clamp(30, 70)))
        .collect();
    let shades: Vec<_> = (0..=10)
        .map(|i| girabrani_themes::hsl(h, sat, i * 10))
        .collect();
    col()
        .w_full()
        .gap(6.)
        .child(l.preference_section(t.page_color))
        .child(swatches)
        .child(slider(l, "tint-hue", t.hue, h, 360, &hues, |s, hue| {
            edit_tint(s, |tint| {
                tint[0] = hue;
                // A gray has no hue to move until it gains some color.
                tint[1] = tint[1].max(40);
            });
        }))
        .child(slider(
            l,
            "tint-light",
            t.lightness,
            light,
            100,
            &shades,
            |s, light| edit_tint(s, |tint| tint[2] = light),
        ))
}

pub(super) fn editor(s: &State, l: Layout, t: &Strings, width: f32) -> El {
    let id = motion::collection(s);
    let parent = motion::subject(s);
    let (name, cover, art) = match parent {
        Some(Route::List(i)) => (s.pages.lists[i].name.as_str(), None, None),
        Some(Route::Release(i)) => {
            let first = art::release_tracks(i).first().copied().unwrap_or(i);
            (library::album_key(i).title, None, Some(Some(first)))
        }
        _ => (
            s.collection.title(t),
            Some(s.collection.cover(s)),
            (s.collection == library::Page::Album).then_some(None),
        ),
    };
    let cover = cover.or_else(|| parent.and_then(|route| route.cover(s)));
    let designs = &s.pages.designs;
    let design = designs.items.get(&id);
    let page = match (designs.color(&id), cover) {
        (Some(color), _) => l.tinted(color),
        (None, Some(cover)) => l.mobile_album_palette(cover, s.settings.artwork),
        _ => l,
    };
    let mut preview = col()
        .w_full()
        .h(224.)
        .clip_rounded(22.)
        .fill(page.background)
        .justify_end()
        .px(20.)
        .pb(16.);
    if let Some(cover) = cover {
        preview = preview.child(
            el().absolute(0., 0.)
                .w_full()
                .h(180.)
                .pixels_fit(art::large(cover), rune::SurfaceFit::Fill)
                .child(el().absolute(0., 0.).w_full().h_full().linear_gradient(
                    std::f32::consts::PI,
                    [
                        (0., page.background.alpha(0.)),
                        (0.4, page.background.alpha(0.08)),
                        (0.75, page.background.alpha(0.72)),
                        (1., page.background),
                    ],
                )),
        );
    }
    let title = designs.heading(&id, name);
    let preview = preview.child(
        page.masthead(&title, rune::TextStyle::new(29. * l.scale, 730.))
            .key("design-title"),
    );

    let mut options = vec![fonts::field(s, Use::Title, l, t, width)];
    if matches!(parent, Some(Route::Release(_))) || s.collection == library::Page::Album {
        options.push(fonts::field(s, Use::Verses, l, t, width));
    }
    options.push(
        l.holds_knob(entry("center-title", t.center_title, l), "center-title")
            .role("switch")
            .checked(title.centered)
            .child(l.switch("center-title", title.centered))
            .on_press(|s: &mut State| {
                edit(s, |d| d.centered ^= true);
                s.save_settings();
            }),
    );

    let mut logo = Vec::new();
    logo.push(
        entry(
            "pick-logo",
            if designs.loading {
                t.loading
            } else {
                t.pick_logo
            },
            l,
        )
        .disabled(designs.loading)
        .on_press(import_logo),
    );
    if let Some(design) = design.filter(|_| title.logo.is_some()) {
        let size = format!("{} · {}", t.logo_size, design.logo_size + 1);
        logo.push(tools::adjust(l, t, "logo-size", &size, |s, delta| {
            edit(s, |d| {
                d.logo_size = d
                    .logo_size
                    .saturating_add_signed(delta as isize)
                    .min(LOGO_HEIGHTS.len() - 1);
            });
        }));
        logo.push(entry("remove-logo", t.remove, l).on_press(|s: &mut State| {
            edit(s, |d| {
                d.logo = None;
                d.logo_size = 0;
            });
            s.save_settings();
        }));
    }

    let mut body = col()
        .w_full()
        .gap(12.)
        .child(preview)
        .child(colors(l, t, design.and_then(|d| d.tint)))
        .child(l.settings_group(options, 16.))
        .child(l.preference_section(t.page_logo))
        .child(l.settings_group(logo, 16.))
        .child(note(
            if designs.failed {
                t.logo_error
            } else {
                t.logo_hint
            },
            l,
        ));
    let mut links = Vec::new();
    if let Some(track) = art {
        links.push(Route::Artwork(track).link("design-artwork", l, t));
    }
    if motion::AVAILABLE {
        links.push(Route::Motion.link("edit-motion", l, t));
    }
    if !links.is_empty() {
        body = body.child(l.settings_group(links, 16.));
    }
    if design.is_some() {
        body = body.child(
            action("reset-page", t.reset_page, l).on_press(|s: &mut State| {
                edit(s, |d| *d = Design::default());
                s.save_settings();
            }),
        );
    }
    body
}

#[cfg(feature = "capture")]
pub(crate) fn preview(s: &mut State, logo: bool) {
    edit(s, |d| {
        d.tint = Some(SWATCHES[0]);
        d.font = Some("Didot".into());
        d.centered = true;
    });
    if logo {
        let bytes = include_bytes!("../../../../docs/images/vinyl.png");
        let pixels = decode(bytes).expect("bundled logo");
        s.pages.designs.logos.insert("0".repeat(16), pixels);
        edit(s, |d| {
            d.logo = Some("0".repeat(16));
            d.logo_size = 2;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{album_runtime, tap};

    #[test]
    fn page_designs_survive_a_restart_and_follow_their_playlist() {
        let mut s = State::default();
        let design = |tint| Design {
            tint: Some(tint),
            font: Some("Didot".into()),
            centered: true,
            ..Default::default()
        };
        for (i, swatch) in SWATCHES.into_iter().take(3).enumerate() {
            s.pages
                .designs
                .items
                .insert(format!("list-{i}"), design(swatch));
        }
        s.pages.designs.remove_list(0, 2);
        let mut data = Snapshot::new();
        s.pages.designs.save(&mut data);
        let mut loaded = Designs::load(None, &data);
        assert_eq!(loaded.items.len(), 2);
        assert!(loaded.items["list-0"] == design(SWATCHES[1]));
        assert!(loaded.items["list-1"] == design(SWATCHES[2]));
        loaded.forget_lists();
        assert!(loaded.items.is_empty());
    }

    #[test]
    fn the_editor_colors_and_resets_only_the_page_it_was_opened_from() {
        for style in [
            crate::Style::Liquid,
            crate::Style::Material,
            crate::Style::Miuix,
        ] {
            let mut rt = album_runtime(390., 1400., 1.);
            rt.update(move |s, tx| {
                s.style = style;
                s.tab = crate::Tab::Library;
                s.collection = library::Page::Album;
                for name in ["Luna", "Sole"] {
                    s.pages.lists.push(Playlist {
                        name: name.into(),
                        tracks: vec![0, 1],
                        rule: None,
                    });
                }
                s.show(Route::List(1), tx);
            });
            rt.frame(0.016);
            tap(&mut rt, "customize-page");
            assert_eq!(rt.state.pages.current(), Some(Route::Design));
            tap(&mut rt, "tint-3");
            tap(&mut rt, "center-title");
            let designs = &rt.state.pages.designs;
            assert_eq!(designs.items.len(), 1);
            assert_eq!(designs.items["list-1"].tint, Some(SWATCHES[3]));
            assert!(tint(&rt.state, Route::List(1)).is_some());
            assert!(tint(&rt.state, Route::List(0)).is_none());
            assert!(page_tint(&rt.state).is_none());
            tap(&mut rt, "reset-page");
            assert!(rt.state.pages.designs.items.is_empty());
            assert!(rt.panic_report().is_none());
        }
    }

    #[test]
    fn a_centered_artist_title_is_centered_on_every_wide_layout() {
        use crate::settings::ArtistPage;
        for style in [
            crate::Style::Liquid,
            crate::Style::Material,
            crate::Style::Miuix,
        ] {
            for artist_page in [
                ArtistPage::Spotlight,
                ArtistPage::Full,
                ArtistPage::AlbumCover,
            ] {
                let mut rt = album_runtime(1280., 900., 1.);
                rt.update(move |s, _| {
                    s.style = style;
                    s.settings.artist_page = artist_page;
                    s.query = rune::TextEdit::default();
                    s.tab = crate::Tab::Library;
                    s.collection = library::Page::Artist(s.catalog.artist(1));
                    center_page(s, s.collection);
                });
                rt.frame(0.016);
                let middle = |key| rt.find(key).unwrap().0;
                let gap = middle("artist-title") - middle("artist-header");
                assert!(gap.abs() < 1., "{gap}");
                assert!(rt.panic_report().is_none());
            }
        }
    }

    #[test]
    fn logos_lose_their_transparent_border() {
        let mut rgba = vec![0; 6 * 4 * 4];
        for (x, y) in [(2, 1), (4, 2)] {
            rgba[(y * 6 + x) * 4 + 3] = 255;
        }
        let logo = trim(6, 4, &rgba).unwrap();
        assert_eq!(logo.with_rgba(|w, h, _| (w, h)), Some((3, 2)));
        assert!(trim(6, 4, &[0; 96]).is_none());
    }
}
