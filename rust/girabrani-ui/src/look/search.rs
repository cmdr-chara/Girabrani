use super::*;
use crate::knob::Press;
use crate::{
    State, art, library, player,
    search::{CollectionArt, Image, Matches},
};
use rune::{Align, SurfaceFit};

pub(crate) const RECENT: Icon = Icon {
    name: "recent-query",
    view: 24.,
    body: r#"<path d="M3 5v5h5M3.3 10a9 9 0 1 1 1.4 7M12 7v5l3.5 2" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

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
        .virtual_rows_key_with(
            count,
            height,
            move |_: &State, i, emit| items.emit_key(i * per_row, emit),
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
                    .max_w(440. * self.scale)
                    .align(Align::Center),
            )
    }

    pub fn media_background(self) -> Color {
        if let Some(tint) = self.tint {
            return tint;
        }
        Color::srgb(match (self.style, self.dark) {
            (Style::Liquid, false) if self.theme.is_none() => 0xffffff,
            (Style::Liquid, true) if self.theme.is_none() => 0x141415,
            _ => self.tokens().background,
        })
    }

    pub fn filter_strip(self) -> El {
        let strip = row().role("radiogroup").w_full();
        if self.style == Style::Material {
            strip.gap(Self::SEGMENT_GAP).flex_wrap()
        } else {
            strip.gap(4.).scroll_x().scroll_mouse_drag(true)
        }
    }

    const FILTER_PADDING: f32 = 5.;

    /// Keep a full row compact. If the labels need more space, balance the rows
    /// instead of leaving just the last filter on a line of its own.
    pub fn filter_cell(
        self,
        titles: impl ExactSizeIterator<Item = &'static str>,
        width: f32,
    ) -> Option<f32> {
        let font = self.home_font(TextStyle::new(14. * self.scale, 590.));
        let gap = Self::SEGMENT_GAP;
        let room = width - 2. * PAGE_INSET + gap;
        let mut total = 0.;
        let mut widest = ACTION_TARGET;
        let count = titles.len();
        for title in titles {
            let label = rune::text::measure(title, &[], font, None).0.ceil();
            let cell = (label + 2. * Self::FILTER_PADDING).max(ACTION_TARGET) + gap;
            widest = widest.max(cell);
            total += cell;
        }
        if count <= 1 || total <= room {
            return None;
        }
        let columns = ((room / widest) as usize).max(1);
        let rows = count.div_ceil(columns);
        Some((room / count.div_ceil(rows) as f32 - gap).floor())
    }

    /// The same single-choice controls switch the shelf, album layout and search results.
    pub fn filter_tab(self, title: &str, active: bool, compact: bool) -> El {
        let tab = row()
            .role("radio")
            .label(title)
            .checked(active)
            .focusable(true)
            .press_on_return()
            .min_w(ACTION_TARGET)
            .min_h(ACTION_TARGET)
            .center();
        match self.style {
            Style::Material => {
                // Keep the touch target full size while the visible pill hugs the label.
                let (fill, ink) = if active {
                    (self.accent, playback_ink(self.accent))
                } else {
                    (Color::TRANSPARENT, self.secondary)
                };
                let chip = row()
                    .min_w(ACTION_TARGET)
                    .min_h(36.)
                    .px(if compact { Self::FILTER_PADDING } else { 14. })
                    .py(6.)
                    .center()
                    .radius(28.)
                    .fill(fill)
                    .group_fill(if active {
                        fill.mix(ink, 0.08)
                    } else {
                        self.primary.alpha(0.06)
                    })
                    .child(self.home_label(title, if compact { 14. } else { 15. }, 590., ink));
                tab.hover_group()
                    .radius(24.)
                    .press_fill(self.accent.alpha(0.10))
                    .pressed(self, 0.96)
                    .press_scale_snap_reduced_motion(true)
                    .child(chip)
            }
            Style::Miuix => {
                let ink = if active {
                    self.accent.mix(self.primary, 0.14)
                } else {
                    self.secondary
                };
                let chip = row()
                    .px(if self.scale > 1.5 { 8. } else { 15. })
                    .py(8.)
                    .center()
                    .radius(14.)
                    .continuous_corners()
                    .motion(crate::knob::SOFT)
                    .fill(self.accent.alpha(if active { 0.13 } else { 0. }))
                    .child(self.home_label(title, 15., 560., ink));
                tab.radius(16.)
                    .continuous_corners()
                    .hover_fill(self.primary.alpha(0.04))
                    .press_fill(self.accent.alpha(0.08))
                    .pressed(self, 0.95)
                    .press_scale_snap_reduced_motion(true)
                    .child(chip)
            }
            Style::Liquid => {
                let color = if active { self.primary } else { self.secondary };
                tab.radius(12.)
                    .hover_fill(self.primary.alpha(0.05))
                    .press_fill(self.primary.alpha(0.08))
                    .child(
                        col()
                            .px(9.)
                            .gap(6.)
                            .center()
                            .child(self.home_label(title, 15., 560., color))
                            .child(el().size(24., 2.5).radius(1.25).fill(if active {
                                self.accent
                            } else {
                                Color::TRANSPARENT
                            })),
                    )
            }
        }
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
                .hover_fill(self.primary.alpha(0.06))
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
        // A pasted phrase should not push the whole suggestions shelf down.
        // The button keeps the full accessible label and restores the original query.
        let surface = self.surface();
        button
            .min_h(ACTION_TARGET)
            .center()
            .hover_group()
            .help(term)
            .child(
                row()
                    .center_y()
                    .gap(8.)
                    .px(14.)
                    .py(9.)
                    .radius(radius)
                    .max_w((width - 32.).min(320. * self.scale))
                    .fill(surface)
                    .group_fill(surface.mix(self.primary, 0.05))
                    .child(icon(&RECENT, 16.).color(self.secondary))
                    .child(
                        self.preference_label(term, 15., 500., self.primary)
                            .truncate(),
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
        let material = self.style == Style::Material;
        let side = if compact { 48. } else { 60. };
        let photo = el().size(side, side);
        let (photo, symbol) = match image {
            CollectionArt::Artist(i) => {
                let photo = if material {
                    photo.corners(Self::artist_corners(i, side))
                } else {
                    photo.radius(side / 2.)
                };
                (photo.pixels(art::portrait(i)), &crate::controls::PLAY)
            }
            CollectionArt::Cover(i, source) => (
                self.release_image(photo.radius(10.), i, source),
                &crate::controls::PLAY,
            ),
            CollectionArt::Catalog(cover, symbol) => {
                let photo = photo.radius(10.);
                let photo = match cover {
                    Some(cover) => photo.pixels_fit(&cover.pixels, SurfaceFit::Fit),
                    None => photo
                        .fill(self.primary.alpha(0.06))
                        .center()
                        .child(icon(&library::NOTE, 24.).color(self.accent)),
                };
                (photo, symbol)
            }
        };
        let size = if compact { 16. } else { 18. };
        let labels = col()
            .grow(1.)
            .min_w(0.)
            .gap(3.)
            .child(self.preference_label(name, size, 600., self.primary))
            .child(self.preference_label(description, 14., 440., self.secondary));
        let inset = if self.style == Style::Liquid { 6. } else { 12. };
        let open = open
            .grow(1.)
            .min_w(0.)
            .center_y()
            .gap(if compact { 8. } else { 12. })
            .pl(inset)
            .py(10.)
            .hover_fill(self.primary.alpha(0.04))
            .press_fill(self.primary.alpha(0.09))
            .child(photo)
            .child(labels);
        // Keep a full touch target around the smaller visual control.
        let play = play
            .size(ACTION_TARGET, ACTION_TARGET)
            .center()
            .radius(24.)
            .hover_fill(self.primary.alpha(0.06))
            .pressed(self, 0.94)
            .press_scale_snap_reduced_motion(true)
            .child(
                el().size(38., 38.)
                    .center()
                    .radius(if material { 13. } else { 19. })
                    .fill(self.accent.alpha(0.12))
                    .child(icon(symbol, 21.).color(self.accent)),
            );
        let line = row()
            .w_full()
            .center_y()
            .gap(8.)
            .clip_rounded(if material { 22. } else { 16. })
            .pr(inset)
            .child(open)
            .child(play);
        if material {
            line.fill(self.surface())
        } else {
            line
        }
    }

    pub fn search_result(self, button: El, name: &str, kind: &str, image: Image) -> El {
        let lyric = matches!(image, Image::Song(..));
        let (side, inset, gap) = match self.style {
            Style::Liquid => (48., 6., 12.),
            Style::Material if lyric => (48., 12., 12.),
            Style::Material => (40., 12., 10.),
            Style::Miuix => (40., 12., 12.),
        };
        let tile = el().size(side, side).radius(10.).center();
        let badge = |tile: El, symbol| {
            tile.fill(self.primary.alpha(0.06))
                .child(icon(symbol, side * 0.56).color(self.accent))
        };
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
            Image::Playlist(None) => badge(tile, &player::LIST),
            Image::Metadata(symbol) => badge(tile, symbol),
        };
        let title = self.preference_label(name, 16., 540., self.primary);
        let mut line = button
            .center_y()
            .gap(gap)
            .px(inset)
            .py(8.)
            .min_h(56.)
            .radius(12.)
            .hover_fill(self.primary.alpha(0.05))
            .press_fill(self.accent.alpha(0.12))
            .child(leading);
        if self.style == Style::Material && lyric {
            let surface = self.surface();
            line = line
                .py(12.)
                .radius(20.)
                .fill(surface)
                .hover_fill(surface.mix(self.primary, 0.04))
                .press_fill(surface.mix(self.accent, 0.12));
        } else if self.style != Style::Material {
            line = line.w_full();
        }
        if self.style == Style::Miuix
            && !lyric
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
        let mut group = col().w_full().gap(6.);
        if featured.len() > 0 {
            let height = 86. * self.scale.max(1.);
            group = group.child(mounted(
                s,
                "found-collections",
                featured,
                1,
                height,
                |i, row| col().w_full().pt(if i > 0 { 6. } else { 0. }).children(row),
            ));
        }
        if details.len() > 0 {
            // A verse needs enough space to show the context around the match.
            let lyrics = details.lyrics();
            let pair_width = if lyrics { 800. } else { 380. };
            let two = self.style == Style::Material && width >= pair_width * self.scale;
            let per_row = if two { 2 } else { 1 };
            let height = if lyrics { 94. } else { 64. };
            group = group.child(mounted(
                s,
                "found-details",
                details,
                per_row,
                height * self.scale.max(1.),
                move |i, items| match self.style {
                    Style::Material if lyrics && i > 0 => columns(items, two).pt(6.),
                    Style::Material => columns(items, two),
                    Style::Liquid if i > 0 => {
                        col().w_full().child(self.divider(66.)).children(items)
                    }
                    _ => col().w_full().children(items),
                },
            ));
        }
        let group = if self.style == Style::Miuix {
            self.preference_group(vec![group], 0.)
        } else {
            group
        };
        col().w_full().px(6.).child(group)
    }

    pub fn genre_tiles(self, tiles: Vec<El>, width: f32) -> El {
        // A single strip of six genres used to leave less than 70 points for
        // each name when the desktop queue was open. Keep both rows balanced.
        let unit = self.scale.max(1.);
        let capacity = ((width - 32. + 10.) / (148. * unit + 10.)).floor().max(1.) as usize;
        let count = tiles.len();
        if capacity <= 2 || count <= 2 {
            return columns(tiles, width >= 300. * self.scale).px(6.);
        }
        let per_row = count.div_ceil(count.div_ceil(capacity));
        let mut grid = col().w_full().gap(10.).px(6.);
        let mut tiles = tiles.into_iter();
        while tiles.len() > 0 {
            let mut line = row().w_full().gap(10.);
            for tile in tiles.by_ref().take(per_row) {
                line = line.child(tile.flex_basis(0.).grow(1.).min_w(0.));
            }
            grid = grid.child(line);
        }
        grid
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
            _ if self.wide_content(width) => {
                let mut lines = Vec::with_capacity(songs.len().div_ceil(2));
                let mut songs = songs.into_iter();
                while let Some(left) = songs.next() {
                    let right = songs.next().unwrap_or_else(|| el().inert());
                    let cell = |item: El| item.flex_basis(0.).grow(1.).min_w(0.);
                    lines.push(row().w_full().gap(12.).child(cell(left)).child(cell(right)));
                }
                self.preference_group(lines, 0.)
            }
            Style::Miuix => self.preference_group(songs, 0.),
            Style::Liquid => self.preference_group(songs, 66.),
        };
        el().w_full().px(6.).child(group)
    }

    pub fn song_suggestion(self, tile: El, name: &str, artist: &str, cover: &rune::Pixels) -> El {
        let tile = tile
            .center_y()
            .gap(12.)
            .py(10.)
            .hover_fill(self.primary.alpha(0.05))
            .press_fill(self.accent.alpha(0.10));
        let tile = match self.style {
            Style::Liquid => tile.w_full().px(6.).radius(12.),
            Style::Material => tile
                .px(12.)
                .radius(20.)
                .fill(self.surface())
                .hover_fill(self.surface().mix(self.primary, 0.04)),
            Style::Miuix => tile.px(12.).w_full().radius(12.),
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
