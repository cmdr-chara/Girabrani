use super::{
    Cx, El, Layout, Session, State, Strings, Tx, close, col, el, playable, row, streaming, time,
};
use crate::player::{LYRICS, actions::QUEUE};
use rune::{Icon, ScrollSpec, icon};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Panel {
    Player,
    Lyrics,
    Queue,
}

pub(super) fn back(s: &mut State, tx: &mut Tx) {
    if let Some(session) = &mut s.player.youtube {
        if session.menu_open {
            session.menu_open = false;
            tx.focus("youtube-more", tx.focus_visible());
            return;
        }
        if session.panel != Panel::Player {
            session.panel = Panel::Player;
            return;
        }
    }
    close(s, tx);
}

impl Session {
    pub(super) fn header(
        &self,
        s: &State,
        l: Layout,
        t: &Strings,
        width: f32,
        margin: f32,
        short: bool,
    ) -> El {
        let wide = width >= 760.;
        let full = width >= 560. * l.scale;
        let button = |panel: Panel, key: &str, name: &str, symbol: &'static Icon| {
            let selected = self.panel == panel
                || (wide && self.panel == Panel::Player && panel == Panel::Queue);
            let ink = if selected { l.primary } else { l.secondary };
            row()
                .key(key)
                .role("button")
                .label(name)
                .checked(selected)
                .focusable(true)
                .tab_always(true)
                .press_on_return()
                .min_w(44.)
                .h(44.)
                .center()
                .gap(8.)
                .px(if full { 16. } else { 0. })
                .radius(22.)
                .fill(l.primary.alpha(if selected { 0.15 } else { 0. }))
                .hover_fill(l.primary.alpha(0.09))
                .press_fill(l.accent.alpha(0.2))
                .child(icon(symbol, 20.).color(ink))
                .children(full.then(|| l.home_label(name, 15., 600., ink)))
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    if let Some(session) = &mut s.player.youtube {
                        session.menu_open = false;
                        session.panel = if selected || (wide && panel == Panel::Queue) {
                            Panel::Player
                        } else {
                            panel
                        };
                        tx.scroll_to_instant("youtube-body", 0., 0.);
                    }
                })
        };
        let notes = if self.panel == Panel::Lyrics {
            crate::lyrics::notes_toggle(s, l, t)
        } else {
            None
        };
        let tabs = row()
            .padding(3.)
            .center_y()
            .radius(26.)
            .fill(l.primary.alpha(0.065))
            .child(button(Panel::Lyrics, "lyrics", t.lyrics, &LYRICS))
            .children(notes)
            .child(button(Panel::Queue, "queue", t.queue, &QUEUE));
        let more = l
            .action(el().key("youtube-more"), &crate::pages::MORE)
            .role("button")
            .label(t.more)
            .focusable(true)
            .tab_always(true)
            .press_on_return()
            .checked(self.menu_open)
            .on_press(|s: &mut State, tx: &mut Tx| {
                if let Some(session) = &mut s.player.youtube {
                    session.menu_open ^= true;
                    if session.menu_open {
                        tx.scroll_to_instant("youtube-body", 0., 0.);
                        tx.focus("youtube-lyrics-file", tx.focus_visible());
                    }
                }
            });
        row()
            .w_full()
            .h(if short { 56. } else { 72. })
            .center_y()
            .px(margin)
            .gap(if full { 16. } else { 8. })
            .child(
                l.back_button(t)
                    .tab_always(true)
                    .press_on_return()
                    .on_press(back),
            )
            .child(
                el().min_w(0.)
                    .grow(1.)
                    .children((short || width >= 380. * l.scale).then(|| {
                        let title = if short {
                            self.current_video().display_title()
                        } else {
                            "YouTube Music"
                        };
                        l.video_title(title, if short { 15. } else { 17. }, 650.)
                            .w_full()
                            .truncate()
                    })),
            )
            .child(tabs)
            .child(more)
    }

    pub(super) fn panel_view(
        &self,
        s: &State,
        l: Layout,
        t: &Strings,
        width: f32,
        height: f32,
        effects: bool,
    ) -> El {
        if self.panel == Panel::Lyrics {
            let mut layout = l;
            layout.scale *= if width >= 440. { 0.86 } else { 0.72 };
            let position = s.player.preview.unwrap_or(self.progress.elapsed);
            if height < 148.
                && self
                    .lyrics()
                    .1
                    .first()
                    .is_some_and(|line| line.start_ms.is_some())
            {
                layout.scale = 0.48 * l.scale * s.settings.lyric_scale();
                layout.center_lyrics = true;
                return crate::lyrics::single(
                    s,
                    layout,
                    [width, height],
                    position.saturating_add_signed(-s.settings.offset_ms),
                    effects,
                );
            }
            return crate::lyrics::verses(s, layout, t, width, height, position, effects);
        }
        self.queue(l, t, width, height)
    }

    fn queue(&self, l: Layout, t: &Strings, width: f32, height: f32) -> El {
        let mut list = col()
            .key("youtube-queue")
            .size(width, height)
            .gap(4.)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .scroll_edge_fade(if height < 148. { 0. } else { 14. });
        for (i, video) in self
            .page
            .videos
            .iter()
            .enumerate()
            .filter(|(_, v)| playable(v))
        {
            let current = i == self.index;
            let image = self.images.get(i).and_then(Option::as_ref);
            let labels = col()
                .min_w(0.)
                .grow(1.)
                .gap(4.)
                .child(
                    l.video_title(
                        video.display_title(),
                        16.,
                        if current { 700. } else { 580. },
                    )
                    .w_full()
                    .truncate(),
                )
                .child(
                    l.home_label(video.display_channel(), 14., 480., l.secondary)
                        .w_full()
                        .truncate(),
                );
            let mut thumb = el()
                .size(72., 48.)
                .clip_rounded(8.)
                .fill(l.primary.alpha(0.08));
            if let Some(cover) = image {
                thumb = thumb.pixels(&cover.pixels);
            }
            if current {
                let symbol = if self.progress.playing {
                    &crate::controls::PLAYER_PAUSE
                } else {
                    &crate::controls::PLAYER_PLAY
                };
                thumb = thumb.child(
                    el().w_full()
                        .h_full()
                        .center()
                        .fill(rune::Color::BLACK.alpha(0.44))
                        .child(icon(symbol, 19.).color(rune::Color::WHITE)),
                );
            }
            let item = row()
                .key(format!("youtube-queue-{i}"))
                .role("button")
                .label(format!("{}, {}", video.title, video.channel))
                .a11y_selected(current)
                .focusable(true)
                .tab_always(true)
                .press_on_return()
                .center_y()
                .w_full()
                .min_h(height.clamp(48., 72.))
                .padding(if height < 148. { 4. } else { 12. })
                .gap(12.)
                .radius(if l.style == crate::Style::Material {
                    22.
                } else {
                    14.
                })
                .fill(l.primary.alpha(if current { 0.13 } else { 0. }))
                .hover_fill(l.primary.alpha(0.08))
                .press_fill(l.accent.alpha(0.19))
                .child(thumb)
                .child(labels)
                .children(
                    video
                        .duration
                        .filter(|_| width > 350. * l.scale)
                        .map(|sec| {
                            l.home_label(
                                &time(sec.min(u32::MAX.into()) as u32),
                                13.,
                                530.,
                                l.secondary,
                            )
                        }),
                )
                .on_press(move |s: &mut State| {
                    if let Some(session) = &mut s.player.youtube {
                        s.player.preview = None;
                        if current {
                            session.press(None)
                        } else {
                            session.select(i)
                        }
                    }
                });
            list = list.child(item);
        }
        let current = format!("youtube-queue-{}", self.index);
        list.child(
            el().key(format!("focus-{current}"))
                .absolute(0., 0.)
                .size(0., 0.)
                .on_mount_any(move |tx| {
                    tx.scroll_center_in_instant("youtube-queue", current.clone())
                }),
        )
        .label(t.queue)
    }

    pub(super) fn actions(
        &self,
        s: &State,
        cx: &Cx<State>,
        l: Layout,
        t: &Strings,
        width: f32,
        panel_width: f32,
    ) -> El {
        let id = self.current_video().id.as_deref().expect("validated video");
        let link = format!("https://music.youtube.com/watch?v={id}");
        let copy = link.clone();
        let open = t.external_player.replace("%s", "YouTube Music");
        let title = t.open_lyrics;
        let connected = crate::pages::youtube_edits::connected(s);
        let grid = connected && width < 760.;
        let item = |key: &str, name: &str, symbol: &'static Icon| {
            let button = if grid {
                col()
                    .w((panel_width - 12.) / 2.)
                    .min_h(66.)
                    .gap(4.)
                    .center()
            } else {
                row().w_full().min_h(48.).px(12.).gap(12.).center_y()
            };
            let label = if grid {
                l.home_label(name, 14., 560., l.primary)
                    .w_full()
                    .align(rune::Align::Center)
            } else {
                l.home_label(name, 15., 560., l.primary).grow(1.).min_w(0.)
            };
            button
                .key(key)
                .radius(10.)
                .role("button")
                .label(name)
                .focusable(true)
                .tab_always(true)
                .press_on_return()
                .hover_fill(l.primary.alpha(0.09))
                .press_fill(l.primary.alpha(0.16))
                .child(icon(symbol, 19.).color(l.secondary))
                .child(label.max_lines(2))
        };
        let menu = if grid {
            row().flex_wrap().w(panel_width)
        } else {
            col().w((288. * l.scale).min(panel_width))
        };
        let menu = menu
            .key("youtube-actions")
            .padding(6.)
            .child(
                item("youtube-lyrics-file", title, &crate::pages::FOLDER).on_press(
                    move |s: &mut State, tx: &mut Tx| {
                        if let Some(session) = &mut s.player.youtube {
                            session.menu_open = false;
                            session.panel = Panel::Lyrics;
                            streaming::open(s, tx, title);
                        }
                    },
                ),
            )
            .children(connected.then(|| {
                item(
                    "youtube-manage",
                    t.youtube_manage,
                    &crate::player::HEART_FILLED,
                )
                .on_press(|s: &mut State, tx: &mut Tx| {
                    if let Some(session) = &s.player.youtube {
                        let video = session.current_video().clone();
                        close(s, tx);
                        crate::pages::youtube_edits::track(s, tx, video);
                    }
                })
            }))
            .child(
                item("youtube-copy", t.youtube_copy, &crate::pages::COPY).on_press(
                    move |s: &mut State, tx: &mut Tx| {
                        tx.copy(copy.clone());
                        back(s, tx);
                    },
                ),
            )
            .child(
                item("youtube-external", &open, &crate::pages::EXTERNAL).on_press(
                    move |s: &mut State, tx: &mut Tx| {
                        if let Some(session) = &mut s.player.youtube {
                            session.menu_open = false;
                            session.video.play(false);
                        }
                        let _ = tx.open_url_redacted_then(&link, |_: &mut State, _, _| {});
                    },
                ),
            );
        let dock = crate::navigation::DockLayout::new(cx, l, width, &s.settings);
        let menu = dock.menu_surface(menu, l.tokens().group_radius).shadow(
            8.,
            28.,
            rune::Color::BLACK.alpha(0.22),
        );
        if width < 760. {
            return menu.self_center();
        }
        el().key("youtube-menu-layer")
            .absolute(0., 0.)
            .w_full()
            .h_full()
            .role("dialog")
            .label(t.more)
            .focus_return("youtube-more")
            .on_background_press(|s: &mut State| {
                if let Some(session) = &mut s.player.youtube {
                    session.menu_open = false;
                }
            })
            .child(
                menu.anchored_fit("youtube-more", rune::Side::Bottom, rune::Align::End, 8.)
                    .anchored_margin(16.),
            )
    }
}
