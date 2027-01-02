//! A page of YouTube results, independent of the local player and queue.
use super::*;
use crate::Style;
use girabrani_platform::services::{AccountError, Video, VideoFeed, VideoPage};
use rune::{Color, Pixels};
use std::sync::Arc;

const MAX_CURSORS: usize = 500;

#[derive(Default)]
pub(in crate::pages) struct Browser {
    query: TextEdit,
    feed: Option<VideoFeed>,
    cursors: Vec<String>,
    pub(super) page: Option<Arc<VideoPage>>,
    pub(super) images: Vec<Option<art::Sleeve>>,
    pub(super) error: Option<AccountError>,
    link: Option<String>,
}

impl Browser {
    pub(super) fn edited(&mut self, edit: &girabrani_platform::services::YouTubeEdit) {
        use girabrani_platform::services::YouTubeEdit;
        let Some(page) = &mut self.page else { return };
        let removed = page.videos.iter().position(|video| match edit {
            YouTubeEdit::Remove { item, .. } => video
                .playlist_item
                .as_ref()
                .is_some_and(|(_, id)| id == item),
            YouTubeEdit::Like {
                video: id,
                liked: false,
            } if self.feed == Some(VideoFeed::Liked) => video.id.as_ref() == Some(id),
            _ => false,
        });
        if let Some(index) = removed {
            Arc::make_mut(page).videos.remove(index);
            self.images.remove(index);
        }
    }

    pub(in crate::pages) fn collection(&self) -> bool {
        matches!(self.feed, Some(VideoFeed::Liked | VideoFeed::Playlist(_)))
    }

    pub(super) fn current_link(&self) -> Option<&str> {
        self.link.as_deref()
    }

    fn next(&self) -> Option<&str> {
        let next = self.page.as_ref()?.next.as_deref()?;
        (self.cursors.len() < MAX_CURSORS && !self.cursors.iter().any(|old| old == next))
            .then_some(next)
    }
}

pub(super) fn liked(s: &mut State, tx: &mut Tx) {
    s.show(Route::YouTube, tx);
    load(s, tx, VideoFeed::Liked, vec![]);
}

pub(super) fn playlist(s: &mut State, tx: &mut Tx, index: usize) {
    s.show(Route::YouTube, tx);
    load(s, tx, VideoFeed::Playlist(index), vec![]);
}

fn submit(s: &mut State, tx: &mut Tx) {
    let term = s.pages.videos.query.text.trim();
    if !term.is_empty() && !matches!(s.pages.playlist_transfer, Transfer::Busy(_)) {
        load(s, tx, VideoFeed::Search(term.to_owned()), vec![]);
    }
}

fn navigate(s: &mut State, tx: &mut Tx, step: i32) {
    let browser = &s.pages.videos;
    let Some(feed) = browser.feed.clone() else {
        return;
    };
    let mut cursors = browser.cursors.clone();
    if step > 0 {
        let Some(next) = browser.next() else { return };
        cursors.push(next.to_owned());
    } else if step < 0 {
        cursors.pop();
    }
    load(s, tx, feed, cursors);
}

fn load(s: &mut State, tx: &mut Tx, feed: VideoFeed, cursors: Vec<String>) {
    let Some(account) = s.pages.accounts.get(Service::YouTube).cloned() else {
        return;
    };
    let Some(handle) = s.handle.clone() else {
        return;
    };
    tx.blur();
    tx.scroll_to_instant("page-body", 0., 0.);
    s.pages.services.failed = false;
    let job = Arc::new(());
    s.pages.playlist_transfer = Transfer::Busy(job.clone());
    let cursor = cursors.last().cloned();
    s.pages.videos = Browser {
        query: std::mem::take(&mut s.pages.videos.query),
        feed: Some(feed.clone()),
        cursors,
        ..Default::default()
    };
    std::thread::spawn(move || {
        let result = account.videos(&feed, cursor.as_deref());
        handle.update(move |s, _| {
            if s.pages.current() != Some(Route::YouTube) || !s.pages.playlist_transfer.active(&job)
            {
                return;
            }
            s.pages.playlist_transfer = Transfer::Idle;
            let browser = &mut s.pages.videos;
            match result {
                Err(error) => browser.error = Some(error),
                Ok(page) => {
                    let page = Arc::new(page);
                    browser.images = vec![None; page.videos.len()];
                    browser.page = Some(page.clone());
                    if let Some(handle) = s.handle.clone() {
                        thumbnails(handle, page, false);
                    }
                }
            }
        });
    });
}

