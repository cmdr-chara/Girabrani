use super::*;
use crate::knob::Press;
use crate::{
    State, art, label, library, player,
    search::{CollectionArt, Image, Matches},
};
use rune::{Align, SurfaceFit};

pub(super) fn columns(items: Vec<El>, two: bool) -> El {
    let mut grid = col().w_full().gap(10.);
    let mut iter = items.into_iter();
    while let Some(left) = iter.next() {
        let mut line = row().gap(10.).w_full().child(left.grow(1.).min_w(0.));
        if two && let Some(right) = iter.next() {
            line = line.child(right.grow(1.).min_w(0.));
        }
        grid = grid.child(line);
    }
    grid
}

/// Equal tiles, two to a line.
pub(crate) fn pairs(items: Vec<El>) -> El {
    columns(items, true)
}

/// Short groups stay whole. The scroll view mounts only the nearby rows of long ones.
fn mounted(
    s: &State,
    key: &'static str,
    items: Matches,
    per_row: usize,
    height: f32,
    line: impl Fn(usize, Vec<El>) -> El + 'static,
) -> El {
    let count = items.len().div_ceil(per_row);
    let list = col().key(key).w_full();
    let version = items.version();
    let items = std::rc::Rc::new(items);
    let source = items.clone();
    let build = move |s: &State, i: usize| {
        let range = i * per_row..((i + 1) * per_row).min(source.len());
        line(i, range.filter_map(|at| source.row(s, at)).collect())
    };
    if count <= 24 {
        return list.children((0..count).map(|i| build(s, i)));
    }
    list.growth(rune::GrowthSpec::default())
        .virtual_rows_version(version)
        .virtual_rows(
            count,
            height,
            move |_: &State, i| items.key(i * per_row).into(),
            build,
        )
        .virtual_overscan(0.5, 0.25)
}

impl Layout {
    pub fn empty_state(self, symbol: &'static Icon, title: &str, hint: &str) -> El {
        let mut state = col()
            .w_full()
            .px(16.)
            .py(if self.scale > 1.5 { 12. } else { 28. })
            .gap(12.)
            .center();
        if self.scale <= 1.5 {
            state = state.child(
                el().size(64., 64.)
                    .radius(32.)
                    .center()
                    .fill(self.accent.alpha(0.1))
                    .child(icon(symbol, 30.).color(self.accent)),
            );
        }
        state
            .child(self.home_title(title).w_full().align(Align::Center))
            .child(
                self.preference_label(hint, 16., 440., self.secondary)
                    .w_full()
                    .align(Align::Center),
            )
    }

    pub fn media_background(self) -> Color {
        if let Some(tint) = self.tint {
            return tint;
        }
        Color::srgb(match (self.style, self.dark) {
            (Style::Liquid, false) if self.theme.is_none() => 0xffffff,
            (Style::Liquid, true) if self.theme.is_none() => 0x000000,
            _ => self.tokens().background,
        })
    }

    pub fn media_heading(
        self,
        title: El,
        switch: El,
        name: &str,
        searching: bool,
    ) -> (El, Option<El>) {
        let line = row().key("heading").w_full().center_y().px(18.);
        match self.style {
            Style::Liquid => (line.pb(10.).child(title.grow(1.)).child(switch), None),
            Style::Material if searching => (line.h(4.), Some(switch)),
            Style::Material => (line.pb(16.).child(title.grow(1.)).child(switch), None),
            Style::Miuix => {
                let name = rune::text(name)
                    .align(Align::Center)
                    .wrap_anywhere()
                    .min_w(0.)
                    .grow(1.)
                    .font(TextStyle::new(19. * self.scale, 560.))
                    .color(self.primary);
                (
                    line.pb(8.).child(el().w(48.)).child(name).child(switch),
                    None,
                )
            }
        }
    }

