//! Color, typography, logos and title animation for an album, artist or playlist.
use super::{fonts::Use, *};
use crate::knob::Press;
use crate::look::title::{Effect, Part};
use crate::{look::Heading, settings::Snapshot};
use rune::prefs::{FromPrefsValue, ToPrefsValue};
use std::{collections::BTreeMap, path::Path};
mod logo;
pub(crate) use logo::Logo;

const STORE: &str = "page-designs-v1";
const TITLES: &str = "page-titles-v1";
const CREDITS: &str = "page-credits-v1";
const LOGO_HEIGHTS: [f32; 4] = [40., 60., 84., 112.];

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

pub(super) const PALETTE: rune::Icon = rune::Icon {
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
    effect: Effect,
    cutout: bool,
    credit: Option<String>,
    credit_font: Option<String>,
    credit_effect: Effect,
}

#[derive(Default)]
pub(super) struct CreditEditor {
    part: Part,
    name: TextEdit,
}

pub(super) fn begin(s: &mut State) {
    let name = s
        .pages
        .designs
        .items
        .get(&motion::collection(s))
        .and_then(|d| d.credit.as_deref())
        .unwrap_or_default();
    s.pages.credit_editor = CreditEditor {
        name: TextEdit::new(name),
        ..Default::default()
    };
}

fn display_name(name: &str) -> Option<&str> {
    let name = name.trim();
    (!name.is_empty()).then_some(name)
}

/// Save on submit or leaving the field. Typing only updates the preview.
pub(super) fn save_credit(s: &mut State) {
    if s.pages.current() != Some(Route::Design) || s.pages.credit_editor.part != Part::Credit {
        return;
    }
    let id = motion::collection(s);
    let name = display_name(&s.pages.credit_editor.name.text);
    if s.pages
        .designs
        .items
        .get(&id)
        .and_then(|d| d.credit.as_deref())
        != name
    {
        let value = name.map(str::to_owned);
        edit(s, |d| d.credit = value);
        s.save_settings();
    }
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
    logos: BTreeMap<String, Logo>,
    revision: u64,
    loading: bool,
    failed: bool,
}

