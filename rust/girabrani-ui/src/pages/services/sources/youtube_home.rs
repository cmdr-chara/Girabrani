//! YouTube Home reads Liked Music. Plays are local to this session.
use super::*;
use crate::{controls::PLAYER_PLAY, navigation::DockLayout};
use girabrani_platform::services::Video;
use rune::{SurfaceFit, icon};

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
    loading: bool,
    filter: Filter,
    recent: Vec<Listen>,
    queue: Option<ResumeQueue>,
}

impl Home {
    fn active(&self, s: &State) -> Filter {
        if self.filter == Filter::Recent && s.settings.private_session {
            Filter::All
        } else {
            self.filter
        }
    }

    pub(super) fn show_playlists(&self, s: &State) -> bool {
        matches!(self.active(s), Filter::All | Filter::Playlists)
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
            .child(artwork(l, last.image.as_ref(), 64., 40.))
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
                        l.home_label(last.video.display_channel(), 13., 450., l.secondary)
                            .max_lines(1),
                    ),
            )
            .child(l.home_label(&time, 13., 520., l.secondary))
            .child(icon(&PLAYER_PLAY, 22.).color(l.primary));
        dock.surface(button, l.tokens().group_radius)
    }
}

fn load(s: &mut State, _: &mut Tx) {
    let home = &mut s.pages.youtube_home;
    if home.loading || home.liked.page.is_some() {
        return;
    }
    let Some(account) = s.pages.accounts.get(Service::YouTube).cloned() else {
        return;
    };
    let Some(handle) = s.handle.clone() else {
        return;
    };
    home.loading = true;
    home.liked.error = None;
    std::thread::spawn(move || {
        let result = account.videos(&VideoFeed::LikedMusic, None);
        handle.update(move |s, _| {
            if !s
                .pages
                .accounts
                .get(Service::YouTube)
                .is_some_and(|a| Arc::ptr_eq(a, &account))
            {
                return;
            }
            let home = &mut s.pages.youtube_home;
            home.loading = false;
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

fn artwork(l: Layout, image: Option<&art::Sleeve>, width: f32, height: f32) -> El {
    let tile = el()
        .size(width, height)
        .clip_rounded(l.tokens().cover_radius.min(height * 0.2))
        .center()
        .fill(l.accent.alpha(0.12));
    match image {
        Some(image) => tile.pixels_fit(&image.pixels, SurfaceFit::Fill),
        None => tile.child(icon(&PLAYER_PLAY, 26.).color(l.accent)),
    }
}

fn card(
    l: Layout,
    width: f32,
    filter: Filter,
    index: usize,
    video: &Video,
    image: Option<&art::Sleeve>,
) -> El {
    let recent = filter == Filter::Recent;
    let side = if recent {
        (width * 0.39).clamp(132., 184.)
    } else {
        (width * 0.78).clamp(140., 300.)
    };
    let channel = video.display_channel();
    let title = video.display_title();
    let mut image_tile = artwork(l, image, side, side * 9. / 16.);
    if !recent && image.is_some() {
        image_tile = image_tile.child(
            el().pin(None, None, Some(12.), Some(12.))
                .size(38., 38.)
                .radius(19.)
                .center()
                .fill(rune::Color::BLACK.alpha(0.72))
                .child(icon(&PLAYER_PLAY, 18.).color(rune::Color::WHITE)),
        );
    }
    col()
        .key(format!("youtube-home-{filter:?}-{index}"))
        .w(side)
        .role("button")
        .label(format!("{title} · {channel}"))
        .focusable(true)
        .tab_always(true)
        .press_on_return()
        .press_scale(0.98)
        .press_scale_snap_reduced_motion(true)
        .on_press(move |s: &mut State, tx: &mut Tx| play(s, tx, filter, index))
        .child(image_tile)
        .child(
            l.video_title(title, if recent { 15. } else { 19. }, 650.)
                .pt(8.)
                .max_lines(1),
        )
        .child(
            l.home_label(channel, 14., 450., l.secondary)
                .pt(2.)
                .max_lines(1),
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
    if recent || picks.is_some() {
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
                .focusable(true)
                .tab_always(true)
                .press_on_return()
                .on_press(move |s: &mut State| s.pages.youtube_home.filter = filter)
                .child(
                    el().px(if width < 360. { 9. } else { 16. })
                        .py(8.)
                        .radius(if l.style == Style::Liquid { 22. } else { 12. })
                        .fill(if selected {
                            l.primary
                        } else {
                            l.primary.alpha(0.09)
                        })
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
            let cards = home
                .picks(page, s.settings.private_session)
                .into_iter()
                .enumerate()
                .map(|(position, i)| {
                    card(
                        l,
                        if short { width.min(184.) } else { width },
                        Filter::Picks,
                        position,
                        &page.videos[i],
                        home.liked.images[i].as_ref(),
                    )
                });
            let shelf = row().key("youtube-picks").children(cards);
            body = body.child(if short {
                l.shelf(shelf)
            } else {
                l.home_shelf(t.for_you, shelf)
            });
        } else if let Some(error) = &home.liked.error {
            let message = if matches!(error, AccountError::Quota) {
                t.youtube_quota
            } else {
                t.youtube_error
            };
            body = body
                .child(note(message, l))
                .child(action("youtube-home-retry", t.youtube_retry, l).on_press(load));
        } else if home.loading {
            body = body.child(note(t.loading, l));
        }
    }
    if recent && matches!(active, Filter::All | Filter::Recent) {
        let cards = home.recent.iter().enumerate().map(|(i, item)| {
            card(
                l,
                width,
                Filter::Recent,
                i,
                &item.video,
                item.image.as_ref(),
            )
        });
        body = body.child(l.home_shelf(t.recent, row().key("youtube-recent").children(cards)));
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