pub(super) fn thumbnails(handle: rune::AppHandle<State>, page: Arc<VideoPage>, catalog: bool) {
    // Release the page on navigation. No disk cache or background prefetch.
    let weak = Arc::downgrade(&page);
    for lane in 0..2 {
        let handle = handle.clone();
        let weak = weak.clone();
        let count = page.videos.len();
        std::thread::spawn(move || {
            for i in (lane..count).step_by(2) {
                let Some(video) = weak.upgrade().map(|p| p.videos[i].clone()) else {
                    break;
                };
                let Some(bytes) = video.thumbnail_bytes() else {
                    continue;
                };
                let Some(image) = art::Sleeve::decode(&bytes).map(art::Sleeve::new) else {
                    continue;
                };
                let source = weak.clone();
                handle.update(move |s, _| {
                    let home = &mut s.pages.youtube_home.liked;
                    let browser = if home
                        .page
                        .as_ref()
                        .is_some_and(|p| source.ptr_eq(&Arc::downgrade(p)))
                    {
                        home
                    } else if catalog
                        && s.pages
                            .artist_sources
                            .youtube
                            .page
                            .as_ref()
                            .is_some_and(|p| source.ptr_eq(&Arc::downgrade(p)))
                    {
                        &mut s.pages.artist_sources.youtube
                    } else if catalog {
                        &mut s.pages.sources.youtube
                    } else {
                        &mut s.pages.videos
                    };
                    if let Some(active) = &browser.page
                        && source.ptr_eq(&Arc::downgrade(active))
                    {
                        browser.images[i] = Some(image);
                    }
                });
            }
        });
    }
}

