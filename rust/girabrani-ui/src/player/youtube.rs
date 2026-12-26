//! A YouTube track uses the player's controls and an inline official video
//! surface. Keep this page separate from the persistent local queue.
use super::{Cx, El, Layout, State, Step, Strings, col, el, rail, row, seek_slider, time};
use crate::{art, controls};
use girabrani_core::{Repeat, Slot, navigate_queue};
use girabrani_platform::services::{
    Video, VideoPage,
    youtube_player::{Player, Progress},
};
use rune::{Color, Tx};
use std::sync::Arc;

pub(crate) struct Session {
    page: Arc<VideoPage>,
    images: Vec<Option<art::Sleeve>>,
    index: usize,
    video: Player,
    pub(super) progress: Progress,
    next_read: f64,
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
            page,
            images,
            index,
            video,
            progress: Progress::default(),
            next_read: 0.,
        })
    }

    pub(crate) fn next(&self) -> Option<usize> {
        neighbor(&self.page, self.index, Step::Next)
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
        let Some(video) = self.page.videos[index].id.as_deref().and_then(Player::new) else {
            return;
        };
        self.video = video;
        self.index = index;
        self.progress = Progress::default();
        self.next_read = 0.;
    }

    fn timeline(&self, s: &State, l: Layout, t: &Strings, width: f32) -> El {
        let total = self.duration();
        let value = s.player.preview.unwrap_or(self.progress.elapsed).min(total);
        let fraction = value as f32 / total.max(1) as f32;
        let slider = seek_slider(t, value, total)
            .key("seek")
            .h(44.)
            .center()
            .disabled(total == 0)
            .child(rail(l, width, fraction, &s.player, 1.));
        let clock = |ms| Layout::player_text(&time(ms / 1000), 14. * l.scale, 500., l.secondary);
        col().w_full().child(slider).child(
            row()
                .w_full()
                .justify_between()
                .child(clock(value))
                .child(clock(total)),
        )
    }

    fn details(&self, s: &State, l: Layout, t: &Strings, width: f32, compact: bool) -> El {
        let track = &self.page.videos[self.index];
        let scale = l.scale;
        let title = Layout::player_text(
            &track.title,
            if compact { 18. } else { 27. } * scale,
            720.,
            l.primary,
        )
        .w_full()
        .max_lines(if compact { 1 } else { 3 });
        let credit = Layout::player_text(&track.channel, 17. * scale, 500., l.secondary)
            .w_full()
            .truncate();
        let info = col().w_full().gap(5.).child(title).child(credit);
        let keys = controls::buttons(s, l, t, controls::Transport::Player(width)).self_center();
        col()
            .w(width)
            .gap(if compact { 4. } else { 20. })
            .child(info)
            .children(self.progress.failed.then(|| {
                Layout::player_text(t.youtube_unavailable, 15. * scale, 500., l.secondary)
            }))
            .child(self.timeline(s, l, t, width))
            .child(keys)
    }

    fn upcoming(&self, l: Layout, t: &Strings, i: usize) -> El {
        let track = &self.page.videos[i];
        let image = self.images.get(i).and_then(Option::as_ref);
        let text = col()
            .grow(1.)
            .min_w(0.)
            .gap(3.)
            .child(Layout::player_text(
                t.queue_sections[2],
                13. * l.scale,
                550.,
                l.secondary,
            ))
            .child(
                Layout::player_text(&track.title, 16. * l.scale, 620., l.primary)
                    .w_full()
                    .truncate(),
            );
        row()
            .w_full()
            .center_y()
            .gap(12.)
            .py(12.)
            .key("youtube-upcoming")
            .role("button")
            .label(format!("{}: {}", t.next, track.title))
            .focusable(true)
            .press_on_return()
            .press_fill(l.primary.alpha(0.08))
            .on_press(|s: &mut State| s.transport_press(Some(Step::Next)))
            .children(image.map(|cover| el().size(66., 50.).clip_rounded(8.).pixels(&cover.pixels)))
            .child(text)
    }

    pub(crate) fn sheet(&self, s: &State, cx: &Cx<State>, l: Layout, t: &Strings) -> El {
        let [top, right, bottom, left] = crate::safe_area(cx);
        let width = cx.window_width() - left - right;
        let height = cx.window_height() - top - bottom - 56.;
        let wide = width >= 760.;
        let compact = height < if wide { 380. } else { 570. };
        let span = (width - if wide { 80. } else { 32. }).min(1240.);
        let gap = if wide {
            (span * 0.05).min(64.)
        } else if compact {
            12.
        } else {
            26.
        };
        let details_width = if wide {
            (span * 0.36).clamp(288., 440.)
        } else {
            span.min(560.)
        };
        let video_width = if wide {
            span - gap - details_width
        } else {
            details_width
        };
        let video_height = (video_width * 9. / 16.)
            .min(if wide { height - 24. } else { height - 300. })
            .max(200.);
        let video = el()
            .key("youtube-artwork")
            .size(video_width, video_height)
            .fill(Color::BLACK)
            .native_view(self.video.view());
        let mut details = self.details(s, l, t, details_width, compact);
        if wide
            && height > 480.
            && let Some(i) = self.next()
        {
            details = details
                .child(el().w_full().h(1.).fill(l.primary.alpha(0.12)))
                .child(self.upcoming(l, t, i));
        }
        let content = if wide {
            row().center_y()
        } else {
            col().center()
        };
        let content = content.gap(gap).child(video).child(details);
        let header = row()
            .w_full()
            .h(56.)
            .center_y()
            .px(16.)
            .child(l.back_button(t).on_press(close))
            .child(el().grow(1.).center().child(Layout::player_text(
                "YouTube Music",
                16. * l.scale,
                640.,
                l.primary,
            )))
            .child(el().w(44.));
        let tint = self
            .images
            .get(self.index)
            .and_then(Option::as_ref)
            .map(|cover| Color::srgb(cover.palette.vinyl_colors()[0]))
            .unwrap_or(l.accent);
        let backdrop = l.background.mix(tint, if l.dark { 0.26 } else { 0.14 });
        col()
            .key("player-youtube")
            .w_full()
            .h_full()
            .pt(top)
            .pb(bottom)
            .pl(left)
            .pr(right)
            .gradient(backdrop, l.background)
            .child(header)
            .child(
                col()
                    .w_full()
                    .grow(1.)
                    .min_h(0.)
                    .scroll(rune::ScrollSpec {
                        stick_bottom: false,
                    })
                    .child(col().w_full().min_h(height).center().child(content)),
            )
            .on_escape(close)
            .on_back_gesture(|s: &mut State, event, tx| {
                if event == rune::BackGestureEvent::Committed {
                    close(s, tx);
                }
                true
            })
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
    if now < session.next_read {
        tx.wake_at(session.next_read);
        return false;
    }
    session.next_read = now + 0.25;
    tx.wake_at(session.next_read);
    let Some(progress) = session.video.progress() else {
        return false;
    };
    let changed = progress != session.progress;
    session.progress = progress;
    changed
}

#[test]
fn skips_unavailable_and_external_only_videos_in_both_directions() {
    let track = |id: Option<&str>, embeddable| Video {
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
