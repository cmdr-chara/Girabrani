//! A YouTube track uses the player's controls and an inline official video
//! surface. Keep this page separate from the persistent local queue.
use super::{Cx, El, Layout, State, Step, Strings, col, el, rail, row, seek_slider, time};
use crate::lyrics::streaming::{self, Song};
use crate::{art, controls};
use girabrani_core::{Repeat, Slot, navigate_queue};
use girabrani_platform::services::{
    Video, VideoPage,
    youtube_player::{Player, Progress},
};
use rune::{Color, Tx};
use std::sync::Arc;

mod menus;
use menus::Panel;

pub(crate) struct Session {
    page: Arc<VideoPage>,
    images: Vec<Option<art::Sleeve>>,
    index: usize,
    video: Player,
    pub(super) progress: Progress,
    next_read: f64,
    pub(crate) resume_at: u32,
    panel: Panel,
    menu_open: bool,
    pub(crate) songs: Vec<Song>,
}

fn playable(video: &Video) -> bool {
    video.embeddable && video.id.is_some()
}

fn neighbor(page: &VideoPage, current: usize, step: Step) -> Option<usize> {
    navigate_queue(
        page.videos.len(),
        Some(current),
        Repeat::Off,
        step,
        |index| Slot {
            available: playable(&page.videos[index]),
            temporary: false,
        },
    )
}

impl Session {
    pub(crate) fn new(
        page: Arc<VideoPage>,
        index: usize,
        images: Vec<Option<art::Sleeve>>,
    ) -> Option<Self> {
        let track = page.videos.get(index).filter(|v| playable(v))?;
        let video = Player::new(track.id.as_deref()?)?;
        Some(Self {
            songs: page.videos.iter().map(|_| Song::default()).collect(),
            panel: Panel::Player,
            menu_open: false,
            page,
            images,
            index,
            video,
            progress: Progress::default(),
            next_read: 0.,
            resume_at: 0,
        })
    }

    pub(crate) fn next(&self) -> Option<usize> {
        neighbor(&self.page, self.index, Step::Next)
    }

    pub(crate) fn current_video(&self) -> &Video {
        &self.page.videos[self.index]
    }

    pub(crate) fn current_lyrics(&mut self) -> &mut Song {
        &mut self.songs[self.index]
    }

    pub(crate) fn lyrics(
        &self,
    ) -> (
        &crate::lyrics::TrackLyrics,
        &[girabrani_lyrics::Line],
        usize,
    ) {
        let (track, lines) = self.songs[self.index].lyrics();
        (track, lines, self.index)
    }

    fn duration(&self) -> u32 {
        if self.progress.duration > 0 {
            self.progress.duration
        } else {
            self.page.videos[self.index]
                .duration
                .unwrap_or_default()
                .saturating_mul(1000)
                .min(u32::MAX.into()) as u32
        }
    }

    pub(crate) fn seek(&self, ms: u32) {
        if self.duration() > 0 {
            self.video.seek(ms.min(self.duration()));
        }
    }

    pub(super) fn press(&mut self, step: Option<Step>) {
        let Some(step) = step else {
            self.video.play(!self.progress.playing);
            return;
        };
        let Some(index) = neighbor(&self.page, self.index, step) else {
            if step == Step::Previous {
                self.seek(0);
            }
            return;
        };
        self.select(index);
    }

    fn select(&mut self, index: usize) {
        let Some(video) = self
            .page
            .videos
            .get(index)
            .filter(|v| playable(v))
            .and_then(|v| v.id.as_deref())
            .and_then(Player::new)
        else {
            return;
        };
        self.video = video;
        self.index = index;
        self.progress = Progress::default();
        self.next_read = 0.;
        self.resume_at = 0;
    }

    fn timeline(&self, s: &State, l: Layout, t: &Strings, width: f32, short: bool) -> El {
        let total = self.duration();
        let value = s.player.preview.unwrap_or(self.progress.elapsed).min(total);
        let fraction = value as f32 / total.max(1) as f32;
        let rail_width = if short { (width - 112.).max(1.) } else { width };
        let slider = seek_slider("seek", t, value, total)
            .tab_always(true)
            .h(44.)
            .center()
            .disabled(total == 0)
            .child(rail(
                l,
                rail_width,
                fraction,
                &s.player,
                if short { 0. } else { 1. },
            ));
        let clock = |ms| Layout::player_text(&time(ms / 1000), 14. * l.scale, 500., l.secondary);
        if short {
            return row()
                .w(width)
                .center_y()
                .justify_between()
                .child(clock(value).w(48.).truncate())
                .child(slider.w(rail_width))
                .child(row().w(48.).justify_end().child(clock(total).truncate()));
        }
        col().w_full().child(slider).child(
            row()
                .w_full()
                .justify_between()
                .child(clock(value))
                .child(clock(total)),
        )
    }

