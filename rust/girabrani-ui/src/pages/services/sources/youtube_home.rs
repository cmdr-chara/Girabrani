//! YouTube Home reads Liked Music. Plays are local to this session.
use super::*;
use crate::{controls::PLAYER_PLAY, navigation::DockLayout};
use girabrani_platform::services::Video;
use rune::{Color, SurfaceFit, icon};

#[derive(Default, PartialEq, Clone, Copy, Debug)]
enum Filter {
    #[default]
    All,
    Picks,
    Recent,
    Playlists,
}

struct Listen {
    video: Video,
    image: Option<art::Sleeve>,
    elapsed: u32,
}

struct ResumeQueue {
    page: Arc<VideoPage>,
    images: Vec<Option<art::Sleeve>>,
    index: usize,
}

#[derive(Default)]
pub(crate) struct Home {
    pub(in crate::pages::services) liked: videos::Browser,
    loading: Option<Arc<()>>,
    filter: Filter,
    at_start: bool,
    at_end: bool,
    recent: Vec<Listen>,
    queue: Option<ResumeQueue>,
}

impl Home {
    fn active(&self, s: &State) -> Filter {
        match self.filter {
            Filter::Recent if s.settings.private_session || self.recent.is_empty() => Filter::All,
            Filter::Picks
                if self
                    .liked
                    .page
                    .as_ref()
                    .is_none_or(|page| page.videos.is_empty()) =>
            {
                Filter::All
            }
            other => other,
        }
    }

    pub(super) fn show_playlists(&self, s: &State) -> bool {
        matches!(self.active(s), Filter::All | Filter::Playlists)
    }

    pub(super) fn playlists_only(&self) -> bool {
        self.filter == Filter::Playlists
    }

    pub(crate) fn can_resume(&self, s: &State) -> bool {
        !s.settings.private_session && self.queue.is_some() && !self.recent.is_empty()
    }

    // Keep the original playlist order for ties. Recently played tracks go
    // behind other songs from the listener's most frequent channels.
    fn picks(&self, page: &VideoPage, private: bool) -> Vec<usize> {
        let mut order: Vec<_> = (0..page.videos.len()).collect();
        if !private && !self.recent.is_empty() {
            order.sort_by_key(|&index| {
                let video = &page.videos[index];
                let played = self.recent.iter().position(|v| v.video.id == video.id);
                let affinity = self
                    .recent
                    .iter()
                    .filter(|v| !video.channel.is_empty() && v.video.channel == video.channel)
                    .count();
                (
                    played.is_some(),
                    std::cmp::Reverse(played.unwrap_or(affinity)),
                )
            });
        }
        order
    }

    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
    pub(crate) fn remember(
        &mut self,
        page: &Arc<VideoPage>,
        index: usize,
        images: &[Option<art::Sleeve>],
        progress: girabrani_platform::services::youtube_player::Progress,
    ) {
        let video = &page.videos[index];
        if progress.playing
            && self
                .queue
                .as_ref()
                .is_none_or(|q| q.index != index || !Arc::ptr_eq(page, &q.page))
        {
            self.queue = Some(ResumeQueue {
                page: page.clone(),
                images: images.to_vec(),
                index,
            });
        }
        let elapsed = if progress.duration > 0 && progress.elapsed >= progress.duration {
            0
        } else {
            progress.elapsed
        };
        if let Some(last) = self.recent.first_mut()
            && last.video.id == video.id
        {
            if last.video != *video {
                last.video = video.clone();
            }
            last.elapsed = elapsed;
        } else if progress.playing {
            self.recent.retain(|item| item.video.id != video.id);
            self.recent.insert(
                0,
                Listen {
                    video: video.clone(),
                    image: images.get(index).cloned().flatten(),
                    elapsed,
                },
            );
            self.recent.truncate(10);
        }
    }