    pub fn search_filter(self, button: El, title: &str, active: bool) -> El {
        let color = if active { self.accent } else { self.secondary };
        let size = 14. * self.scale;
        let content = match self.style {
            Style::Liquid => {
                let chip = row().px(10.).py(7.).radius(22.);
                let chip = if active { chip.fill(self.accent) } else { chip };
                chip.child(label(
                    title,
                    size,
                    570.,
                    if active {
                        self.media_background()
                    } else {
                        self.primary
                    },
                ))
            }
            Style::Material => {
                let chip = row().px(10.).py(8.).radius(12.);
                let chip = if active {
                    chip.fill(self.container())
                } else {
                    chip.border(1., self.secondary.alpha(0.32))
                };
                chip.child(label(title, size, 530., self.primary))
            }
            Style::Miuix => {
                let tab = col()
                    .px(9.)
                    .gap(6.)
                    .center()
                    .child(label(title, size, 560., color));
                tab.child(el().size(20., 3.).radius(2.).fill(color.alpha(if active {
                    1.
                } else {
                    0.
                })))
            }
        };
        button.child(content)
    }

    pub fn clearable_search(self, field: El, clear: El) -> El {
        let glyph = if self.style == Style::Material {
            icon(&crate::settings::CLOSE, 22.).color(self.primary)
        } else {
            el().size(20., 20.)
                .radius(10.)
                .center()
                .fill(self.secondary.alpha(0.8))
                .child(icon(&crate::settings::CLOSE, 14.).color(self.media_background()))
        };
        field.pr(2.).child(
            clear
                .size(48., 48.)
                .radius(24.)
                .center()
                .press_fill(self.primary.alpha(0.08))
                .child(glyph),
        )
    }

    pub fn recent_query(self, button: El, term: &str, width: f32) -> El {
        let radius = if self.style == Style::Material {
            14.
        } else {
            24.
        };
        button.min_h(48.).center().child(
            row()
                .center_y()
                .gap(8.)
                .px(14.)
                .py(9.)
                .radius(radius)
                .max_w(width - 32.)
                .fill(self.surface())
                .child(icon(&SEARCH, 16.).color(self.secondary))
                .child(
                    self.preference_label(term, 15., 500., self.primary)
                        .min_w(0.),
                ),
        )
    }

    pub fn search_collection(
        self,
        open: El,
        play: El,
        name: &str,
        description: &str,
        image: CollectionArt<'_>,
        width: f32,
    ) -> El {
        let compact = width < 300. * self.scale;
        let miuix = self.style == Style::Miuix;
        let liquid = self.style == Style::Liquid;
        let (palette, symbol) = match image {
            CollectionArt::Artist(i) => (Some(art::portrait_palette(i)), &crate::controls::PLAY),
            CollectionArt::Cover(i, _) => (Some(art::palette(i)), &crate::controls::PLAY),
            CollectionArt::Catalog(cover, symbol) => (cover.map(|c| c.palette), symbol),
        };
        let (bg, primary, secondary, accent) = if let Some(palette) = palette.filter(|_| !miuix) {
            let colors = self.style.player_colors(palette, self.dark);
            (
                Color::srgb(colors.top),
                Color::srgb(colors.primary),
                Color::srgb(colors.secondary),
                Color::srgb(colors.accent),
            )
        } else {
            (self.surface(), self.primary, self.secondary, self.accent)
        };
        let side = match self.style {
            _ if compact => 48.,
            Style::Miuix => 60.,
            Style::Liquid if matches!(image, CollectionArt::Artist(_)) => 104.,
            Style::Liquid => 80.,
            Style::Material => 88.,
        };
        let photo = el().size(side, side);
        let portrait = matches!(image, CollectionArt::Artist(_));
        let edge = portrait && liquid && !compact;
        let photo = match image {
            CollectionArt::Artist(i) if edge => {
                photo
                    .pixels(art::portrait(i))
                    .child(el().w_full().h_full().linear_gradient(
                        std::f32::consts::FRAC_PI_2,
                        [(0.40, bg.alpha(0.)), (1., bg)],
                    ))
            }
            CollectionArt::Artist(i) => {
                let photo = if self.style == Style::Material && !compact {
                    photo.corners([22., 44., 22., 44.])
                } else {
                    photo.radius(side / 2.)
                };
                photo.pixels(art::portrait(i))
            }
            CollectionArt::Cover(i, source) => self.release_image(photo.radius(12.), i, source),
            CollectionArt::Catalog(cover, _) => match cover {
                Some(cover) => photo.radius(12.).pixels_fit(&cover.pixels, SurfaceFit::Fit),
                None => photo
                    .radius(12.)
                    .fill(accent.alpha(0.12))
                    .center()
                    .child(icon(&library::NOTE, 24.).color(accent)),
            },
        };
        let title_size = if compact {
            16.
        } else if miuix {
            18.
        } else {
            22.
        };
        let labels = col()
            .grow(1.)
            .min_w(0.)
            .gap(4.)
            .child(self.preference_label(
                name,
                title_size,
                if miuix { 540. } else { 680. },
                primary,
            ))
            .child(self.preference_label(description, 14., 440., secondary));
        let open = open
            .grow(1.)
            .min_w(0.)
            .center_y()
            .gap(if compact { 8. } else { 12. })
            .press_fill(primary.alpha(0.09))
            .child(photo)
            .child(labels);
        let play = play
            .size(48., 48.)
            .center()
            .radius(if self.style == Style::Material {
                16.
            } else {
                24.
            })
            .fill(if miuix {
                accent.alpha(0.13)
            } else if liquid {
                Color::WHITE
            } else {
                accent
            })
            .pressed(self, 0.94)
            .press_scale_snap_reduced_motion(true)
            .child(icon(symbol, 24.).color(if miuix {
                accent
            } else if liquid && palette.is_none() {
                Color::BLACK
            } else {
                bg
            }));
        let inset = if compact { 8. } else { 12. };
        row()
            .w_full()
            .center_y()
            .gap(8.)
            .clip_rounded(if self.style == Style::Material {
                30.
            } else {
                20.
            })
            .fill(bg)
            .pr(inset)
            .child(if edge { open } else { open.pl(inset).py(inset) })
            .child(play)
    }