    pub(crate) fn artwork(&self) -> Option<&art::Sleeve> {
        self.images.get(self.index).and_then(Option::as_ref)
    }

    pub(crate) fn palette(&self, mut l: Layout) -> Layout {
        let palette = self
            .artwork()
            .map(|image| image.palette)
            .unwrap_or_else(|| girabrani_themes::Artwork::from_rgba(&[]));
        let colors = l.style.player_colors(palette, l.dark);
        l.background = Color::srgb(colors.base);
        l.primary = Color::srgb(colors.primary);
        l.secondary = Color::srgb(colors.secondary);
        l.accent = Color::srgb(colors.accent);
        if l.style == crate::Style::Liquid {
            l.dark = true;
            l.background = l.background.mix(Color::srgb(0x08090e), 0.72);
            l.primary = Color::WHITE;
            l.secondary = Color::WHITE.alpha(0.73);
            l.accent = Color::srgb(palette.vinyl_colors()[1]).mix(Color::WHITE, 0.76);
        }
        l
    }

    fn backdrop(&self, l: Layout, width: f32, height: f32, solid: bool) -> El {
        let base = col()
            .key("player-youtube")
            .w_full()
            .h_full()
            .fill(l.background);
        let Some(cover) = self.artwork().filter(|_| !solid) else {
            return base;
        };
        if l.style != crate::Style::Liquid {
            return l.player_glow(base, cover.palette, width, height);
        }
        let [vivid, highlight, _] = cover.palette.vinyl_colors().map(Color::srgb);
        let wash = |origin, tint: Color, strength| {
            el().absolute(0., 0.)
                .w_full()
                .h_full()
                .radial_gradient(
                    origin,
                    [width * 0.8, height * 0.96],
                    [(0., tint.alpha(strength)), (1., tint.alpha(0.))],
                )
                .inert()
        };
        base.child(wash([0.18, 0.35], vivid, 0.38))
            .child(wash([0.95, 0.96], highlight, 0.18))
    }

    fn details(&self, s: &State, l: Layout, t: &Strings, width: f32, compact: bool) -> El {
        let track = self.current_video();
        let scale = l.scale;
        let title = l
            .video_title(track.display_title(), if compact { 19. } else { 25. }, 710.)
            .w_full()
            .max_lines(if compact { 1 } else { 2 });
        let credit = Layout::player_text(track.display_channel(), 16. * scale, 500., l.secondary)
            .w_full()
            .truncate();
        let info = col().w_full().gap(4.).child(title).child(credit);
        let keys = controls::buttons(s, l, t, controls::Transport::Player(width)).self_center();
        col()
            .w(width)
            .gap(if compact { 4. } else { 8. })
            .child(info)
            .children(self.progress.failed.then(|| {
                Layout::player_text(t.youtube_unavailable, 15. * scale, 500., l.secondary)
            }))
            .child(self.timeline(s, l, t, width, false))
            .child(keys)
    }

    #[cfg(any(windows, target_os = "linux"))]
    fn desktop_video(&self, video: El, l: Layout, t: &Strings, width: f32) -> El {
        let index = self.index;
        if self.progress.failed {
            let open = t.external_player.replace("%s", "YouTube Music");
            return video.center().child(
                l.primary_action("youtube-fallback", &crate::pages::EXTERNAL, &open)
                    .w((width - 32.).min(320.))
                    .on_press(menus::external),
            );
        }
        #[cfg(target_os = "linux")]
        if self.video.detached() {
            let cover = if let Some(image) = self.artwork() {
                video.pixels_fit(&image.pixels, rune::SurfaceFit::Fit)
            } else {
                video.fill(l.primary.alpha(0.06))
            };
            return cover.center().child(
                l.primary_action(
                    "youtube-present",
                    &crate::pages::EXTERNAL,
                    t.youtube_present_video,
                )
                .w((width - 32.).min(300.))
                .on_press(|s: &mut State| {
                    if let Some(session) = &s.player.youtube {
                        session.video.present();
                    }
                }),
            );
        }
        video
            .key(format!("youtube-artwork-{index}"))
            .native_view(self.video.view())
            .on_drawn_layout_tx(move |s: &mut State, rect, tx| {
                if let Some(session) = &s.player.youtube
                    && session.index == index
                {
                    session.video.place(rect, tx.scale());
                }
                tx.live_only();
            })
    }