    pub(crate) fn mini(&self, dock: DockLayout, t: &Strings) -> El {
        let l = dock.layout;
        let last = &self.recent[0];
        let time = player::time(last.elapsed / 1000);
        let button = row()
            .key("youtube-resume")
            .w_full()
            .h(dock.mini_height)
            .center_y()
            .px(12.)
            .gap(12.)
            .role("button")
            .focusable(true)
            .tab_always(true)
            .press_on_return()
            .label(format!("{} · {} · {time}", t.play, last.video.title))
            .on_press(resume)
            .child(artwork(l, last.image.as_ref(), 44., &library::NOTE))
            .child(
                col()
                    .min_w(0.)
                    .grow(1.)
                    .gap(2.)
                    .child(
                        l.video_title(last.video.display_title(), 15., 630.)
                            .max_lines(1),
                    )
                    .child(
                        Layout {
                            primary: l.secondary,
                            ..l
                        }
                        .video_title(last.video.display_channel(), 13., 450.)
                        .max_lines(1),
                    ),
            )
            .child(l.home_label(&time, 13., 520., l.secondary))
            .child(
                el().size(36., 36.)
                    .radius(18.)
                    .center()
                    .fill(l.primary)
                    .child(icon(&PLAYER_PLAY, 21.).color(l.background)),
            );
        dock.surface(button, l.tokens().group_radius)
    }
}

fn load(s: &mut State, _: &mut Tx) {
    let home = &s.pages.youtube_home;
    if home.loading.is_some() || (home.liked.page.is_some() && home.liked.error.is_none()) {
        return;
    }
    refresh_likes(s);
}

pub(in crate::pages::services) fn refresh_likes(s: &mut State) {
    let home = &mut s.pages.youtube_home;
    let Some(account) = s.pages.accounts.get(Service::YouTube).cloned() else {
        return;
    };
    let Some(handle) = s.handle.clone() else {
        return;
    };
    // A new rating can supersede a pending load. A disconnect drops the job.
    let job = Arc::new(());
    home.loading = Some(job.clone());
    home.liked.error = None;
    std::thread::spawn(move || {
        let result = account.videos(&VideoFeed::LikedMusic, None);
        handle.update(move |s, _| {
            let home = &mut s.pages.youtube_home;
            if !home
                .loading
                .as_ref()
                .is_some_and(|pending| Arc::ptr_eq(pending, &job))
            {
                return;
            }
            home.loading = None;
            match result {
                Err(error) => home.liked.error = Some(error),
                Ok(mut page) => {
                    page.videos.retain(|video| video.id.is_some());
                    let page = Arc::new(page);
                    home.liked.images = vec![None; page.videos.len()];
                    home.liked.page = Some(page.clone());
                    if let Some(handle) = s.handle.clone() {
                        videos::thumbnails(handle, page, false);
                    }
                }
            }
        });
    });
}

fn resume(s: &mut State, tx: &mut Tx) {
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
    {
        let home = &s.pages.youtube_home;
        let Some(queue) = home.queue.as_ref() else {
            return;
        };
        let elapsed = home.recent[0].elapsed;
        videos::play_in_player(s, tx, queue.page.clone(), queue.index, queue.images.clone());
        if let Some(session) = &mut s.player.youtube {
            session.resume_at = elapsed;
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "android")))]
    let _ = (s, tx);
}

fn play(s: &mut State, tx: &mut Tx, filter: Filter, index: usize) {
    let home = &s.pages.youtube_home;
    let (page, images) = if filter == Filter::Recent {
        let videos = home.recent.iter().map(|item| item.video.clone()).collect();
        let images: Vec<_> = home.recent.iter().map(|item| item.image.clone()).collect();
        (Arc::new(VideoPage { videos, next: None }), images)
    } else {
        let Some(page) = home.liked.page.clone() else {
            return;
        };
        let order = home.picks(&page, s.settings.private_session);
        let videos = order.iter().map(|&i| page.videos[i].clone()).collect();
        let images = order
            .iter()
            .map(|&i| home.liked.images[i].clone())
            .collect();
        (Arc::new(VideoPage { videos, next: None }), images)
    };
    let Some(video) = page.videos.get(index) else {
        return;
    };
    let Some(stream) = video.id.as_deref().and_then(Stream::youtube_video) else {
        return;
    };
    let embedded = videos::EMBEDS && video.embeddable;
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
    if embedded {
        videos::play_in_player(s, tx, page, index, images);
        return;
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "android")))]
    let _ = images;
    let link = stream.link().to_owned();
    s.pages.sources.link = Some(link.clone());
    play_stream(s, tx, &link, embedded.then_some(stream));
}