pub(crate) const EXTERNAL: rune::Icon = rune::Icon {
    name: "youtube-external",
    view: 24.,
    body: r#"<path d="M5 19 19 5M6 5h13v13" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

fn watch(s: &mut State, tx: &mut Tx, index: usize, external: bool) {
    let browser = &mut s.pages.videos;
    let Some(page) = browser.page.clone() else {
        return;
    };
    let Some(video) = page.videos.get(index) else {
        return;
    };
    let Some(stream) = video.id.as_deref().and_then(Stream::youtube_video) else {
        return;
    };
    let link = stream.link().to_owned();
    browser.link = Some(link.clone());
    #[cfg(youtube_player)]
    if video.embeddable && !external {
        let images = browser.images.clone();
        return play_in_player(s, tx, page, index, images);
    }
    play_stream(s, tx, &link, None);
}

#[cfg(youtube_player)]
pub(super) fn play_in_player(
    s: &mut State,
    tx: &mut Tx,
    page: Arc<VideoPage>,
    index: usize,
    images: Vec<Option<art::Sleeve>>,
) {
    if pause_local(s, tx) {
        s.player.preview = None;
        s.player.youtube = player::youtube::Session::new(page, index, images);
        s.pages.services.failed = s.player.youtube.is_none();
        tx.wake_at(0.);
    }
}

pub(super) fn video_row(
    i: usize,
    video: &Video,
    image: Option<&Pixels>,
    l: Layout,
    t: &Strings,
    width: f32,
    catalog: bool,
) -> El {
    let activate = move |s: &mut State, tx: &mut Tx, external| {
        if catalog {
            sources::open_result(s, tx, Service::YouTube, i, external);
        } else {
            watch(s, tx, i, external);
        }
    };
    let prefix = if catalog { "source-yt" } else { "yt" };
    let available = video.id.is_some();
    let title = if available {
        &video.title
    } else {
        t.youtube_unavailable
    };
    let duration = video.duration.filter(|&n| n > 0).map(|seconds| {
        if seconds >= 3600 {
            format!(
                "{}:{:02}:{:02}",
                seconds / 3600,
                seconds / 60 % 60,
                seconds % 60
            )
        } else {
            player::time(seconds as u32)
        }
    });
    let external = !video.embeddable || !cfg!(youtube_player);
    let radius = match l.style {
        Style::Liquid => 10.,
        Style::Material => 14.,
        Style::Miuix => 10.,
    };
    let compact = width < 335. * l.scale;
    let mut cover = el()
        .size(
            if compact { 80. } else { 112. },
            if compact { 45. } else { 63. },
        )
        .clip_rounded(radius)
        .fill(l.secondary.alpha(0.12))
        .center();
    cover = if let Some(image) = image {
        cover.pixels_fit(image, rune::SurfaceFit::Fit)
    } else {
        cover.child(rune::icon(&library::NOTE, 20.).color(l.secondary))
    };
    if let Some(time) = &duration {
        cover = cover.child(
            row()
                .px(5.)
                .py(1.)
                .radius(5.)
                .fill(Color::BLACK.alpha(0.76))
                .child(l.home_label(time, 12., 600., Color::WHITE))
                .pin(None, None, Some(4.), Some(4.)),
        );
    }
    let open = t.external_player.replace("%s", "YouTube");
    let label = if !available {
        title
    } else if external {
        &open
    } else {
        t.play
    };
    let button = row()
        .key(format!("{prefix}-video-{i}"))
        .role("button")
        .label(format!(
            "{label}: {title}, {}, {}",
            video.channel,
            duration.as_deref().unwrap_or_default()
        ))
        .focusable(available)
        .press_on_return()
        .disabled(!available)
        .on_press(move |s: &mut State, tx: &mut Tx| activate(s, tx, false))
        .min_w(0.)
        .grow(1.)
        .center_y()
        .gap(if compact { 8. } else { 12. })
        .py(8.)
        .pl(if l.style == Style::Liquid { 0. } else { 12. })
        .radius(12.)
        .press_fill(l.accent.alpha(0.12))
        .hover_fill(l.primary.alpha(0.06))
        .child(cover)
        .child(
            col()
                .w(0.)
                .min_w(0.)
                .grow(1.)
                .gap(2.)
                .child(
                    l.home_label(
                        title,
                        16.,
                        if l.style == Style::Miuix { 500. } else { 550. },
                        if available { l.primary } else { l.secondary },
                    )
                    .w_full()
                    .wrap_anywhere()
                    .max_lines(2),
                )
                .children((!video.channel.is_empty()).then(|| {
                    l.home_label(&video.channel, 14., 420., l.secondary)
                        .w_full()
                        .truncate()
                })),
        );
    let mut line = row().w_full().center_y().child(button);
    if available && !catalog {
        let track = video.clone();
        line = line.child(
            l.action(el().key(format!("yt-manage-{i}")), &crate::pages::MORE)
                .role("button")
                .label(format!("{} · {title}", t.youtube_manage))
                .focusable(true)
                .tab_always(true)
                .press_on_return()
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    accounts::edits::track(s, tx, track.clone());
                }),
        );
    }
    // Pressing the row already leaves for YouTube when it cannot play here.
    if available && !external {
        line = line.child(
            el().size(44., 44.)
                .center()
                .radius(22.)
                .key(format!("{prefix}-open-{i}"))
                .role("button")
                .focusable(true)
                .press_on_return()
                .label(format!("{open}: {title}"))
                .press_fill(l.accent.alpha(0.14))
                .on_press(move |s: &mut State, tx: &mut Tx| activate(s, tx, true))
                .child(rune::icon(&EXTERNAL, 16.).color(l.secondary)),
        );
    }
    line
}