    pub(crate) fn sheet(&self, s: &State, cx: &Cx<State>, l: Layout, t: &Strings) -> El {
        let [top, right, bottom, left] = crate::safe_area(cx);
        let width = cx.window_width() - left - right;
        let wide = width >= 760.;
        let available = cx.window_height() - top - bottom;
        let short = available < if wide { 512. } else { 668. };
        let height = available - if short { 56. } else { 72. };
        let margin = if wide {
            (width * 0.04).clamp(32., 72.)
        } else {
            16.
        };
        let span = (width - 2. * margin).min(1520.);
        let gap = if wide {
            (span * 0.06).clamp(36., 88.)
        } else if short {
            0.
        } else {
            16.
        };
        let panel_width = if wide {
            ((span - gap) * 0.43).clamp(296., 620.)
        } else {
            span.min(560.)
        };
        let video_width = if wide {
            span - gap - panel_width
        } else {
            panel_width
        };
        let compact = height < 560. || !wide;
        let reserved = if short {
            if wide { 104. } else { 220. }
        } else if wide {
            260.
        } else {
            424.
        };
        let video_height = (video_width * 9. / 16.).min(height - reserved).max(200.);
        let radius = match l.style {
            crate::Style::Material => 24.,
            crate::Style::Miuix => 12.,
            crate::Style::Liquid => 16.,
        };
        let video = el()
            .key("youtube-artwork")
            .size(video_width, video_height)
            .clip_rounded(radius)
            .fill(Color::BLACK)
            .shadow(
                8.,
                24.,
                Color::BLACK.alpha(if l.dark { 0.26 } else { 0.12 }),
            );
        #[cfg(target_vendor = "apple")]
        let video = video.native_view(self.video.view());
        #[cfg(any(windows, target_os = "linux"))]
        let video = self.desktop_video(video, l, t, video_width);
        #[cfg(target_os = "android")]
        let video = {
            // Rune's Android canvas has no NativeView host. Position the
            // WebView at the drawn rect, clipping it below the sheet header.
            let header = top + if short { 56. } else { 72. };
            let end = cx.window_height() - bottom;
            let index = self.index;
            video
                .key(format!("youtube-artwork-{index}"))
                .transition(rune::Transition::none())
                .on_drawn_layout_tx(move |s: &mut State, rect, tx| {
                    if let Some(session) = &s.player.youtube
                        && session.index == index
                    {
                        session.video.place(rect, radius, header, end, tx.scale());
                    }
                    tx.live_only();
                })
        };
        let mut player = col()
            .w(video_width)
            .center()
            .gap(if short {
                0.
            } else if compact {
                12.
            } else {
                24.
            })
            .child(video);
        // A native video sits above Rune overlays. Use the space below it for
        // actions on narrow windows so the menu never obscures the video.
        let inline_menu = self.menu_open && !wide;
        if inline_menu {
            player = player
                .gap(8.)
                .child(self.actions(s, cx, l, t, width, panel_width));
        } else if short {
            player = player
                .child(self.timeline(s, l, t, video_width, true))
                .child(controls::buttons(s, l, t, controls::Transport::Desktop));
        } else {
            player = player.child(self.details(s, l, t, video_width, compact));
        }
        let panes = if wide {
            row().center_y()
        } else {
            col().center()
        };
        let mut content = panes.gap(gap).child(player);
        if !inline_menu && (wide || self.panel != Panel::Player) {
            let panel_height = if wide {
                (height - 64.).max(220.)
            } else if short {
                (height - video_height - 92.).max(48.)
            } else {
                (height - video_height - 248.).max(176.)
            };
            content = content.child(self.panel_view(
                s,
                l,
                t,
                panel_width,
                panel_height,
                s.lyric_effects(cx),
            ));
        }
        let solid =
            cx.system_increased_contrast() || cx.system_reduced_transparency() || s.settings.opaque;
        let mut page = self
            .backdrop(l, width, cx.window_height(), solid)
            .pt(top)
            .pb(bottom)
            .pl(left)
            .pr(right)
            .child(self.header(s, l, t, width, (width - span) * 0.5, short))
            .child(
                col()
                    .key("youtube-body")
                    .w_full()
                    .grow(1.)
                    .min_h(0.)
                    .scroll(rune::ScrollSpec {
                        stick_bottom: false,
                    })
                    .child(
                        col()
                            .w_full()
                            .min_h(height)
                            .center()
                            .py(if short { 0. } else { 12. })
                            .child(content),
                    ),
            )
            .on_escape(menus::back)
            .on_back_gesture(|s: &mut State, event, tx| {
                if event == rune::BackGestureEvent::Committed {
                    menus::back(s, tx);
                }
                true
            });
        if self.menu_open && wide {
            page = page.child(self.actions(s, cx, l, t, width, panel_width));
        }
        page
    }
}