pub(super) fn artwork(
    l: Layout,
    image: Option<&art::Sleeve>,
    side: f32,
    symbol: &'static rune::Icon,
) -> El {
    let tile = el()
        .size(side, side)
        .radius(l.tokens().cover_radius.min(side * 0.14))
        .continuous_corners()
        .center();
    match image {
        Some(image) => tile.pixels_fit(&image.pixels, SurfaceFit::Fill),
        None => tile
            .fill(l.accent.alpha(0.12))
            .child(icon(symbol, side * 0.46).color(l.accent)),
    }
}

fn track_button(base: El, filter: Filter, index: usize, video: &Video) -> El {
    base.key(format!("youtube-home-{filter:?}-{index}"))
        .role("button")
        .label(format!(
            "{} · {}",
            video.display_title(),
            video.display_channel()
        ))
        .focusable(true)
        .tab_always(true)
        .press_on_return()
        .press_scale(0.98)
        .press_scale_snap_reduced_motion(true)
        .on_press(move |s: &mut State, tx: &mut Tx| play(s, tx, filter, index))
}

fn pick(
    l: Layout,
    [width, height]: [f32; 2],
    lead: bool,
    index: usize,
    video: &Video,
    image: Option<&art::Sleeve>,
) -> El {
    let large = lead && width >= 400. * l.scale;
    let inset = if large {
        24.
    } else if lead {
        16.
    } else {
        12.
    };
    let title = if large {
        30.
    } else if lead {
        22.
    } else {
        16.
    };
    let radius = match l.style {
        Style::Material => 26.,
        Style::Miuix => 12.,
        Style::Liquid if lead => 22.,
        Style::Liquid => 16.,
    };
    let tone = image.map_or(l.accent, |cover| {
        Color::srgb(cover.palette.vinyl_colors()[0])
    });
    let base = tone.mix(Color::srgb(0x080913), 0.86);
    let mut tile = col()
        .size(width, height)
        .clip_rounded(radius)
        .continuous_corners()
        .hover_group()
        .fill(base);
    if let Some(image) = image {
        tile = tile.child(
            el().absolute(0., 0.)
                .size(width, height)
                .pixels_fit(&image.pixels, SurfaceFit::Fill)
                .group_scale(1.045)
                .group_motion(rune::Spring::new(0.3, 0.), rune::Spring::new(0.3, 0.))
                .inert(),
        );
    }
    let fade = el()
        .absolute(0., 0.)
        .size(width, height)
        .linear_gradient(
            std::f32::consts::PI,
            [
                (0., base.alpha(0.02)),
                (0.22, base.alpha(0.06)),
                (if height < 230. { 0.43 } else { 0.58 }, base.alpha(0.82)),
                (1., base),
            ],
        )
        .inert();
    let on_art = Layout {
        primary: Color::WHITE,
        ..l
    };
    let play = if large {
        56.
    } else if lead {
        44.
    } else {
        30.
    };
    let button = || {
        el().size(play, play)
            .radius(play / 2.)
            .center()
            .fill(Color::WHITE.alpha(0.96))
            .shadow(2., 8., Color::BLACK.alpha(0.18))
            .child(icon(&PLAYER_PLAY, play * 0.56).color(base))
    };
    let mut top = row().w_full().center_y();
    if !lead {
        top = top.child(button());
    }
    if let Some(seconds) = video.duration.filter(|&value| value > 0) {
        top = top.child(el().grow(1.)).child(
            el().px(8.)
                .py(4.)
                .radius(8.)
                .fill(Color::BLACK.alpha(0.68))
                .child(l.home_label(&player::time(seconds as u32), 12., 620., Color::WHITE)),
        );
    }
    let caption = col()
        .min_w(0.)
        .grow(1.)
        .gap(4.)
        .child(
            on_art
                .video_title(video.display_title(), title, 710.)
                .max_lines(if lead { 3 } else { 2 }),
        )
        .child(
            on_art
                .video_title(video.display_channel(), if lead { 15. } else { 13. }, 500.)
                .opacity(0.87)
                .max_lines(1),
        );
    let foot = row().w_full().gap(12.).center_y().child(caption);
    let foot = if lead { foot.child(button()) } else { foot };
    track_button(
        tile.padding(inset)
            .child(fade)
            .child(top)
            .child(el().grow(1.))
            .child(foot),
        Filter::Picks,
        index,
        video,
    )
}