fn collection_banner(s: &State, l: Layout, t: &Strings, width: f32, top: Option<f32>) -> El {
    let browser = &s.pages.videos;
    let account = s.pages.accounts.get(Service::YouTube);
    let (name, icon) = match browser.feed {
        Some(VideoFeed::Playlist(index)) => (
            account
                .and_then(|a| a.playlists().nth(index))
                .unwrap_or(t.playlist),
            &player::LIST,
        ),
        _ => (t.youtube_likes, &player::HEART_FILLED),
    };
    let white = Color::WHITE;
    let black = Color::BLACK;
    let height = if let Some(top) = top {
        (width * 0.72).clamp(220., 340.) + top
    } else {
        194.
    };
    let radius = match l.style {
        Style::Liquid => 20.,
        Style::Material => 32.,
        Style::Miuix => 16.,
    };
    let mut banner = col()
        .key("yt-banner")
        .w_full()
        .min_h(height)
        .fill(l.accent)
        .clip_rounded(if top.is_some() { 0. } else { radius });
    let layer = || el().absolute(0., 0.).w_full().h_full().inert();
    if let Some(image) = browser.images.iter().flatten().next() {
        banner = banner.child(layer().pixels_fit(&image.pixels, rune::SurfaceFit::Fill));
    }
    let shade = layer().linear_gradient(
        std::f32::consts::PI,
        [
            (0., black.alpha(0.18)),
            (0.26, black.alpha(0.04)),
            (0.66, black.alpha(0.60)),
            (1., black.alpha(0.90)),
        ],
    );
    let mut info = row()
        .center_y()
        .gap(6.)
        .child(rune::icon(icon, 16.).color(white))
        .child(l.home_label("YouTube", 14., 580., white));
    if let Some(page) = &browser.page
        && !page.videos.is_empty()
    {
        let count = if browser.cursors.is_empty() && page.next.is_none() {
            format!(
                "·  {} {}",
                page.videos.len(),
                t.youtube_count[usize::from(page.videos.len() != 1)]
            )
        } else {
            format!("·  {} {}", t.youtube_page, browser.cursors.len() + 1)
        };
        info = info.child(l.home_label(&count, 14., 450., white.alpha(0.88)));
    }
    let mut bar = row().w_full().center_y().gap(12.).padding(20.).child(
        col()
            .w(0.)
            .min_w(0.)
            .grow(1.)
            .gap(4.)
            .child(l.home_label(name, 32., 730., white).w_full().max_lines(2))
            .child(info),
    );
    let play_button = |key: &str, label: &str| {
        el().key(key.to_owned())
            .role("button")
            .label(label.to_owned())
            .focusable(true)
            .press_on_return()
            .size(56., 56.)
            .radius(if l.style == Style::Material { 18. } else { 28. })
            .fill(white)
            .press_fill(white.alpha(0.8))
            .center()
            .child(rune::icon(&crate::controls::PLAYER_PLAY, 34.).color(black))
    };
    banner = banner.child(shade);
    if let Some(VideoFeed::Playlist(index)) = browser.feed {
        if let Some(link) = account.and_then(|a| a.link(index)) {
            let play_list = |embedded| {
                move |s: &mut State, tx: &mut Tx| {
                    if let Some(link) = s
                        .pages
                        .accounts
                        .get(Service::YouTube)
                        .and_then(|a| a.link(index))
                        .map(str::to_owned)
                    {
                        s.pages.videos.link = Some(link.clone());
                        play(s, tx, &link, embedded);
                    }
                }
            };
            if PROVIDER_EMBEDS && Stream::parse(link).is_some() {
                bar = bar
                    .child(play_button("account-play", t.embed_player).on_press(play_list(true)));
            } else if cfg!(youtube_player)
                && let Some(i) = browser
                    .page
                    .as_ref()
                    .and_then(|p| p.videos.iter().position(|v| v.embeddable && v.id.is_some()))
            {
                bar = bar.child(
                    play_button("account-play", t.play)
                        .on_press(move |s: &mut State, tx: &mut Tx| watch(s, tx, i, false)),
                );
            }
            banner = banner.child(
                l.cover_action(
                    "account-external",
                    &EXTERNAL,
                    &t.external_player.replace("%s", "YouTube Music"),
                )
                .on_press(play_list(false))
                .pin(None, Some(top.unwrap_or_default() + 4.), Some(8.), None),
            );
        }
    } else {
        if let Some((i, first)) = browser
            .page
            .as_ref()
            .and_then(|p| p.videos.iter().enumerate().find(|(_, v)| v.id.is_some()))
        {
            bar = bar.child(
                play_button("yt-play", &format!("{}: {}", t.play, first.title))
                    .on_press(move |s: &mut State, tx: &mut Tx| watch(s, tx, i, false)),
            );
        }
    }
    banner
        .child(el().grow(1.).min_h(top.unwrap_or_default() + 52.))
        .child(bar)
}