fn close(s: &mut State, tx: &mut Tx) {
    s.player.youtube = None;
    s.player.preview = None;
    tx.blur();
}

pub(crate) fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    let Some(session) = &mut s.player.youtube else {
        return false;
    };
    if s.status.active() {
        close(s, tx);
        return true;
    }
    if session.panel == Panel::Lyrics
        && s.settings.online_lyrics
        && !s.settings.private_session
        && session.songs[session.index].needs_search()
        && s.handle.is_some()
    {
        streaming::search(s);
        tx.wake_at(now);
        return true;
    }
    if now < session.next_read {
        tx.wake_at(session.next_read);
        return false;
    }
    session.next_read = now + 0.25;
    tx.wake_at(session.next_read);
    #[cfg(target_os = "linux")]
    let detached = session.video.detached();
    let Some(progress) = session.video.progress() else {
        #[cfg(not(target_vendor = "apple"))]
        {
            close(s, tx);
            return true;
        }
        #[cfg(target_vendor = "apple")]
        return false;
    };
    let changed = progress != session.progress;
    #[cfg(target_os = "linux")]
    let changed = changed || detached != session.video.detached();
    // Shared links have no catalog metadata. Use the official player's
    // title for the queue, the player, and subsequent resume actions.
    #[cfg(not(target_vendor = "apple"))]
    let changed = if progress.duration > 0
        && session.current_video().id.as_ref() == Some(&session.current_video().title)
        && let Some((title, channel)) = session.video.metadata()
        && !title.is_empty()
        && title != session.current_video().title
    {
        let track = &mut Arc::make_mut(&mut session.page).videos[session.index];
        track.title = title;
        if !channel.is_empty() {
            track.channel = channel;
        }
        true
    } else {
        changed
    };
    session.progress = progress;
    if let Some(backward) = progress.tab_backward {
        let target = if backward {
            "youtube-more"
        } else if session.duration() > 0 {
            "seek"
        } else {
            "lyrics"
        };
        tx.focus(target, true);
    }
    if progress.playing && progress.duration > 0 && session.resume_at > 0 {
        let position = std::mem::take(&mut session.resume_at);
        session.seek(position);
    } else if !s.settings.private_session && !progress.failed && progress.elapsed > 0 {
        s.pages
            .youtube_home
            .remember(&session.page, session.index, &session.images, progress);
    }
    changed
}

#[test]
fn skips_unavailable_and_external_only_videos_in_both_directions() {
    let track = |id: Option<&str>, embeddable| Video {
        playlist_item: None,
        id: id.map(str::to_owned),
        title: String::new(),
        channel: String::new(),
        duration: None,
        thumbnail: None,
        embeddable,
    };
    let page = VideoPage {
        videos: vec![
            track(Some("fixture0000"), true),
            track(None, false),
            track(Some("fixture0002"), false),
            track(Some("fixture0003"), true),
        ],
        next: Some("more".into()),
    };
    assert_eq!(neighbor(&page, 0, Step::Next), Some(3));
    assert_eq!(neighbor(&page, 3, Step::Previous), Some(0));
    assert_eq!(neighbor(&page, 0, Step::Previous), None);
    assert_eq!(neighbor(&page, 3, Step::Next), None);
}