/// Keep a full page of recommendations together as the listener swipes.
/// The lead and supporting covers all use positions in the same playback queue.
fn spread(width: f32, scale: f32, count: usize, card: impl Fn(usize, [f32; 2], bool) -> El) -> El {
    let wide = width >= 600. * scale;
    let full = width >= 840. * scale;
    let gap = 12.;
    let small = (width * 0.19).clamp(136. * scale, 218. * scale);
    let height = small * 2. + gap;
    let mut page = if wide { row() } else { col() }.w(width).gap(gap);
    let lead_width = if !wide || count == 1 {
        width
    } else if full && count > 3 {
        (width - gap) * 0.48
    } else {
        (width - gap) * 0.61
    };
    let lead_height = if wide {
        height
    } else {
        let top = (width * 0.5).clamp(178. * scale, 300. * scale);
        // Match the preceding pages when the final track has a page to itself.
        if count == 1 { top + gap + small } else { top }
    };
    page = page.child(card(0, [lead_width, lead_height], true));
    if count == 1 {
        return page;
    }
    let rest_width = if wide {
        width - lead_width - gap
    } else {
        width
    };
    let columns = if full && count > 3 || !wide { 2 } else { 1 };
    let mut rest = col().gap(gap).w(rest_width);
    for first in (1..count).step_by(columns) {
        let n = columns.min(count - first);
        let w = (rest_width + gap) / n as f32 - gap;
        let h = if wide && count == 2 { height } else { small };
        let mut line = row().gap(gap).w_full();
        for i in first..first + n {
            line = line.child(card(i, [w, h], false));
        }
        rest = rest.child(line);
    }
    page.child(rest)
}

fn recent_row(l: Layout, index: usize, item: &Listen) -> El {
    let video = &item.video;
    let line = row()
        .w_full()
        .min_h(56.)
        .center_y()
        .gap(12.)
        .pr(8.)
        .radius(12.)
        .hover_fill(l.home_surface())
        .child(artwork(l, item.image.as_ref(), 48., &library::NOTE))
        .child(
            col()
                .grow(1.)
                .min_w(0.)
                .gap(3.)
                .child(l.video_title(video.display_title(), 16., 590.).max_lines(1))
                .child(
                    Layout {
                        primary: l.secondary,
                        ..l
                    }
                    .video_title(video.display_channel(), 14., 440.)
                    .max_lines(1),
                ),
        )
        .children(
            video
                .duration
                .filter(|&s| s > 0)
                .map(|s| l.home_label(&player::time(s as u32), 14., 460., l.secondary)),
        )
        .child(icon(&PLAYER_PLAY, 20.).color(l.primary));
    track_button(line, Filter::Recent, index, video)
}

fn page_button(l: Layout, t: &Strings, forward: bool, step: f32, disabled: bool) -> El {
    let (key, name, angle) = if forward {
        ("youtube-picks-next", t.youtube_next, 0.)
    } else {
        (
            "youtube-picks-previous",
            t.youtube_previous,
            std::f32::consts::PI,
        )
    };
    el().key(key)
        .size(44., 44.)
        .center()
        .role("button")
        .label(name)
        .focusable(true)
        .tab_always(true)
        .press_on_return()
        .disabled(disabled)
        .on_press(move |_: &mut State, tx: &mut Tx| {
            tx.read_scroll_offset("youtube-picks", move |_: &mut State, pos, tx| {
                if let Some(pos) = pos {
                    // The last page can be shorter. Step back to the same grid.
                    let page = if forward {
                        ((pos.offset[0] + 1.) / step).floor() + 1.
                    } else {
                        ((pos.offset[0] - 1.) / step).ceil() - 1.
                    };
                    tx.scroll_to_x("youtube-picks", (page * step).clamp(0., pos.max[0]));
                }
            });
        })
        .child(
            el().size(32., 32.)
                .radius(16.)
                .center()
                .fill(l.home_surface())
                .hover_fill(l.primary.alpha(0.14))
                .child(
                    icon(&library::CHEVRON, 14.)
                        .rotate(angle)
                        .color(if disabled {
                            l.primary.alpha(0.28)
                        } else {
                            l.primary
                        }),
                ),
        )
}