    pub fn search_result(self, button: El, name: &str, kind: &str, image: Image) -> El {
        let (side, inset, gap) = match self.style {
            Style::Liquid => (44., 6., 12.),
            Style::Material => (36., 10., 8.),
            Style::Miuix => (36., 14., 12.),
        };
        let tile = el().size(side, side).radius(10.).center();
        let mut subtitle = self.preference_label(kind, 14., 440., self.secondary);
        let leading = match image {
            Image::Song(i, highlight) => {
                if let Some(range) = highlight {
                    subtitle = subtitle.spans(vec![
                        rune::Span::new(range.start, range.end)
                            .bold()
                            .color(self.accent),
                    ]);
                }
                tile.pixels(art::sleeve(i))
            }
            Image::Playlist(Some(i)) => tile.pixels(art::sleeve(i)),
            other => {
                let (symbol, tint) = if matches!(other, Image::Playlist(_)) {
                    (&player::LIST, 0xff5449)
                } else {
                    (&library::ARTIST, 0x3385ff)
                };
                let (bg, fg) = match self.style {
                    Style::Miuix => (Color::srgb(tint), Color::WHITE),
                    _ => (self.accent.alpha(0.12), self.accent),
                };
                tile.fill(bg).child(icon(symbol, side * 0.60).color(fg))
            }
        };
        let title = self.preference_label(name, 16., 540., self.primary);
        let mut line = button
            .center_y()
            .gap(gap)
            .px(inset)
            .py(10.)
            .press_fill(self.accent.alpha(0.12))
            .child(leading);
        if self.style == Style::Material {
            line = line.radius(18.).fill(self.surface());
        } else {
            line = line.w_full();
        }
        if self.style == Style::Miuix
            && self.scale <= 1.2
            && name.chars().count() + kind.chars().count() < 22
        {
            line = line.child(title.grow(1.).min_w(0.)).child(subtitle);
        } else {
            line = line.child(
                col()
                    .min_w(0.)
                    .grow(1.)
                    .gap(3.)
                    .child(title)
                    .child(subtitle),
            );
        }
        if self.style != Style::Material {
            line = line.child(icon(&library::CHEVRON, 16.).color(self.secondary.alpha(0.65)));
        }
        line
    }

