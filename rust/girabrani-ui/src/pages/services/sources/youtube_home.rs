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

    #[cfg(any(target_os = "macos", target_os = "ios"))]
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
    #[cfg(any(target_os = "macos", target_os = "ios"))]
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
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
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
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    if embedded {
        videos::play_in_player(s, tx, page, index, images);
        return;
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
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
        .clip_rounded(l.tokens().cover_radius.min(side * 0.2))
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
    side: f32,
    short: bool,
    index: usize,
    video: &Video,
    image: Option<&art::Sleeve>,
) -> El {
    let inset = if short { 10. } else { 16. };
    let size = if short { 14. } else { 18. };
    let lines = if short { 1 } else { 2 };
    let caption = (size * lines as f32 * 1.4 + 22.) * l.scale + inset;
    let height = side * if short { 0.49 } else { 0.72 } + caption;
    let tone = image.map_or(l.accent, |cover| {
        Color::srgb(cover.palette.vinyl_colors()[0])
    });
    let base = tone.mix(Color::BLACK, 0.62);
    let radius = if short { 12. } else { 18. };
    let mut tile = col()
        .size(side, height)
        .clip_rounded(radius)
        .continuous_corners()
        .fill(base);
    if let Some(image) = image {
        let fade = (height - caption) / height;
        tile = tile
            .child(
                el().absolute(0., 0.)
                    .size(side, height - caption + 28.)
                    .pixels_fit(&image.pixels, SurfaceFit::Fill)
                    .inert(),
            )
            .child(
                el().absolute(0., 0.)
                    .w_full()
                    .h_full()
                    .linear_gradient(
                        std::f32::consts::PI,
                        [
                            (0., base.alpha(0.)),
                            (fade * 0.52, base.alpha(0.)),
                            (fade, base.alpha(0.93)),
                            (fade + 0.08, base),
                            (1., base),
                        ],
                    )
                    .inert(),
            );
    }
    // Give mixed-script titles the same foreground, including the Apple font fallback.
    let on_art = Layout {
        primary: Color::WHITE,
        ..l
    };
    let play = if short { 28. } else { 36. };
    tile = tile
        .child(
            el().pin(None, Some(12.), Some(12.), None)
                .size(play, play)
                .radius(play / 2.)
                .center()
                .fill(Color::WHITE.alpha(0.94))
                .child(icon(&PLAYER_PLAY, play * 0.62).color(base)),
        )
        .child(el().grow(1.))
        .child(
            col()
                .w_full()
                .px(inset)
                .pb(inset)
                .gap(4.)
                .child(
                    on_art
                        .video_title(video.display_title(), size, 680.)
                        .max_lines(lines),
                )
                .child(
                    on_art
                        .video_title(video.display_channel(), if short { 12. } else { 14. }, 460.)
                        .opacity(0.82)
                        .max_lines(1),
                ),
        );
    track_button(tile, Filter::Picks, index, video)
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
        .gap(if short { 6. } else { 16. })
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
            let wide = l.wide_home(width) && !short;
            let columns = ((width + 12.) / (216. * l.scale.max(1.))).floor().max(2.);
            let side = if short {
                (width * 0.6).clamp(160., 224.)
            } else if wide {
                (width + 12.) / columns - 12.
            } else {
                (width * 0.64).clamp(196., 270.)
            };
            let cards = home
                .picks(page, s.settings.private_session)
                .into_iter()
                .enumerate()
                .map(|(position, i)| {
                    pick(
                        l,
                        side,
                        short,
                        position,
                        &page.videos[i],
                        home.liked.images[i].as_ref(),
                    )
                });
            let shelf = l
                .shelf(row().key("youtube-picks").children(cards))
                .scroll_edge_fade(if wide { 0. } else { 16. })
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
                if wide && page.videos.len() > columns as usize {
                    let step = width + 12.;
                    heading = heading
                        .child(page_button(l, t, false, step, home.at_start))
                        .child(page_button(l, t, true, step, home.at_end));
                }
                body = body.child(col().w_full().gap(10.).child(heading).child(shelf));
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
            body = body.child(note(t.loading, l));
        }
    }
    if recent && matches!(active, Filter::All | Filter::Recent) {
        let tracks = home
            .recent
            .iter()
            .enumerate()
            .map(|(i, item)| recent_row(l, i, item));
        body = body.child(
            col()
                .w_full()
                .gap(8.)
                .child(l.home_title(t.recent_short))
                .children(tracks),
        );
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;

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