pub(super) fn sections(s: &State, l: Layout, t: &Strings, width: f32, short: bool) -> El {
    let home = &s.pages.youtube_home;
    let picks = home.liked.page.as_ref().filter(|p| !p.videos.is_empty());
    let recent = !home.recent.is_empty() && !s.settings.private_session;
    let active = home.active(s);
    let mut body = col()
        .key("youtube-home")
        .w_full()
        .gap(if short {
            6.
        } else if width < 600. {
            8.
        } else {
            16.
        })
        .on_mount(load);
    if recent || picks.is_some() || home.liked.page.is_some() || home.liked.error.is_some() {
        let mut filters = row()
            .key("youtube-filters")
            .w_full()
            .scroll_x()
            .scroll_mouse_drag(true)
            .gap(8.);
        for (filter, name, visible) in [
            (Filter::All, t.all, true),
            (Filter::Picks, t.for_you, picks.is_some()),
            (Filter::Recent, t.recent_short, recent),
            (Filter::Playlists, t.playlists, true),
        ] {
            if !visible {
                continue;
            }
            let selected = active == filter;
            let chip = row()
                .key(format!("youtube-filter-{filter:?}"))
                .min_h(44.)
                .center()
                .role("button")
                .label(name)
                .checked(selected)
                .focusable(true)
                .tab_always(true)
                .press_on_return()
                .on_press(move |s: &mut State| s.pages.youtube_home.filter = filter)
                .child(
                    el().px(if width < 360. { 9. } else { 16. })
                        .py(8.)
                        .radius(if l.style == Style::Liquid { 22. } else { 12. })
                        .fill(if selected { l.accent } else { l.home_surface() })
                        .child(l.home_label(
                            name,
                            14.,
                            580.,
                            if selected { l.background } else { l.primary },
                        )),
                );
            filters = filters.child(chip);
        }
        body = body.child(filters);
    }
    if matches!(active, Filter::All | Filter::Picks) {
        if let Some(page) = picks {
            let scale = l.scale.max(1.);
            let order = home.picks(page, s.settings.private_session);
            if !l.wide_home(width) {
                let side = l.shelf_side(width);
                let cards = order.iter().enumerate().map(|(index, &i)| {
                    let video = &page.videos[i];
                    let image = artwork(l, home.liked.images[i].as_ref(), side, &library::NOTE);
                    let tile =
                        l.cover_tile(image, side, video.display_title(), video.display_channel());
                    track_button(tile, Filter::Picks, index, video)
                });
                let items = row().key("youtube-picks").children(cards);
                body = body.child(
                    l.shelf_card(l.home_shelf(t.for_you, items))
                        .key("youtube-for-you"),
                );
            } else {
                let per_page = if short {
                    1
                } else if width >= 840. * scale {
                    5
                } else {
                    3
                };
                let step = if short {
                    (width * 0.74).clamp(180., 300.) + 12.
                } else {
                    width + 12.
                };
                let cards = order.chunks(per_page).enumerate().map(|(group, picks)| {
                    let card = |offset: usize, size, lead| {
                        let i = picks[offset];
                        pick(
                            l,
                            size,
                            lead,
                            group * per_page + offset,
                            &page.videos[i],
                            home.liked.images[i].as_ref(),
                        )
                    };
                    if short {
                        card(0, [step - 12., 162. * scale], false)
                    } else {
                        spread(width, scale, picks.len(), card)
                    }
                });
                let shelf = l
                    .shelf(row().key("youtube-picks").children(cards))
                    .scroll_edge_fade(if short { 16. } else { 0. })
                    .on_scroll_offset_state(|s: &mut State, pos, tx| {
                        let edges = (pos.offset[0] < 1., pos.max[0] - pos.offset[0] < 1.);
                        let home = &mut s.pages.youtube_home;
                        if (home.at_start, home.at_end) == edges {
                            tx.live_only();
                        } else {
                            (home.at_start, home.at_end) = edges;
                        }
                    });
                if short {
                    body = body.child(shelf);
                } else {
                    let mut heading = row()
                        .w_full()
                        .center_y()
                        .child(l.home_title(t.for_you).grow(1.).min_w(0.));
                    if page.videos.len() > per_page {
                        heading = heading
                            .child(page_button(l, t, false, step, home.at_start))
                            .child(page_button(l, t, true, step, home.at_end));
                    }
                    body = body.child(col().w_full().gap(10.).child(heading).child(shelf));
                }
            }
        } else if let Some(error) = &home.liked.error {
            let message = if matches!(error, AccountError::Quota) {
                t.youtube_quota
            } else {
                t.youtube_error
            };
            body = body
                .child(note(message, l))
                .child(action("youtube-home-retry", t.youtube_retry, l).on_press(load));
        } else if home.loading.is_some() {
            body = body.child(note(t.loading, l).key("youtube-home-loading"));
        } else if home.liked.page.is_some() && !recent {
            body = body.child(note(t.youtube_likes_empty, l).key("youtube-home-empty"));
        }
    }
    if recent && matches!(active, Filter::All | Filter::Recent) {
        body = body.child(self::recent(s, l, t));
    }
    body
}