fn search(browser: &Browser, busy: bool, l: Layout, t: &Strings) -> El {
    let field = rune::text_input(&browser.query, l.search_font())
        .key("yt-query")
        .single_line()
        .label(t.youtube_search)
        .placeholder(t.youtube_search, l.secondary)
        .color(l.primary)
        .on_edit(|s: &mut State| &mut s.pages.videos.query)
        .on_submit(submit);
    row()
        .w_full()
        .center_y()
        .gap(8.)
        .child(l.search_field(field).w(0.).min_w(0.).grow(1.))
        .child(
            el().key("yt-submit")
                .role("button")
                .label(t.search_short)
                .min_h(48.)
                .px(8.)
                .center()
                .focusable(true)
                .press_on_return()
                .disabled(browser.query.text.trim().is_empty() || busy)
                .child(l.home_label(t.search_short, 16., 600., l.accent))
                .on_press(submit),
        )
}

pub(in crate::pages) fn page(
    s: &State,
    l: Layout,
    t: &Strings,
    width: f32,
    top: Option<f32>,
) -> El {
    let browser = &s.pages.videos;
    let busy = matches!(s.pages.playlist_transfer, Transfer::Busy(_));
    let mut body = col().w_full().gap(12.);
    if browser.collection() {
        body = body.child(collection_banner(s, l, t, width, top));
    } else {
        body = body.child(search(browser, busy, l, t));
    }
    let inset = if top.is_some() { 16. } else { 0. };
    let mut list = col().w_full().gap(12.).px(inset);
    if let Some(VideoFeed::Playlist(index)) = browser.feed
        && let Some(account) = s.pages.accounts.get(Service::YouTube)
        && account.owned_youtube_playlist(index).is_some()
    {
        list = list.child(
            entry("yt-rename", t.youtube_rename, l)
                .tab_always(true)
                .press_on_return()
                .disabled(busy)
                .on_press(move |s: &mut State, tx: &mut Tx| accounts::edits::rename(s, tx, index)),
        );
    }
    if let Some(VideoFeed::Playlist(index)) = browser.feed
        && girabrani_library::local_count() > 0
    {
        list = list.child(
            l.library_link(&library::NOTE, t.account_match, None)
                .key("account-match")
                .disabled(busy)
                .role("button")
                .label(t.account_match)
                .focusable(true)
                .press_on_return()
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    s.pages.videos.error = None;
                    accounts::match_local(s, tx, Service::YouTube, index);
                }),
        );
    }
    if !busy
        && matches!(&browser.feed, Some(VideoFeed::Search(term)) if term != browser.query.text.trim())
    {
        return body;
    }
    if s.pages.services.failed {
        list = list.child(note(t.service_failed, l));
    }
    if let Some(message) = s.pages.playlist_transfer.message(t) {
        list = list.child(note(&message, l));
    }
    if busy {
        return body.child(list);
    }
    if let Some(error) = browser.error {
        list = list.child(note(
            match error {
                AccountError::AlreadyAdded => t.youtube_present,
                AccountError::GoogleConfiguration => t.google_unavailable,
                AccountError::Unauthorized => t.account_failed,
                AccountError::Quota => t.youtube_quota,
                AccountError::Limit => t.account_limit,
                AccountError::Unavailable => t.youtube_error,
            },
            l,
        ));
        if browser.page.is_none() {
            list = list.child(
                action("yt-retry", t.youtube_retry, l)
                    .on_press(|s: &mut State, tx: &mut Tx| navigate(s, tx, 0)),
            );
        }
    }
    if let Some(page) = &browser.page {
        if page.videos.is_empty() {
            list = list.child(note(t.empty, l));
        } else {
            let mut rows = l.song_group();
            for (i, v) in page.videos.iter().enumerate() {
                let image = browser
                    .images
                    .get(i)
                    .and_then(Option::as_ref)
                    .map(|c| &c.pixels);
                let line = video_row(i, v, image, l, t, width - inset * 2., false);
                rows = l.append_song(rows, i, line);
            }
            list = list.child(rows);
        }
    }
    if !browser.cursors.is_empty() {
        list = list.child(
            action("yt-prev", t.youtube_previous, l)
                .on_press(|s: &mut State, tx: &mut Tx| navigate(s, tx, -1)),
        );
    }
    if browser.next().is_some() {
        list = list.child(
            action("yt-next", t.youtube_next, l)
                .on_press(|s: &mut State, tx: &mut Tx| navigate(s, tx, 1)),
        );
    } else if browser.page.as_ref().is_some_and(|p| p.next.is_some()) {
        list = list.child(note(t.account_limit, l));
    }
    body.child(list)
}