    pub fn search_matches(self, s: &State, featured: Matches, details: Matches, width: f32) -> El {
        let two = self.style == Style::Material && width >= 380. * self.scale;
        let mut group = col().w_full().px(6.).gap(12.);
        if featured.len() > 0 {
            let height = if self.style == Style::Material {
                112.
            } else {
                104.
            };
            group = group.child(mounted(
                s,
                "found-collections",
                featured,
                1,
                height,
                |i, row| {
                    col()
                        .w_full()
                        .pt(if i > 0 { 12. } else { 0. })
                        .children(row)
                },
            ));
        }
        if details.len() == 0 {
            return group;
        }
        let per_row = if two { 2 } else { 1 };
        let rows = mounted(
            s,
            "found-details",
            details,
            per_row,
            64.,
            move |i, items| match self.style {
                Style::Material => columns(items, two).pt(if i > 0 { 10. } else { 0. }),
                Style::Liquid if i > 0 => col().w_full().child(self.divider(62.)).children(items),
                _ => col().w_full().children(items),
            },
        );
        group.child(if self.style == Style::Miuix {
            self.preference_group(vec![rows], 0.)
        } else {
            rows
        })
    }

    pub fn artist_shelf(self, artists: Vec<El>, width: f32) -> El {
        if self.style == Style::Material && width < 600. * self.scale.max(1.) {
            return columns(artists, width >= 352. * self.scale).px(6.);
        }
        let mut strip = row()
            .key("artist-strip")
            .w_full()
            .gap(12.)
            .px(6.)
            .scroll_x()
            .scroll_edge_fade(20.)
            .scroll_mouse_drag(true);
        for artist in artists {
            strip = strip.child(artist);
        }
        strip
    }

    pub fn genre_tiles(self, tiles: Vec<El>, width: f32) -> El {
        if width >= 600. * self.scale.max(1.) {
            let mut line = row().w_full().gap(10.).px(6.);
            for tile in tiles {
                line = line.child(tile.flex_basis(0.).grow(1.).min_w(0.));
            }
            return line;
        }
        columns(tiles, width >= 300. * self.scale).px(6.)
    }

    /// The cover printed in one of its own colors, with the genre over it.
    pub fn genre_tile(self, name: &str, cover: usize) -> El {
        let [vivid, _, _] = art::palette(cover).vinyl_colors().map(Color::srgb);
        let ink = vivid.mix(Color::BLACK, 0.42);
        let radius = match self.style {
            Style::Liquid => 16.,
            Style::Material => 24.,
            Style::Miuix => 18.,
        };
        let wash = el()
            .absolute(0., 0.)
            .w_full()
            .h_full()
            .linear_gradient(
                std::f32::consts::PI,
                [
                    (0., vivid.alpha(0.30)),
                    (0.35, ink.alpha(0.50)),
                    (1., ink.mix(Color::BLACK, 0.25).alpha(0.94)),
                ],
            )
            .inert();
        col()
            .h(88. * self.scale.max(1.))
            .clip_rounded(radius)
            .continuous_corners()
            .role("button")
            .focusable(true)
            .press_on_return()
            .label(name)
            .pressed(self, 0.97)
            .press_scale_snap_reduced_motion(true)
            .fill(ink)
            .child(
                el().absolute(0., 0.)
                    .w_full()
                    .h_full()
                    .pixels_fit(art::tile(cover), SurfaceFit::Fill)
                    .inert(),
            )
            .child(wash)
            .child(el().grow(1.))
            .child(
                self.preference_label(name, 17., 680., Color::WHITE)
                    .w_full()
                    .px(12.)
                    .pb(10.)
                    .truncate(),
            )
    }