pub(super) fn recent(s: &State, l: Layout, t: &Strings) -> El {
    let home = &s.pages.youtube_home;
    if home.recent.is_empty() || s.settings.private_session {
        return el().h(0.);
    }
    let tracks = home
        .recent
        .iter()
        .enumerate()
        .map(|(i, item)| recent_row(l, i, item));
    l.shelf_card(
        col()
            .w_full()
            .gap(8.)
            .child(l.home_title(t.recent_short))
            .children(tracks),
    )
    .key("youtube-recent")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_liked_music_keeps_playlists_and_recent_tracks_reachable() {
        let mut rt = crate::tests::album_runtime(320., 720., 1.);
        rt.update(|s, _| {
            super::super::preview(s, "online-home");
            s.pages.sources.selected = Source::Online(Service::YouTube);
            s.pages.youtube_home.loading = Some(Arc::new(()));
        });
        rt.frame(0.016);
        assert!(rt.find("youtube-home-loading").is_some());
        rt.update(|s, _| {
            let home = &mut s.pages.youtube_home;
            home.loading = None;
            home.liked.page = Some(Arc::new(VideoPage {
                videos: vec![],
                next: None,
            }));
        });
        rt.frame(0.016);
        assert!(rt.find("youtube-home-loading").is_none());
        assert!(rt.find("youtube-home-empty").is_some());
        assert!(rt.find("source-liked").is_some());
        rt.update(|s, _| {
            videos::preview(s);
            s.pages.youtube_home.recent.push(Listen {
                video: s.pages.videos.page.as_ref().unwrap().videos[0].clone(),
                image: None,
                elapsed: 1234,
            });
        });
        rt.frame(0.016);
        assert!(rt.find("youtube-home-empty").is_none());
        assert!(rt.find("youtube-home-Recent-0").is_some());
        rt.update(|s, _| s.settings.private_session = true);
        rt.frame(0.016);
        assert!(rt.find("youtube-home-Recent-0").is_none());
    }

    #[test]
    fn picks_prefer_unplayed_music_from_recent_artists_except_in_private() {
        let mut rt = crate::tests::album_runtime(320., 440., 1.);
        videos::preview(&mut rt.state);
        let mut page = (*rt.state.pages.videos.page.clone().unwrap()).clone();
        page.videos.truncate(3);
        page.videos[1].channel = "Other".into();
        page.videos[2].channel = page.videos[0].channel.clone();
        let mut home = Home::default();
        home.recent.push(Listen {
            video: page.videos[0].clone(),
            image: None,
            elapsed: 1234,
        });
        assert_eq!(home.picks(&page, false), [2, 1, 0]);
        assert_eq!(home.picks(&page, true), [0, 1, 2]);
    }
}