#[cfg(any(test, feature = "capture"))]
pub(crate) fn preview(s: &mut State) {
    let videos = girabrani_library::ALBUM
        .iter()
        .enumerate()
        .map(|(i, (title, channel))| Video {
            id: Some(format!("fixture{i:04}")),
            title: if i == 1 {
                format!("{title} — Girabrani Sessions (Official Video)")
            } else {
                title.to_string()
            },
            channel: channel.to_string(),
            duration: Some(141 + 23 * i as u64),
            thumbnail: None,
            embeddable: false,
            playlist_item: None,
        })
        .collect();
    s.pages.videos = Browser {
        feed: Some(VideoFeed::Liked),
        page: Some(Arc::new(VideoPage { videos, next: None })),
        images: (0..girabrani_library::ALBUM.len())
            .map(|i| {
                art::welcome_cover(i)
                    .with_rgba(|w, h, rgba| {
                        let height = h.min(w * 9 / 16);
                        let start = ((h - height) / 2 * w * 4) as usize;
                        Pixels::from_rgba(
                            w,
                            height,
                            rgba[start..start + (w * height * 4) as usize].to_vec(),
                        )
                    })
                    .map(art::Sleeve::new)
            })
            .collect(),
        ..Default::default()
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{album_runtime, tap};

    #[cfg(all(youtube_player, any(windows, target_os = "linux")))]
    #[test]
    fn desktop_youtube_keeps_the_local_queue_and_restores_the_results() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = album_runtime(1440., 900., 1.);
            rt.update(move |s, tx| {
                s.style = style;
                s.queue = vec![3, 1, 0];
                s.show(Route::YouTube, tx);
                preview(s);
                let page = Arc::make_mut(s.pages.videos.page.as_mut().unwrap());
                page.videos[0].embeddable = true;
                page.videos[2].embeddable = true;
            });
            rt.frame(0.016);
            tap(&mut rt, "yt-video-0");
            assert!(rt.find("player-youtube").is_some());
            assert!(rt.find("youtube-queue").is_some());
            assert_eq!(rt.state.player.youtube.as_ref().unwrap().next(), Some(2));
            tap(&mut rt, "youtube-queue-2");
            assert_eq!(
                rt.state
                    .player
                    .youtube
                    .as_ref()
                    .unwrap()
                    .current_video()
                    .id
                    .as_deref(),
                Some("fixture0002")
            );
            tap(&mut rt, "lyrics");
            assert!(rt.find("youtube-queue").is_none());
            tap(&mut rt, "queue");
            assert!(rt.find("youtube-queue").is_some());
            tap(&mut rt, "back");
            assert!(!rt.state.youtube_active());
            assert!(rt.find("yt-video-0").is_some());
            assert_eq!(rt.state.queue, [3, 1, 0]);
            assert!(rt.take_url_requests().is_empty());
        }
    }

    #[test]
    fn per_video_external_fallback_preserves_queue_and_back_clears_results() {
        for style in [
            crate::Style::Liquid,
            crate::Style::Material,
            crate::Style::Miuix,
        ] {
            for (w, h) in [(320., 700.), (1280., 820.)] {
                let mut rt = album_runtime(w, h, 1.);
                rt.update(move |s, tx| {
                    s.style = style;
                    s.queue = vec![3, 1, 0];
                    s.show(Route::Account(Service::YouTube), tx);
                    s.show(Route::YouTube, tx);
                    preview(s);
                });
                rt.frame(0.016);
                assert!(rt.take_url_requests().is_empty());
                tap(&mut rt, "yt-video-0");
                assert_eq!(
                    rt.take_url_requests(),
                    ["https://www.youtube.com/watch?v=fixture0000"]
                );
                tap(&mut rt, "yt-video-1");
                assert_eq!(
                    rt.take_url_requests(),
                    ["https://www.youtube.com/watch?v=fixture0001"]
                );
                assert_eq!(rt.state.queue, [3, 1, 0]);
                tap(&mut rt, "page-back");
                assert!(rt.state.pages.videos.page.is_none());
                assert_eq!(
                    rt.state.pages.current(),
                    Some(Route::Account(Service::YouTube))
                );
            }
        }
    }

    #[test]
    fn search_does_not_send_while_typing_and_rejects_cycles() {
        let mut rt = album_runtime(390., 844., 1.);
        rt.update(|s, tx| {
            s.show(Route::YouTube, tx);
            s.pages.videos.query = TextEdit::new("Vela");
        });
        rt.frame(0.016);
        assert!(rt.find("yt-submit").is_some());
        assert!(rt.state.pages.videos.feed.is_none());
        assert!(rt.take_url_requests().is_empty());
        rt.update(|s, _| {
            s.pages.videos.feed = Some(VideoFeed::Search("Vela".into()));
            s.pages.videos.page = Some(Arc::new(VideoPage {
                videos: vec![],
                next: Some("again".into()),
            }));
            s.pages.videos.cursors.push("again".into());
        });
        rt.frame(0.016);
        assert!(rt.find("yt-prev").is_some());
        assert!(rt.find("yt-next").is_none());
    }

    #[test]
    fn missing_video_has_no_play_or_external_action() {
        let mut rt = album_runtime(390., 844., 1.);
        rt.update(|s, tx| {
            s.show(Route::YouTube, tx);
            preview(s);
            Arc::make_mut(s.pages.videos.page.as_mut().unwrap()).videos[0].id = None;
        });
        rt.frame(0.016);
        assert!(rt.find("yt-open-0").is_none());
        tap(&mut rt, "yt-video-0");
        assert!(rt.take_url_requests().is_empty());
        assert!(rt.state.pages.videos.current_link().is_none());
        tap(&mut rt, "yt-play");
        assert_eq!(
            rt.take_url_requests(),
            ["https://www.youtube.com/watch?v=fixture0001"]
        );
    }
}