impl Designs {
    pub(crate) fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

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
        let titles: Vec<_> = self
            .items
            .iter()
            .filter(|(_, d)| d.effect != Effect::Still || d.cutout)
            .map(|(id, d)| (id.clone(), d.effect as usize, d.cutout))
            .collect();
        if !titles.is_empty() {
            data.insert(TITLES.into(), titles.to_prefs_value().unwrap());
        }
        let credits: Vec<_> = self
            .items
            .iter()
            .filter(|(_, d)| {
                d.credit.is_some() || d.credit_font.is_some() || d.credit_effect != Effect::Still
            })
            .map(|(id, d)| {
                (
                    id.clone(),
                    d.credit.clone(),
                    d.credit_font.clone(),
                    d.credit_effect as usize,
                )
            })
            .collect();
        if !credits.is_empty() {
            data.insert(CREDITS.into(), credits.to_prefs_value().unwrap());
        }
    }

    /// Decodes the saved logos, so call it off the UI thread.
    pub(crate) fn load(directory: Option<&Path>, data: &Snapshot) -> Self {
        let mut designs = Self::default();
        let entries = data
            .get(STORE)
            .and_then(Vec::<Saved>::from_prefs_value)
            .unwrap_or_default();
        let mut titles: BTreeMap<_, _> = data
            .get(TITLES)
            .and_then(Vec::<(String, usize, bool)>::from_prefs_value)
            .unwrap_or_default()
            .into_iter()
            .map(|(id, i, cutout)| {
                (
                    id,
                    (Effect::ALL.get(i).copied().unwrap_or_default(), cutout),
                )
            })
            .collect();
        type SavedCredit = (String, Option<String>, Option<String>, usize);
        let mut credits: BTreeMap<_, _> = data
            .get(CREDITS)
            .and_then(Vec::<SavedCredit>::from_prefs_value)
            .unwrap_or_default()
            .into_iter()
            .map(|(id, name, font, effect)| (id, (name, font, effect)))
            .collect();
        for (id, tint, (font, lyrics), (logo, logo_size, centered)) in entries {
            let logo = logo.filter(|name| {
                designs.logos.contains_key(name)
                    || directory
                        .and_then(|dir| Logo::load(dir, name))
                        .map(|logo| designs.logos.insert(name.clone(), logo))
                        .is_some()
            });
            let (effect, cutout) = titles.remove(&id).unwrap_or_default();
            let (credit, credit_font, credit_effect) = credits.remove(&id).unwrap_or_default();
            let design = Design {
                credit: credit.filter(|name| display_name(name).is_some()),
                credit_font: credit_font.filter(|name| fonts::valid(name)),
                credit_effect: Effect::ALL.get(credit_effect).copied().unwrap_or_default(),
                effect,
                cutout: cutout
                    && logo
                        .as_ref()
                        .and_then(|id| designs.logos.get(id))
                        .is_some_and(Logo::can_cutout),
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
        self.prune_logos();
    }

    fn prune_logos(&mut self) {
        if self.logos.is_empty() {
            return;
        }
        let used: std::collections::BTreeSet<_> = self
            .items
            .values()
            .filter_map(|d| d.logo.as_ref())
            .collect();
        self.logos.retain(|name, _| used.contains(name));
    }

    pub(super) fn cancel(&mut self) {
        self.revision += 1;
        self.loading = false;
        self.failed = false;
    }

    pub(super) fn remove_list(&mut self, index: usize, remaining: usize) {
        self.items.remove(&format!("list-{index}"));
        self.prune_logos();
        for i in index..remaining {
            if let Some(design) = self.items.remove(&format!("list-{}", i + 1)) {
                self.items.insert(format!("list-{i}"), design);
            }
        }
    }

    fn heading<'a>(
        &'a self,
        s: &'a State,
        route: Option<Route>,
        id: &str,
        name: &'a str,
    ) -> Heading<'a> {
        let design = self.items.get(id);
        Heading {
            name,
            font: design
                .and_then(|d| d.font.as_deref())
                .map(rune::Family::intern),
            logo: design.and_then(|d| {
                let logo = self.logos.get(d.logo.as_ref()?)?;
                Some((logo, LOGO_HEIGHTS[d.logo_size], d.cutout))
            }),
            centered: design.is_some_and(|d| d.centered),
            credit: if route == Some(Route::Design) {
                display_name(&s.pages.credit_editor.name.text)
            } else {
                design.and_then(|d| d.credit.as_deref())
            },
            credit_font: design
                .and_then(|d| d.credit_font.as_deref())
                .map(rune::Family::intern),
            credit_effect: design.map(|d| d.credit_effect).unwrap_or_default(),
            effect: design.map(|d| d.effect).unwrap_or_default(),
            active: (s.pages.current() == route
                && (route.is_some() || !s.player.open && !s.settings.open))
                .then_some(s),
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
    s.pages.designs.heading(s, Some(route), &id, name)
}

/// The color chosen for the album or artist open in the library tab.
pub(crate) fn page_tint(s: &State) -> Option<u32> {
    s.pages.designs.color(&motion::page_key(s.collection))
}

pub(crate) fn page_heading<'a>(s: &'a State, name: &'a str) -> Heading<'a> {
    s.pages
        .designs
        .heading(s, None, &motion::page_key(s.collection), name)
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
        Use::Credit => design.credit_font.as_deref(),
        _ => design.lyrics.as_deref(),
    }
}

pub(super) fn set_font(s: &mut State, target: Use, name: Option<String>) {
    edit(s, |d| match target {
        Use::Title => d.font = name,
        Use::Credit => d.credit_font = name,
        _ => d.lyrics = name,
    });
    s.save_settings();
}