    pub fn artist_suggestion(self, tile: El, name: &str, credit: usize, width: f32) -> El {
        let portrait = art::portrait(credit);
        let wide = width >= 600. * self.scale.max(1.);
        let four = (width - 32. - 36.) / 4.;
        match self.style {
            Style::Liquid => {
                let side = if wide {
                    four
                } else {
                    ((width - 32. - 24.) / 3.).clamp(112. * self.scale.min(1.5), 168.)
                };
                let shade = col()
                    .w_full()
                    .h_full()
                    .padding(10.)
                    .linear_gradient(
                        std::f32::consts::PI,
                        [
                            (0., Color::BLACK.alpha(0.)),
                            (0.42, Color::BLACK.alpha(0.04)),
                            (1., Color::BLACK.alpha(0.90)),
                        ],
                    )
                    .child(el().grow(1.))
                    .child(self.preference_label(name, 16., 660., Color::WHITE));
                tile.size(side, side * 1.06)
                    .clip_rounded(16.)
                    .pixels_fit(portrait, SurfaceFit::Fill)
                    .child(shade)
            }
            Style::Material => {
                let colors = self
                    .style
                    .player_colors(art::portrait_palette(credit), self.dark);
                let tile = tile
                    .radius(26.)
                    .fill(Color::srgb(colors.top).mix(self.surface(), 0.35));
                let name = self.preference_label(name, 16., 540., self.primary);
                if wide {
                    tile.child(
                        col()
                            .w(four)
                            .center()
                            .gap(8.)
                            .py(12.)
                            .child(el().size(76., 76.).radius(38.).pixels(portrait))
                            .child(name.align(Align::Center)),
                    )
                } else {
                    tile.center_y()
                        .gap(10.)
                        .padding(8.)
                        .child(el().size(56., 56.).radius(28.).pixels(portrait))
                        .child(name.min_w(0.).grow(1.))
                }
            }
            Style::Miuix => {
                let side = four.clamp(76., 96.) * self.scale.min(1.5);
                tile.child(
                    col()
                        .w(side)
                        .gap(8.)
                        .child(el().size(side, side).radius(side / 2.).pixels(portrait))
                        .child(
                            self.preference_label(name, 14., 530., self.primary)
                                .w_full()
                                .align(Align::Center),
                        ),
                )
            }
        }
    }

    pub fn album_suggestion(
        self,
        tile: El,
        name: &str,
        count: &str,
        cover: &rune::Pixels,
        width: f32,
    ) -> El {
        let compact = width < 256. * self.scale;
        let tile = tile.center_y().gap(if compact { 8. } else { 16. }).w_full();
        let (tile, side) = match self.style {
            Style::Liquid => (tile, 88.),
            Style::Material => (
                tile.padding(if compact { 8. } else { 16. })
                    .radius(28.)
                    .fill(self.container()),
                80.,
            ),
            Style::Miuix => (
                tile.padding(if compact { 8. } else { 12. })
                    .radius(18.)
                    .fill(self.surface()),
                64.,
            ),
        };
        let side = if compact { 48. } else { side };
        let labels = col()
            .min_w(0.)
            .grow(1.)
            .gap(4.)
            .child(self.preference_label(name, 18., 610., self.primary))
            .child(self.preference_label(count, 14., 440., self.secondary));
        let card = tile
            .child(
                self.album_image(el().size(side, side).radius(12.), cover)
                    .border(1., self.primary.alpha(0.07)),
            )
            .child(labels)
            .child(icon(&library::CHEVRON, 16.).color(self.secondary));
        el().w_full().px(8.).child(card)
    }

    pub fn song_suggestions(self, songs: Vec<El>, width: f32) -> El {
        let group = match self.style {
            Style::Material => columns(songs, width >= 380. * self.scale),
            Style::Miuix => self.preference_group(songs, 0.),
            Style::Liquid => self.preference_group(songs, 70.),
        };
        el().w_full().px(8.).child(group)
    }

    pub fn song_suggestion(self, tile: El, name: &str, artist: &str, cover: &rune::Pixels) -> El {
        let tile = tile
            .center_y()
            .gap(12.)
            .py(10.)
            .press_fill(self.accent.alpha(0.10));
        let tile = match self.style {
            Style::Liquid => tile.w_full().px(10.),
            Style::Material => tile.px(10.).radius(20.).fill(self.surface()),
            Style::Miuix => tile.px(14.).w_full(),
        };
        tile.child(el().size(48., 48.).radius(10.).pixels(cover))
            .child(
                col()
                    .grow(1.)
                    .min_w(0.)
                    .gap(3.)
                    .child(self.preference_label(name, 16., 580., self.primary))
                    .child(self.preference_label(artist, 14., 440., self.secondary)),
            )
    }
}