/// Whether an imported font is still used by a page.
pub(super) fn drop_font(s: &mut State, name: &str) {
    for design in s.pages.designs.items.values_mut() {
        for font in [
            &mut design.font,
            &mut design.credit_font,
            &mut design.lyrics,
        ] {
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
    l.cover_action("customize-page", &PALETTE, t.customize)
        .on_press(|s: &mut State, tx: &mut Tx| s.show(Route::Design, tx))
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
    let options = if motion::AVAILABLE {
        rune::FileDialogOptions::default().filter(
            "PNG / JPEG / SVG / GIF / MP4 / MOV",
            &["png", "jpg", "jpeg", "svg", "gif", "mp4", "mov"],
        )
    } else {
        rune::FileDialogOptions::default().filter(
            "PNG / JPEG / SVG / GIF",
            &["png", "jpg", "jpeg", "svg", "gif"],
        )
    };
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
            let logo = Logo::import(&directory, file);
            handle.update(move |s, _| {
                if s.pages.designs.revision != revision {
                    return;
                }
                s.pages.designs.loading = false;
                let Some((name, logo)) = logo else {
                    s.pages.designs.failed = true;
                    return;
                };
                s.pages.designs.logos.insert(name.clone(), logo);
                edit(s, |d| {
                    if d.logo.is_none() {
                        d.logo_size = 1;
                    }
                    d.logo = Some(name);
                    d.cutout = false;
                });
                s.pages.designs.prune_logos();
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
                [if l.phone_optics() { 58.5 } else { 46. }, 38.],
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

fn effect_symbol(effect: Effect) -> &'static rune::Icon {
    match effect {
        Effect::Still => &rune::Icon {
            name: "title-still",
            view: 24.,
            body: r#"<path d="M4 8V5h16v3M12 5v14m-4 0h8" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
        },
        Effect::Glow => &rune::Icon {
            name: "title-glow",
            view: 24.,
            body: r#"<g stroke="currentColor" stroke-width="1.7" fill="none"><circle cx="12" cy="12" r="4.3"/><path d="M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5" stroke-linecap="round"/></g>"#,
        },
        Effect::Sheen => &rune::Icon {
            name: "title-sheen",
            view: 24.,
            body: r#"<path d="M10 5q1 7 8 8-7 1-8 8-1-7-8-8 7-1 8-8ZM18 2q.5 3.5 4 4-3.5.5-4 4-.5-3.5-4-4 3.5-.5 4-4Z" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round" fill="none"/>"#,
        },
        Effect::Write => &rune::Icon {
            name: "title-write",
            view: 24.,
            body: r#"<path d="M3 20c5-3 15-17 10-17S3 23 11 16c5-5-2 6 6 0q1 2 4 1" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
        },
    }
}

fn effects(l: Layout, t: &Strings, width: f32, part: Part, current: Effect) -> El {
    let (key, label) = match part {
        Part::Title => ("title-effect", t.title_animation),
        Part::Credit => ("credit-effect", t.credit_animation),
    };
    let labels = t.title_effects;
    let font = l.home_font(rune::TextStyle::new(13. * l.scale, 590.));
    let widest = labels
        .iter()
        .map(|name| rune::text::measure(name, &[], font, None).0.ceil())
        .fold(44., f32::max);
    let columns = [4, 2]
        .into_iter()
        .find(|&n| (widest + 12.) * n as f32 + 8. * (n - 1) as f32 <= width)
        .unwrap_or(1);
    let rows = Effect::ALL
        .chunks(columns)
        .enumerate()
        .map(|(row, effects)| {
            let options = effects.iter().copied().enumerate().map(|(col, effect)| {
                let i = row * columns + col;
                let chosen = effect == current;
                l.tool_tile(rune::col(), effect_symbol(effect), labels[i], chosen)
                    .key(format!("{key}-{i}"))
                    .role("radio")
                    .checked(chosen)
                    .min_h(76.)
                    .radius(14.)
                    .border(1.5, l.accent.alpha(if chosen { 0.72 } else { 0. }))
                    .on_press(move |s: &mut State, tx: &mut Tx| {
                        if effect == current {
                            s.title_motion.replay(part, tx);
                            return;
                        }
                        edit(s, |d| match part {
                            Part::Title => d.effect = effect,
                            Part::Credit => d.credit_effect = effect,
                        });
                        s.save_settings();
                    })
            });
            rune::row().w_full().gap(8.).children(options)
        });
    col()
        .w_full()
        .gap(10.)
        .role("radiogroup")
        .label(label)
        .child(l.preference_section(label))
        .children(rows)
        .children(
            (l.reduced_motion && current != Effect::Still).then(|| note(t.still_title_hint, l)),
        )
}

fn parts(l: Layout, t: &Strings, playlist: bool, selected: Part) -> El {
    let labels = [
        (Part::Title, t.title),
        (Part::Credit, if playlist { t.author } else { t.artist }),
    ];
    let choices = labels.into_iter().enumerate().map(|(i, (part, name))| {
        l.filter_tab(name, selected == part, true)
            .key(format!("design-part-{i}"))
            .grow(1.)
            .w(0.)
            .on_press(move |s: &mut State, tx: &mut Tx| {
                save_credit(s);
                tx.blur();
                s.pages.credit_editor.part = part;
            })
    });
    row()
        .children(choices)
        .w_full()
        .role("radiogroup")
        .label(t.customize)
}

fn credit_options(
    s: &State,
    l: Layout,
    t: &Strings,
    width: f32,
    artist: Option<&str>,
    title: &Heading,
) -> El {
    let input = rune::text_input(&s.pages.credit_editor.name, l.search_font())
        .single_line()
        .placeholder(artist.unwrap_or(t.author), l.secondary)
        .on_edit(|s: &mut State| &mut s.pages.credit_editor.name)
        .on_focus_change(|s: &mut State, focused, _| {
            if !focused {
                save_credit(s);
            }
        })
        .on_submit(|s: &mut State, tx| {
            save_credit(s);
            tx.blur();
        });
    let reset = title.credit.is_some()
        || title.credit_effect != Effect::Still
        || title.credit_font.is_some();
    let mut body = col()
        .key("design-credit")
        .w_full()
        .gap(12.)
        .child(form_field("credit-name", t.credit_name, input, l))
        .child(
            field_hint(
                if artist.is_some() {
                    t.credit_hint
                } else {
                    t.author_hint
                },
                l,
            )
            .px(4.),
        );
    if artist.is_some() || title.credit.is_some() {
        let font = fonts::field(s, Use::Credit, l, t, width);
        let font = if l.style == crate::Style::Liquid {
            font.px(4.)
        } else {
            font
        };
        body = body
            .child(effects(l, t, width, Part::Credit, title.credit_effect))
            .child(l.preference_group(vec![font], 4.));
    }
    body.children(reset.then(|| {
        let label = if artist.is_some() {
            t.reset_artist
        } else {
            t.reset_author
        };
        reset_action("reset-credit", label, l).on_press(|s: &mut State, tx: &mut Tx| {
            s.pages.credit_editor.name = TextEdit::default();
            tx.blur();
            edit(s, |d| {
                d.credit = None;
                d.credit_font = None;
                d.credit_effect = Effect::Still;
            });
            s.save_settings();
        })
    }))
}

/// Keep the same controls and live preview when switching between layouts.
pub(super) fn editor(s: &State, l: Layout, t: &Strings, width: f32, height: f32) -> (El, El) {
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
        (None, Some(cover)) if art.is_some() => l.release_palette(s, cover),
        (None, Some(cover)) => l.mobile_album_palette(cover, s.settings.artwork),
        _ => l,
    };
    let title = designs.heading(s, Some(Route::Design), &id, name);
    let mut preview = col()
        .w_full()
        .key("design-preview")
        .min_h(height)
        .clip_rounded(22.)
        .fill(page.background)
        .justify_end()
        .px(20.)
        .pb(16.);
    if let Some(cover) = cover {
        preview = preview.child(
            el().absolute(0., 0.)
                .w_full()
                .h(height - 36.)
                .pixels_fit(art::large(cover), rune::SurfaceFit::Fill)
                .child(
                    el().absolute(0., 0.).w_full().h_full().linear_gradient(
                        std::f32::consts::PI,
                        [
                            (0., page.background.alpha(0.)),
                            (
                                0.42,
                                page.background
                                    .alpha(if title.logo.is_some() && height < 300. {
                                        0.52
                                    } else {
                                        0.08
                                    }),
                            ),
                            (0.75, page.background.alpha(0.72)),
                            (1., page.background),
                        ],
                    ),
                ),
        );
    }
    let preview = preview.child(
        page.masthead(&title, rune::TextStyle::new(29. * l.scale, 730.))
            .key("design-title"),
    );

    let playlist = matches!(parent, Some(Route::List(_)));
    let artist = match parent {
        Some(Route::Release(i)) => Some(library::album_credit(
            library::album_key(i),
            s,
            &art::release_tracks(i),
            t,
        )),
        None if art.is_some() => Some(t.various_artists),
        _ => None,
    };
    let mut body = col().w_full().gap(12.);
    let preview = if playlist || artist.is_some() {
        let part = s.pages.credit_editor.part;
        let preview = preview.gap(5.).children(page.byline(&title, artist, false));
        body = body.child(parts(l, t, playlist, part));
        if part == Part::Credit {
            return (
                preview,
                body.child(credit_options(s, l, t, width, artist, &title)),
            );
        }
        preview
    } else {
        preview
    };

    let mut options = vec![fonts::field(s, Use::Title, l, t, width)];
    if artist.is_some() {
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
        if title.logo.is_some_and(|(image, ..)| image.can_cutout()) {
            logo.push(
                l.holds_knob(entry("logo-cutout", t.remove_background, l), "logo-cutout")
                    .role("switch")
                    .checked(design.cutout)
                    .child(l.switch("logo-cutout", design.cutout))
                    .on_press(|s: &mut State| {
                        edit(s, |d| d.cutout ^= true);
                        s.save_settings();
                    }),
            );
        }
        logo.push(entry("remove-logo", t.remove, l).on_press(|s: &mut State| {
            edit(s, |d| {
                d.logo = None;
                d.logo_size = 0;
                d.cutout = false;
            });
            s.pages.designs.prune_logos();
            s.save_settings();
        }));
    }

    body = body
        .child(effects(l, t, width, Part::Title, title.effect))
        .child(colors(l, t, design.and_then(|d| d.tint)))
        .child(l.settings_group(options, 16.))
        .child(l.preference_section(t.page_logo))
        .child(l.settings_group(logo, 16.))
        .child(note(
            if designs.failed || s.pages.motion.logo.failed() {
                t.logo_error
            } else if motion::AVAILABLE {
                t.logo_video_hint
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
            reset_action("reset-page", t.reset_page, l).on_press(|s: &mut State| {
                s.pages.credit_editor = CreditEditor::default();
                edit(s, |d| *d = Design::default());
                s.pages.designs.prune_logos();
                s.save_settings();
            }),
        );
    }
    (preview, body)
}

#[cfg(feature = "capture")]
pub(crate) fn preview_effect(s: &mut State, effect: Effect) {
    edit(s, |d| d.effect = effect);
    if let Some(path) = std::env::var_os("GIRABRANI_PREVIEW_LOGO") {
        let bytes = covers::read(std::fs::File::open(path).expect("open preview logo"))
            .expect("preview logo size");
        preview_logo(s, &bytes, 3);
    }
}

#[cfg(feature = "capture")]
pub(crate) fn preview(s: &mut State, logo: bool) {
    edit(s, |d| {
        d.tint = Some(SWATCHES[0]);
        d.font = Some("Didot".into());
        d.centered = true;
    });
    if logo {
        preview_logo(s, include_bytes!("../../../../docs/images/vinyl.png"), 2);
    }
}

#[cfg(feature = "capture")]
fn preview_logo(s: &mut State, bytes: &[u8], size: usize) {
    let logo = Logo::decode(bytes).expect("valid preview logo");
    s.pages.designs.logos.insert("0".repeat(16), logo);
    edit(s, |d| {
        d.logo = Some("0".repeat(16));
        d.logo_size = size;
        d.centered = true;
    });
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
            effect: Effect::Glow,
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
            tap(&mut rt, "title-effect-2");
            tap(&mut rt, "center-title");
            tap(&mut rt, "design-part-1");
            tap(&mut rt, "credit-name");
            rt.paste("Luce");
            rt.frame(0.016);
            tap(&mut rt, "design-part-0");
            let designs = &rt.state.pages.designs;
            assert_eq!(designs.items.len(), 1);
            assert_eq!(designs.items["list-1"].tint, Some(SWATCHES[3]));
            assert_eq!(designs.items["list-1"].effect, Effect::Sheen);
            assert_eq!(designs.items["list-1"].credit.as_deref(), Some("Luce"));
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
    fn a_title_can_be_the_only_customization_and_old_designs_still_load() {
        let mut s = State {
            collection: library::Page::Album,
            ..Default::default()
        };
        edit(&mut s, |d| d.effect = Effect::Write);
        assert!(page_heading(&s, "Album").is_custom());
        let mut data = Snapshot::new();
        s.pages.designs.save(&mut data);
        assert_eq!(
            Designs::load(None, &data).items["album"].effect,
            Effect::Write
        );

        edit(&mut s, |d| d.centered = true);
        s.pages.designs.save(&mut data);
        data.remove(TITLES);
        let old = Designs::load(None, &data);
        assert!(old.items["album"].centered);
        assert_eq!(old.items["album"].effect, Effect::Still);
        data.insert(
            TITLES.into(),
            vec![("album".to_string(), 55usize, true)]
                .to_prefs_value()
                .unwrap(),
        );
        let bad = Designs::load(None, &data);
        assert_eq!(bad.items["album"].effect, Effect::Still);
        assert!(!bad.items["album"].cutout);
    }

    #[test]
    fn preview_stays_beside_scrolling_controls_and_effects_reflow_on_a_phone() {
        for (width, height, scale) in [(1024., 640., 1.), (320., 920., 1.6)] {
            let mut rt = album_runtime(width, height, scale);
            rt.update(|s, tx| {
                s.tab = crate::Tab::Library;
                s.collection = library::Page::Album;
                s.show(Route::Design, tx);
            });
            rt.frame(0.016);
            let preview = rt.presented("design-preview").unwrap().0;
            let [x, y, w, h] = rt.presented("title-effect-0").unwrap().0;
            let [last, top, end, _] = rt.presented("title-effect-3").unwrap().0;
            assert!(x >= 0. && w >= 44. && h >= 44. && last + end <= width);
            if width < 400. {
                assert!(preview[1] + preview[3] <= y && top >= y + h);
            } else {
                assert!(preview[0] + preview[2] <= x && top == y);
                rt.update(|_, tx| tx.scroll_center_in("page-body", "pick-logo"));
                rt.frame(0.016);
                assert!(rt.presented("title-effect-0").unwrap().0[1] < y);
                assert_eq!(rt.presented("design-preview").unwrap().0, preview);
            }
        }
    }

    #[test]
    fn artist_edits_round_trip_on_phone_and_desktop_without_changing_track_credits() {
        for (width, height) in [(390., 926.), (1024., 768.), (1920., 1080.)] {
            let mut rt = album_runtime(width, height, 1.);
            rt.update(|s, _| {
                s.style = crate::Style::Liquid;
                s.tab = crate::Tab::Library;
                s.collection = library::Page::Album;
                s.query = TextEdit::default();
                edit(s, |d| d.effect = Effect::Sheen);
            });
            rt.frame(0.016);
            let original = rt.state.catalog.artist(1).to_owned();
            tap(&mut rt, "customize-page");
            tap(&mut rt, "design-part-1");
            tap(&mut rt, "credit-name");
            rt.paste("  Duo  ");
            rt.frame(0.016);
            assert_eq!(rt.state.pages.credit_editor.name.text.trim(), "Duo");
            tap(&mut rt, "credit-effect-1");
            rt.update(|s, _| set_font(s, Use::Credit, Some("Didot".into())));
            rt.frame(0.016);
            tap(&mut rt, "page-back");
            assert!(rt.find("collection-credit").is_some());
            let mut data = Snapshot::new();
            rt.state.pages.designs.save(&mut data);
            let restored = Designs::load(None, &data);
            let design = &restored.items["album"];
            assert_eq!(design.credit.as_deref(), Some("Duo"));
            assert_eq!(design.credit_font.as_deref(), Some("Didot"));
            assert_eq!(design.credit_effect, Effect::Glow);
            assert_eq!(design.effect, Effect::Sheen);
            assert_eq!(rt.state.catalog.artist(1), original);

            tap(&mut rt, "customize-page");
            tap(&mut rt, "design-part-1");
            assert_eq!(rt.state.pages.credit_editor.name.text.as_str(), "Duo");
            tap(&mut rt, "reset-credit");
            tap(&mut rt, "page-back");
            let design = &rt.state.pages.designs.items["album"];
            assert_eq!(design.credit, None);
            assert_eq!(design.credit_font, None);
            assert_eq!(design.credit_effect, Effect::Still);
            assert_eq!(design.effect, Effect::Sheen);
        }
    }

    #[test]
    fn title_motion_respects_focus_shader_failure_and_reduced_motion() {
        let mut rt = album_runtime(390., 844., 1.);
        let shader = crate::look::title::shader();
        rt.window_focus(true);
        rt.set_shader_status(&shader, rune::ShaderStatus::Ready);
        rt.update(|s, _| {
            s.query = rune::TextEdit::default();
            s.style = crate::Style::Liquid;
            s.tab = crate::Tab::Library;
            s.collection = library::Page::Album;
            edit(s, |d| {
                d.effect = Effect::Glow;
                d.credit_effect = Effect::Sheen;
            });
        });
        let check = |rt: &mut rune::Runtime<State>, running| {
            rt.frame(0.016);
            rt.frame(0.016);
            assert_eq!(rt.state.title_motion.running(Part::Credit), running);
            assert_eq!(
                rt.state.title_motion.running(Part::Title),
                running,
                "at {}s",
                rt.clock()
            );
        };
        check(&mut rt, false);
        rt.set_system_reduced_motion(false);
        check(&mut rt, true);
        rt.window_focus(false);
        check(&mut rt, false);
        rt.window_focus(true);
        check(&mut rt, true);
        rt.set_shader_status(&shader, rune::ShaderStatus::Failed);
        check(&mut rt, false);
        rt.set_shader_status(&shader, rune::ShaderStatus::Ready);
        check(&mut rt, true);
        rt.update(|s, _| s.settings.reduce_motion = true);
        check(&mut rt, false);
    }

    #[test]
    fn logos_lose_their_transparent_border() {
        let mut rgba = vec![0; 6 * 4 * 4];
        for (x, y) in [(2, 1), (4, 2)] {
            rgba[(y * 6 + x) * 4 + 3] = 255;
        }
        let logo = logo::trim(6, 4, &rgba).unwrap();
        assert_eq!(logo.with_rgba(|w, h, _| (w, h)), Some((3, 2)));
        assert!(logo::trim(6, 4, &[0; 96]).is_none());
    }
}
