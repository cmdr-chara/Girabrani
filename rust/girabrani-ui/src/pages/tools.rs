use super::*;
use crate::knob::Press;
use crate::settings::toggle;
use std::sync::OnceLock;

const CATALOG: &str = include_str!("../../autoeq/catalog.tsv");
const NOTICE: &str = include_str!("../../autoeq/autoeq-NOTICE.txt");
/// The dictionary behind the pronunciation of Japanese lyrics.
const DICTIONARY_NOTICE: &str = include_str!("../../../../licenses/ipadic-NOTICE.txt");
const LICENSE: &str = include_str!("../../autoeq/autoeq-MIT.txt");

fn catalog() -> &'static Vec<(&'static str, &'static str, &'static str)> {
    static MODELS: OnceLock<Vec<(&str, &str, &str)>> = OnceLock::new();
    MODELS.get_or_init(|| {
        CATALOG
            .lines()
            .filter_map(|line| {
                let mut fields = line.split('\t');
                Some((fields.next()?, fields.next()?, fields.next()?))
            })
            .collect()
    })
}

fn matching_models(query: &str) -> Vec<usize> {
    // Keep the original indices for profile navigation and downloads.
    static SEARCH: OnceLock<Vec<(String, String)>> = OnceLock::new();
    let index = SEARCH.get_or_init(|| {
        catalog()
            .iter()
            .map(|(name, source, _)| (name.to_lowercase(), source.to_lowercase()))
            .collect()
    });
    let query = query.to_lowercase();
    index
        .iter()
        .enumerate()
        .filter(|(_, (name, source))| name.contains(&query) || source.contains(&query))
        .map(|(i, _)| i)
        .collect()
}

fn autoeq(s: &State, l: Layout, t: &Strings) -> El {
    let query = s.pages.model.text.trim();
    let input = rune::text_input(&s.pages.model, l.search_font())
        .key("model")
        .label(t.search_short)
        .single_line()
        .color(l.primary)
        .placeholder(t.search_short, l.secondary)
        .on_edit(|s: &mut State| {
            s.pages.model_matches.take();
            &mut s.pages.model
        });
    let mut body = col()
        .w_full()
        .gap(10.)
        .child(l.search_field(input).key("model-field").w_full());
    let models = catalog();
    let matches =
        (!query.is_empty()).then(|| s.pages.model_matches.get_or_init(|| matching_models(query)));
    let count = matches.map_or(models.len(), Vec::len);
    if count == 0 {
        return body.child(note(t.empty, l));
    }
    let entries = (0..count.min(s.pages.limit))
        .map(|row| {
            let i = matches.map_or(row, |ids| ids[row]);
            let (name, source, _) = models[i];
            Route::Profile(i).named(&format!("model-{i}"), &format!("{name} · {source}"), l)
        })
        .collect();
    body = body
        .child(section(&format!("AutoEQ · {count}"), l).key("model-count"))
        .child(l.settings_group(entries, 16.).key("model-results"));
    if count > s.pages.limit {
        body = body.child(
            action("more-models", t.browse, l).on_press(|s: &mut State| s.pages.limit += 30),
        );
    }
    body
}

pub(crate) fn adjust(
    l: Layout,
    t: &Strings,
    key: &str,
    value: &str,
    update: impl Fn(&mut State, i32) + Copy + 'static,
) -> El {
    let (name, amount) = value.rsplit_once(" · ").unwrap_or((value, ""));
    let amount = l
        .preference_label(amount, 15., 600., l.primary)
        .min_w(58. * l.scale)
        .align(rune::Align::Center);
    let label = l
        .preference_label(name, l.row_font(16.), 470., l.primary)
        .min_w(144. * l.scale.min(1.5));
    adjustment_row(l, t, key, value, label, amount, update)
}

pub(crate) fn adjustment_row(
    l: Layout,
    t: &Strings,
    key: &str,
    value: &str,
    label: El,
    amount: El,
    update: impl Fn(&mut State, i32) + Copy + 'static,
) -> El {
    let button = |name: &str, delta: i32| {
        el().key(format!("{key}-{delta}"))
            .size(44., 44.)
            .radius(22.)
            .role("button")
            .label(format!("{name} {value}"))
            .focusable(true)
            .press_on_return()
            .center()
            .fill(l.primary.alpha(0.07))
            .hover_fill(l.primary.alpha(0.12))
            .press_fill(l.accent.alpha(0.26))
            .pressed(l, 0.94)
            .press_scale_snap_reduced_motion(true)
            .on_press(move |s: &mut State| {
                update(s, delta);
                s.save_settings();
            })
            .child(crate::label(
                if delta < 0 { "−" } else { "+" },
                21.,
                520.,
                l.primary,
            ))
    };
    let controls = row()
        .center_y()
        .gap(6.)
        .child(button(t.speed_down, -1))
        .child(amount)
        .child(button(t.speed_up, 1));
    row()
        .w_full()
        .flex_wrap()
        .justify_end()
        .min_h(l.row_height())
        .center_y()
        .gap(6.)
        .py(if l.dense { 2. } else { 6. })
        .pl(16.)
        .pr(10.)
        .child(label.grow(1.))
        .child(controls)
}

pub(crate) fn effects(s: &State, l: Layout, t: &Strings) -> [(&'static str, El); 5] {
    let p = &s.settings;
    [
        (
            t.preamp,
            adjust(
                l,
                t,
                "preamp",
                &format!("{} · {:+} dB", t.preamp, p.preamp),
                |s, d| {
                    s.settings.preamp = (s.settings.preamp + d as i8).clamp(-24, 12);
                },
            ),
        ),
        (
            t.balance,
            adjust(
                l,
                t,
                "balance",
                &format!("{} · {:+}%", t.balance, p.balance),
                |s, d| {
                    s.settings.balance = (s.settings.balance + d as i8 * 5).clamp(-100, 100);
                },
            ),
        ),
        (
            t.width,
            adjust(
                l,
                t,
                "width",
                &format!("{} · {}%", t.width, p.width),
                |s, d| {
                    s.settings.width = s.settings.width.saturating_add_signed(d as i8 * 5).min(100);
                },
            ),
        ),
        (
            t.center_cut,
            adjust(
                l,
                t,
                "center-cut",
                &format!("{} · {}%", t.center_cut, p.center_cut),
                |s, d| {
                    s.settings.center_cut = s
                        .settings
                        .center_cut
                        .saturating_add_signed(d as i8 * 5)
                        .min(100);
                },
            ),
        ),
        (
            t.reverb,
            adjust(
                l,
                t,
                "reverb",
                &format!("{} · {}%", t.reverb, p.reverb),
                |s, d| {
                    s.settings.reverb = s
                        .settings
                        .reverb
                        .saturating_add_signed(d as i8 * 5)
                        .min(100);
                },
            ),
        ),
    ]
}

fn presets(t: &Strings) -> [(&'static str, &'static str, [i8; 10]); 4] {
    [
        ("flat", t.flat, [0; 10]),
        ("bass", t.bass, [6, 5, 4, 2, 1, 0, 0, 0, 0, 0]),
        ("voice", t.voice, [-3, -2, 0, 1, 2, 3, 4, 2, 0, -2]),
        ("treble", t.treble, [0, 0, 0, 0, 0, 1, 2, 4, 5, 6]),
    ]
}

fn band_lock(s: &State, l: Layout, t: &Strings) -> El {
    toggle("lock-bands", t.eq_lock, s.settings.eq_locked, l, |p| {
        p.eq_locked ^= true
    })
    .press_on_return()
}

/// Presets above one graph. The curve runs through the bands' handles, on any screen.
pub(super) fn equalizer(s: &State, l: Layout, t: &Strings, width: f32, height: f32) -> El {
    let narrow = width < 600. * l.scale;
    let mut chips = row().min_w(0.).gap(8.).center_y();
    for (key, name, gains) in presets(t) {
        let active = s.settings.gains == gains;
        let chip = el()
            .key(key)
            .role("radio")
            .checked(active)
            .on_press(move |s: &mut State| {
                s.settings.gains = gains;
                s.save_settings();
            });
        chips = chips.child(l.tool_chip(chip, name, active));
    }
    let catalog = el()
        .key("eq-catalog")
        .role("button")
        .on_press(|s: &mut State, tx: &mut Tx| s.show(Route::AutoEq, tx));
    let chips = chips.child(l.tool_chip(catalog, "AutoEQ", false));
    let lock = band_lock(s, l, t).min_h(48.).py(4.);
    let travel = (height - 288.).clamp(160., 320.);
    let mut bands = row().w_full();
    for (i, hz) in girabrani_platform::BANDS.into_iter().enumerate() {
        bands = bands.child(band_slider(s, l, i, hz, [width / 10., travel]));
    }
    // The curve reads these points, which spring together with the handles.
    let points = s.settings.gains.iter().enumerate().map(|(i, &gain)| {
        let x = width * (i as f32 + 0.5) / 10.;
        let y = VALUE + 8. + travel / 2. - f32::from(gain) * travel / 24.;
        el().key(format!("eq-point-{i}"))
            .absolute(x - 1., y - 1.)
            .size(2., 2.)
            .inert()
    });
    let lines = (0..=4).map(|mark| {
        el().absolute(0., VALUE + 7.5 + travel * mark as f32 / 4.)
            .w_full()
            .h(1.)
            .fill(l.primary.alpha(if mark == 2 { 0.18 } else { 0.05 }))
            .inert()
    });
    let graph = el()
        .w_full()
        .children(lines)
        .child(curve(l, travel).inert())
        .children(points)
        .child(bands);
    if narrow {
        let chips = chips
            .key("eq-presets")
            .w_full()
            .scroll_x()
            .scroll_edge_fade(16.)
            .scroll_mouse_drag(true);
        return col()
            .w_full()
            .gap(18.)
            .child(chips)
            .child(graph)
            .child(l.settings_group(vec![lock], 16.));
    }
    let header = row()
        .w_full()
        .center_y()
        .gap(16.)
        .child(chips.grow(1.))
        .child(lock.w(214. * l.scale.max(1.)));
    col().w_full().gap(22.).child(header).child(graph)
}

/// Height of the value above each band, with the gap below it.
const VALUE: f32 = 30.;

/// The response through all ten handles. It follows them while they move, so a preset
/// bends the curve instead of swapping it.
fn curve(l: Layout, travel: f32) -> El {
    let ink = l.accent;
    let keys = std::array::from_fn::<_, 10, _>(|i| format!("eq-point-{i}"));
    let bottom = VALUE + 8. + travel;
    el().absolute(0., 0.)
        .w_full()
        .h(bottom)
        .shape_between(keys, move |dots, shape| {
            let Some(dots) = dots else { return shape };
            let at = dots.map(|[x, y, w, h]| [x + w / 2., y + h / 2.]);
            let reach = (at[9][0] - at[0][0]) / 18.;
            let slope = |i: usize| {
                let (from, to) = (at[i.saturating_sub(1)], at[(i + 1).min(9)]);
                (to[1] - from[1]) / (to[0] - from[0]).max(1.)
            };
            let start = [at[0][0] - reach, at[0][1]];
            let mut line = rune::Path::new().move_to(start).line_to(at[0]);
            for i in 0..9 {
                let third = (at[i + 1][0] - at[i][0]) / 3.;
                let ends = [0, 9].map(|end| i == end || i + 1 == end);
                let (a, b) = (
                    if ends[0] { 0. } else { slope(i) },
                    if ends[1] { 0. } else { slope(i + 1) },
                );
                line = line.cubic_to(
                    [at[i][0] + third, at[i][1] + third * a],
                    [at[i + 1][0] - third, at[i + 1][1] - third * b],
                    at[i + 1],
                );
            }
            let end = at[9][0] + reach;
            let line = line.line_to([end, at[9][1]]);
            let area = line
                .clone()
                .line_to([end, bottom])
                .line_to([start[0], bottom])
                .close();
            shape
                .fill_path_gradient(
                    &area,
                    rune::ShapeGradient::linear(
                        [0., VALUE],
                        [0., bottom],
                        [(0., ink.alpha(0.34)), (1., ink.alpha(0.02))],
                    ),
                )
                .stroke_path(&line, 3., rune::LineCap::Round, ink)
        })
}

fn band_slider(s: &State, l: Layout, i: usize, hz: u32, [room, travel]: [f32; 2]) -> El {
    let gain = s.settings.gains[i];
    let locked = s.settings.eq_locked;
    let frequency = if hz < 1000 {
        format!("{hz} Hz")
    } else {
        format!("{} kHz", hz / 1000)
    };
    let value = if gain == 0 {
        "0 dB".to_owned()
    } else {
        format!("{gain:+} dB")
    };
    // Ten bands on a phone leave no room for units. The spoken value keeps them.
    let short = room < 56. * l.scale;
    let (above, below) = if short {
        let below = if hz < 1000 {
            hz.to_string()
        } else {
            format!("{}k", hz / 1000)
        };
        (format!("{gain:+}"), below)
    } else {
        (value.clone(), frequency.clone())
    };
    let size = if short { 12. } else { 13. };
    let ink = if locked { l.secondary } else { l.accent };
    let middle = travel / 2.;
    let y = middle - f32::from(gain) * travel / 24.;
    let key = format!("eq-band-{i}");
    let face = el()
        .radius(10.)
        .shadow(2., 8., rune::Color::BLACK.alpha(0.30))
        .fill(l.background)
        .border(3., ink);
    let thumb = l
        .knob(&key, [20., 20.], [38., 38.], true, face)
        .absolute(4., y - 2.);
    let rail = el()
        .size(28., travel + 16.)
        .child(
            el().absolute(13., 8.)
                .size(2., travel)
                .radius(1.)
                .fill(l.primary.alpha(0.10)),
        )
        .child(thumb);
    let mut slot = l
        .holds_knob(el(), &key)
        .key(key)
        .w_full()
        .h(travel + 16.)
        .center()
        .role("slider")
        .label(&frequency)
        .a11y_value(&value)
        .range_value(f64::from(gain), -12., 12.)
        .range_step(1.)
        .radius(12.)
        .disabled(locked)
        .focusable(!locked)
        .focus_ring(2., -2., ink)
        .focus_ring_radius(12.);
    if !locked {
        let commit = move |s: &mut State, next: i32| {
            s.settings.gains[i] = next.clamp(-12, 12) as i8;
            s.save_settings();
        };
        slot = slot
            .hover_fill(ink.alpha(0.075))
            .on_step(move |s: &mut State, step, _| {
                commit(s, i32::from(s.settings.gains[i]).saturating_add(step))
            })
            .on_set_value(move |s: &mut State, next, _| commit(s, next.round() as i32))
            .touch_drag_axis(false)
            .on_drag(move |s: &mut State, drag, tx| {
                tx.instant();
                if drag.phase == rune::Phase::Down {
                    drag.data = f32::from(s.settings.gains[i]);
                }
                let at = ((drag.y - 8.) / travel).clamp(0., 1.);
                let next = if drag.cancelled() {
                    drag.data
                } else {
                    (12. - at * 24.).round()
                } as i8;
                if drag.phase == rune::Phase::Up {
                    commit(s, i32::from(next));
                } else if next != s.settings.gains[i] {
                    // Preview immediately, write preferences only on release.
                    s.settings.gains[i] = next;
                    s.apply_audio_settings();
                }
            });
    }
    col()
        .w(0.)
        .grow(1.)
        .min_w(0.)
        .center()
        .child(
            // A flat band needs no number. The room stays, so the graph holds still.
            l.home_label(&above, size + 1., 650., ink)
                .h(VALUE)
                .opacity(if gain == 0 { 0. } else { 1. }),
        )
        .child(slot.child(rail))
        .child(
            l.home_label(&below, size, 550., l.primary.alpha(0.62))
                .mt(10.),
        )
}

pub(super) enum Envelope {
    Ready(Box<girabrani_audio::Analysis>),
    Failed,
}

#[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
impl State {
    fn selected_output(&self) -> Option<&girabrani_platform::DeviceInfo> {
        let name = self
            .settings
            .device
            .as_ref()
            .or(self.system_device.as_ref())?;
        self.pages
            .devices
            .as_ref()?
            .iter()
            .find(|device| device.name == *name)
    }

    pub(crate) fn refresh_outputs(&mut self) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        self.pages.devices = None;
        self.pages.device_request += 1;
        let request = self.pages.device_request;
        std::thread::spawn(move || {
            let devices = girabrani_platform::output_info();
            handle.update(move |s, _| {
                if s.pages.device_request == request {
                    s.pages.devices = Some(devices);
                }
            });
        });
    }
}

#[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
fn rate_label(rate: Option<u32>, device: &girabrani_platform::DeviceInfo, t: &Strings) -> String {
    match rate {
        None if device.rates.len() > 1 => t.song_rate.to_owned(),
        None => format!("{} · {} Hz", t.output_choices[0], device.default_rate),
        Some(hz) if device.rates.contains(&hz) => format!("{hz} Hz"),
        Some(hz) => format!("{hz} Hz · {}", t.not_connected),
    }
}

#[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
fn rate_picker(s: &State, l: Layout, t: &Strings) -> El {
    let Some(device) = s.selected_output() else {
        return note(
            if s.pages.devices.is_none() {
                t.loading
            } else {
                t.output_choices[2]
            },
            l,
        );
    };
    let current = s.output_rate();
    let choices = std::iter::once(None)
        .chain(device.rates.iter().copied().map(Some))
        .map(|rate| {
            let selected = current == rate;
            entry(
                &format!("sample-rate-{}", rate.unwrap_or_default()),
                &rate_label(rate, device, t),
                l,
            )
            .role("radio")
            .checked(selected)
            .child(l.radio(selected))
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.choose_rate(rate);
                s.leave(tx);
            })
        })
        .collect();
    col()
        .w_full()
        .gap(10.)
        .child(section(&device.name, l))
        .child(l.settings_group(choices, 16.))
}

impl State {
    pub(crate) fn prepare_waveform(&mut self) {
        let i = self.selected;
        let needs_file = (self.settings.wave_seek
            || self.settings.skip_silence
            || self.settings.player_view == crate::settings::PlayerView::Fluid
            || self.player.visualizer.is_some())
            && girabrani_library::local_track(i).is_some();
        if (!needs_file && self.pages.current() != Some(Route::Visual))
            || !matches!(self.pages.envelopes.get(i), Some(None))
        {
            if let Some(reader) = &self.waveform_reader {
                reader.cancel();
            }
            return;
        }
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let reader = self.waveform_reader.get_or_insert_with(|| {
            crate::track_reader::TrackReader::new(move |i, current| {
                let wave = girabrani_audio::analyze_while(i, current)
                    .map(Box::new)
                    .map_or(Envelope::Failed, Envelope::Ready);
                if current() {
                    handle.update(move |s, _| {
                        if s.selected == i
                            && let Some(slot @ None) = s.pages.envelopes.get_mut(i)
                        {
                            *slot = Some(wave);
                        }
                    });
                }
            })
        });
        reader.request(i);
    }
}

pub(crate) fn dynamics(s: &State, ms: u32) -> [f32; 2] {
    match s.pages.envelopes.get(s.selected) {
        Some(Some(Envelope::Ready(result))) => result.dynamics_at(ms),
        _ => [0.; 2],
    }
}

pub(crate) fn samples(s: &State) -> Option<&[f32; 64]> {
    let i = s.selected;
    #[cfg(any(test, feature = "capture"))]
    if girabrani_library::local_track(i).is_none() {
        use girabrani_library::ALBUM;
        static WAVES: [OnceLock<[f32; 64]>; ALBUM.len()] = [const { OnceLock::new() }; ALBUM.len()];
        return Some(WAVES.get(i)?.get_or_init(|| girabrani_audio::waveform(i)));
    }
    match s.pages.envelopes.get(i)? {
        Some(Envelope::Ready(result)) => Some(&result.peaks),
        _ => None,
    }
}

fn measurements(s: &State, l: Layout, t: &Strings, width: f32) -> El {
    let timestamp = |ms| format!("{}.{:03}", player::time(ms / 1000), ms % 1000);
    let db = |value: f32| {
        if value == 0. {
            "−∞".to_owned()
        } else {
            format!("{:.1}", 20. * value.log10())
        }
    };
    let mut rows = Vec::new();
    let mut metric = |name: &str, value: String, target: Option<(&str, u32)>| {
        let color = if target.is_some() {
            l.accent
        } else {
            l.primary
        };
        let mut item = fact(name, &value, color, l);
        if let Some((key, ms)) = target {
            let index = s.selected;
            item = item
                .key(key)
                .role("button")
                .focusable(true)
                .label(format!("{name}, {value}, {} {}", t.seek, timestamp(ms)))
                .press_fill(l.accent.alpha(0.12))
                .on_press(move |s: &mut State| {
                    if s.selected == index {
                        s.seek(ms);
                    }
                });
        }
        rows.push(item);
    };
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    {
        let route = s.output.as_ref().and_then(|output| output.active_route());
        metric(
            t.output,
            route.unwrap_or_else(|| t.not_connected.to_owned()),
            None,
        );
    }
    if girabrani_library::local_track(s.selected).is_some()
        || cfg!(not(any(
            target_os = "ios",
            target_os = "android",
            target_env = "ohos"
        )))
    {
        let mode = s.settings.replay_gain;
        let gain = girabrani_platform::replay_factor(s.selected, mode);
        metric(
            "ReplayGain",
            format!("{} · {} dB", t.replay_modes[mode], db(gain)),
            None,
        );
    }
    let result = match &s.pages.envelopes[s.selected] {
        Some(Envelope::Ready(result)) => result,
        status => {
            let message = if matches!(status, Some(Envelope::Failed)) {
                t.file_failed
            } else {
                t.loading
            };
            return facts(rows, l, width).child(note(message, l));
        }
    };
    metric(
        t.peak,
        format!("{} dBFS · {}", db(result.peak), timestamp(result.peak_ms)),
        (result.peak > 0.).then_some(("seek-peak", result.peak_ms)),
    );
    metric("RMS", format!("{} dBFS", db(result.rms)), None);
    if let Some(bpm) = result.estimated_bpm {
        metric("BPM", format!("≈ {bpm}"), None);
    }
    let clipping = result.first_clip_ms.map_or_else(
        || "0".to_owned(),
        |ms| format!("{} · {}", result.clip_events, timestamp(ms)),
    );
    metric(
        t.clipping,
        clipping,
        result.first_clip_ms.map(|ms| ("seek-clip", ms)),
    );
    let leading = result.leading_ms.map(|end| (0, end));
    let interval = |(start, end)| format!("{} – {}", timestamp(start), timestamp(end));
    if let Some(span) = leading {
        metric(
            t.leading_silence,
            interval(span),
            Some(("seek-intro", span.1)),
        );
    }
    match result.silence_ms {
        None => metric(t.silence, "—".to_owned(), None),
        Some(span) if leading != Some(span) && result.trailing_ms != Some(span) => {
            metric(t.silence, interval(span), Some(("seek-silence", span.0)));
        }
        _ => {}
    }
    if let Some(span) = result.trailing_ms {
        metric(
            t.trailing_silence,
            interval(span),
            Some(("seek-outro", span.0)),
        );
    }
    facts(rows, l, width)
}

fn analysis_graph(s: &State, l: Layout, t: &Strings, elapsed: u32) -> El {
    let Some(samples) = samples(s) else {
        return el();
    };
    let mut graph = row().w_full().gap(1.).center_y().h(112.);
    for (n, &amp) in samples.iter().enumerate() {
        let active = n as u64 * u64::from(duration_ms(s.selected)) <= u64::from(elapsed) * 64;
        graph = graph.child(
            el().grow(1.)
                .min_w(0.)
                .h((amp * 96.).clamp(3., 96.))
                .radius(3.)
                .fill(if active {
                    l.accent
                } else {
                    l.secondary.alpha(0.45)
                }),
        );
    }
    el().w_full().px(8.).radius(16.).fill(l.surface()).child(
        player::seek_slider("analysis-seek", t, elapsed, duration_ms(s.selected)).child(graph),
    )
}

fn silence_target(pauses: &[(u32, u32)], elapsed: u32, limit: u32) -> Option<u32> {
    let i = pauses.partition_point(|&(_, end)| end <= elapsed);
    let &(start, end) = pauses.get(i)?;
    (start <= elapsed && end < limit).then_some(end)
}

fn skippable_pauses(s: &State) -> Option<&[(u32, u32)]> {
    match s.pages.envelopes.get(s.selected)? {
        Some(Envelope::Ready(result)) => Some(result.skippable_ms.as_slice()),
        _ => None,
    }
}

pub(crate) fn silence_end(s: &State) -> Option<u32> {
    let duration = girabrani_library::local_track(s.selected)?.duration_ms;
    let limit = match s.player.segment {
        Some((_, Some(b))) => b.min(duration),
        _ => duration,
    };
    silence_target(skippable_pauses(s)?, s.player.elapsed(), limit)
}

fn skip_silence(s: &State, l: Layout, t: &Strings) -> Option<El> {
    let index = s.selected;
    let duration = girabrani_library::local_track(index)?.duration_ms;
    // Keep the transport in place as playback moves in and out of silence.
    if skippable_pauses(s)?.first()?.1 >= duration {
        return None;
    }
    let target = move |s: &State| {
        if s.selected != index || s.player.preview.is_some() {
            return None;
        }
        silence_end(s)
    };
    let button = action("skip-silence", t.skip_silence, l).press_on_return();
    let Some(end) = target(s) else {
        return Some(button.disabled(true));
    };
    Some(button.on_press(move |s: &mut State| {
        // A touch may be released after the pause or the track has ended.
        if target(s) == Some(end) {
            s.seek(end);
        }
    }))
}

fn waveform(s: &State, l: Layout, t: &Strings, width: f32) -> El {
    let i = s.selected;
    let elapsed = s
        .player
        .preview
        .unwrap_or_else(|| s.player.elapsed())
        .min(duration_ms(i));
    about_song(s, i, l, width, None, |width| {
        col()
            .w_full()
            .gap(12.)
            .child(analysis_graph(s, l, t, elapsed))
            .child(note(
                &format!(
                    "{} · {} / {}",
                    t.waveform,
                    player::time(elapsed / 1000),
                    player::time(duration_ms(i) / 1000)
                ),
                l,
            ))
            .child(
                crate::controls::buttons(s, l, t, crate::controls::Transport::Expanded)
                    .self_center(),
            )
            .children(skip_silence(s, l, t))
            .child(measurements(s, l, t, width))
    })
}

fn backup(s: &State, l: Layout, t: &Strings) -> El {
    let mut body = col().w_full().gap(12.).child(note(t.backup_note, l));
    if s.pages.busy {
        return body.child(note(t.loading, l));
    }
    if s.pages.backup.is_some() {
        let confirm = Layout {
            primary: rune::Color::srgb(l.tokens().destructive),
            ..l
        };
        let apply = command(row().key("apply-backup"), &ARCHIVE, t.apply_data, confirm).on_press(
            |s: &mut State| {
                if let Some(data) = s.pages.backup.take() {
                    s.apply_backup(data);
                    s.pages.transfer = Some(true);
                }
            },
        );
        let discard = command(
            row().key("discard-backup"),
            &crate::settings::CLOSE,
            t.close,
            l,
        )
        .on_press(|s: &mut State| s.pages.backup = None);
        return body.child(commands(vec![apply, discard], l));
    }
    let rows = [
        ("export", t.export_data, true, &listener::SHARE),
        ("import", t.import_data, false, &FOLDER),
    ]
    .map(|(key, name, export, symbol)| {
        command(row().key(key), symbol, name, l)
            .on_press(move |s: &mut State, tx: &mut Tx| s.transfer(tx, export))
    });
    body = body.child(commands(rows.into(), l));
    if let Some(success) = s.pages.transfer {
        body = body.child(note(if success { t.done } else { t.file_failed }, l));
    }
    body
}

pub(crate) const MOVE_UP: rune::Icon = rune::Icon {
    name: "queue-up",
    view: 24.,
    body: r#"<path d="M6 15l6-6 6 6" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};
pub(crate) const MOVE_DOWN: rune::Icon = rune::Icon {
    name: "queue-down",
    view: 24.,
    body: r#"<path d="M6 9l6 6 6-6" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

fn queue_search(s: &State, l: Layout, t: &Strings, width: f32) -> El {
    // Keep the labels and touch targets intact as the text grows. A second
    // pair of segments stays visible without a nested horizontal scroller.
    let pad = if width < 320. * l.scale { 8. } else { 12. };
    let columns = if width >= 176. * l.scale + pad * 8. + 12. {
        4
    } else if width >= 114. * l.scale + 44. {
        2
    } else {
        1
    };
    let groups = t
        .queue_sections
        .chunks(columns)
        .enumerate()
        .map(|(line, names)| {
            let choices = names
                .iter()
                .enumerate()
                .map(|(at, name)| {
                    let i = line * columns + at;
                    let choice = l
                        .segment(
                            "queue-section",
                            name,
                            [at, names.len()],
                            i == s.pages.queue_section,
                        )
                        .key(format!("queue-section-{i}"))
                        .px(pad)
                        .h(44.)
                        .min_w(44.)
                        .on_press(move |s: &mut State| s.pages.queue_section = i);
                    if columns == 4 {
                        choice
                    } else {
                        choice.w(0.).grow(1.)
                    }
                })
                .collect();
            let group = l.segments(choices);
            if columns == 4 {
                group.self_center()
            } else {
                group.w_full()
            }
        });
    let input = rune::text_input(&s.pages.queue_query, l.search_font())
        .key("queue-query")
        .label(t.search)
        .single_line()
        .color(l.primary)
        .placeholder(t.search, l.secondary)
        .on_edit(|s: &mut State| &mut s.pages.queue_query);
    col()
        .key("queue-filters")
        .w_full()
        .gap(12.)
        .child(l.input_field(input, true).w_full())
        .children(groups)
}

fn queue_command(key: &str, symbol: &'static rune::Icon, name: &str, l: Layout) -> El {
    l.tool_row(row().key(key), symbol, name, "")
        .min_h(44.)
        .gap(12.)
}

fn queue_remove(key: &str, name: &str, l: Layout) -> El {
    let primary = rune::Color::srgb(l.tokens().destructive);
    queue_command(key, &crate::held::TRASH, name, Layout { primary, ..l })
}

fn sort_choices(l: Layout, t: &Strings) -> El {
    use girabrani_library::Sort;
    let mut choices = col()
        .w_full()
        .child(
            queue_command("queue-sort-back", &crate::look::BACK, t.back, l)
                .on_press(|s: &mut State| s.pages.queue_menu = QueueMenu::Actions),
        )
        .child(l.divider(16.));
    for sort in [
        Sort::Title,
        Sort::Artist,
        Sort::Album,
        Sort::Duration,
        Sort::Rating,
        Sort::Year,
    ] {
        let key = format!("queue-sort-{}", sort as usize);
        choices = choices.child(entry(&key, t.order[sort as usize], l).min_h(44.).on_press(
            move |s: &mut State| {
                s.organize_upcoming(Some(sort), false);
                s.pages.queue_menu = QueueMenu::Closed;
            },
        ));
    }
    choices
}

fn queue_actions(s: &State, l: Layout, t: &Strings) -> El {
    let queue = s.queue_snapshot();
    let count = queue.upcoming().len();
    let mut items = col().w_full();
    if count > 1 {
        items = items.child(
            queue_command("queue-sort-by", &library::SORT, t.sort, l)
                .label(t.sort_upcoming)
                .child(rune::icon(&library::CHEVRON, 14.).color(l.secondary))
                .on_press(|s: &mut State| s.pages.queue_menu = QueueMenu::Sort),
        );
        for (key, name, symbol, alternate) in [
            (
                "queue-reverse",
                t.reverse_sort,
                &library::REVERSE_SORT,
                false,
            ),
            (
                "queue-alternate",
                t.alternate_artists,
                &library::ARTIST,
                true,
            ),
        ] {
            items = items.child(queue_command(key, symbol, name, l).on_press(
                move |s: &mut State| {
                    s.organize_upcoming(None, alternate);
                    s.pages.queue_menu = QueueMenu::Closed;
                },
            ));
        }
    }
    if queue.can_extend(s) {
        items = items.child(
            queue_command("extend-queue", &ADD, t.extend_queue, l).on_press(|s: &mut State| {
                s.extend_queue();
                s.pages.queue_menu = QueueMenu::Closed;
            }),
        );
    }
    if count > 0 {
        items = items.child(l.divider(16.)).child(
            queue_remove("clear-upcoming", t.clear_upcoming, l)
                .on_press(|s: &mut State| s.pages.queue_menu = QueueMenu::ConfirmClear),
        );
    }
    items
}

pub(crate) fn remove_track(s: &mut State, id: usize) {
    s.pages.queue_gesture = QueueGesture::Idle;
    s.pages.queue_menu = QueueMenu::Closed;
    if s.selected == id {
        return;
    }
    if let Some(original) = &mut s.before_shuffle {
        original.retain(|&i| i != id);
    }
    s.additions.retain(|&i| i != id);
    s.placed.remove(&id);
    let mut order = s.queue_order();
    order.retain(|&i| i != id);
    s.set_queue(order);
    s.save_settings();
}

fn track_actions(s: &State, l: Layout, t: &Strings, id: usize, filtered: bool) -> El {
    let mut items = col().w_full();
    if filtered {
        items = items.child(
            queue_command("queue-next", &crate::held::NEXT_UP, t.next_up, l).on_press(
                move |s: &mut State| {
                    s.insert_next(&[id]);
                    s.pages.queue_menu = QueueMenu::Closed;
                },
            ),
        );
    } else {
        let order = s.queue_snapshot().ids;
        if let Some(at) = order.iter().position(|&i| i == id) {
            for (key, name, delta, symbol) in [
                ("queue-up", t.up, -1, &MOVE_UP),
                ("queue-down", t.down, 1, &MOVE_DOWN),
            ] {
                if let Some(to) = at.checked_add_signed(delta).filter(|&p| p < order.len()) {
                    items = items.child(queue_command(key, symbol, name, l).on_press(
                        move |s: &mut State| {
                            s.reorder_queue(|ids| crate::controls::move_track(ids, id, to));
                            s.pages.queue_menu = QueueMenu::Closed;
                        },
                    ));
                }
            }
        }
    }
    if id != s.selected {
        items = items.child(l.divider(16.)).child(
            queue_remove(&format!("drop-{id}"), t.remove, l)
                .on_press(move |s: &mut State| remove_track(s, id)),
        );
    }
    items
}

pub(crate) fn queue_menu(s: &State, cx: &rune::Cx<State>, l: Layout, t: &Strings) -> Option<El> {
    if s.pages.current() != Some(Route::Queue) {
        return None;
    }
    let close = |s: &mut State| s.pages.queue_menu = QueueMenu::Closed;
    let back = |s: &mut State| {
        s.pages.queue_menu = match s.pages.queue_menu {
            QueueMenu::Sort => QueueMenu::Actions,
            _ => QueueMenu::Closed,
        };
    };
    let (anchor, content) = match s.pages.queue_menu {
        QueueMenu::Closed => return None,
        QueueMenu::Actions => ("queue-sort".into(), queue_actions(s, l, t)),
        QueueMenu::Sort => ("queue-sort".into(), sort_choices(l, t)),
        QueueMenu::Track { id, filtered } => (
            format!("queue-grip-{id}"),
            track_actions(s, l, t, id, filtered),
        ),
        QueueMenu::ConfirmClear => (
            "queue-sort".into(),
            col()
                .w_full()
                .child(section(t.clear_upcoming, l).py(12.))
                .child(
                    destructive_action("confirm-upcoming", t.remove, l).on_press(
                        move |s: &mut State| {
                            s.clear_upcoming();
                            close(s);
                        },
                    ),
                )
                .child(text_action("cancel-upcoming", t.cancel, l).on_press(close)),
        ),
    };
    let [top, right, bottom, left] = crate::safe_area(cx);
    let width = (cx.window_width() - left - right - 24.).min(294. * l.scale.max(1.));
    let height = (cx.window_height() - top - bottom - 24.).max(80.);
    let dock = crate::navigation::DockLayout::new(cx, l, cx.window_width(), &s.settings);
    let panel = col()
        .key("queue-menu-scroll")
        .w(width)
        .max_h(height)
        .padding(6.)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(content);
    let panel = dock
        .menu_surface(panel, l.tokens().group_radius)
        .shadow(8., 26., rune::Color::BLACK.alpha(0.22))
        .anchored_fit(&anchor, rune::Side::Bottom, rune::Align::End, 4.)
        .anchored_margin(12.);
    Some(
        el().key("queue-menu")
            .absolute(0., 0.)
            .w_full()
            .h_full()
            .role("dialog")
            .label(t.queue)
            .modal(false, back)
            .focus_return(anchor)
            .on_background_press(close)
            .on_back_gesture(move |s: &mut State, event, _| {
                if event == rune::BackGestureEvent::Committed {
                    back(s);
                }
                true
            })
            .child(panel),
    )
}

fn queue_heading_height(l: Layout) -> f32 {
    14. + 19. * l.scale
}

/// Use the same pitch for drag landing and the virtual list.
fn queue_row_height(l: Layout) -> f32 {
    crate::look::ACTION_TARGET * l.scale.max(1.) + 4.
}

fn drag_track(s: &mut State, l: Layout, id: usize, at: usize, drag: &mut rune::Drag) {
    use rune::Phase;
    match drag.phase {
        Phase::Down => {
            drag.data = at as f32;
            s.pages.queue_gesture = QueueGesture::Idle;
        }
        Phase::Move => {
            let queue = s.queue_snapshot();
            let from = drag.data as usize;
            if queue.ids.get(from) != Some(&id) {
                s.pages.queue_gesture = QueueGesture::Idle;
                return;
            }
            // Include the heading between neighboring row centers in either direction.
            let to = crate::queue::landing(queue.ids.len(), from, drag.dy, |at| {
                let boundary = if at < from { at + 1 } else { at };
                let mut height = queue_row_height(l);
                if !s.pages.queue_search
                    && queue
                        .current
                        .is_some_and(|i| boundary == i || boundary == i + 1)
                {
                    height += queue_heading_height(l);
                }
                height
            });
            s.pages.queue_gesture = QueueGesture::Moving(crate::queue::Move { id, from, to });
        }
        Phase::Up => {
            if let QueueGesture::Moving(m) = s.pages.queue_gesture
                && m.id == id
                && !drag.cancelled()
                && m.to != m.from
                && s.queue_snapshot().ids.get(m.from) == Some(&id)
            {
                let to = m.to;
                s.reorder_queue(|ids| crate::controls::move_track(ids, id, to));
            }
            s.pages.queue_gesture = QueueGesture::Idle;
        }
    }
}

fn swipe_track(s: &mut State, id: usize, drag: &rune::Drag) {
    // Claim horizontal gestures even on the protected row so release cannot open track details.
    s.pages.queue_gesture = if id == s.selected {
        QueueGesture::Idle
    } else if drag.phase == rune::Phase::Up {
        if !drag.cancelled() && -drag.dx > 40. && -drag.dx > drag.dy.abs() {
            QueueGesture::RevealRemove(id)
        } else {
            QueueGesture::Idle
        }
    } else {
        QueueGesture::Swiping {
            id,
            offset: drag.dx.clamp(-48., 0.),
        }
    };
}

fn queue_summary(count: usize, duration: u64) -> String {
    format!("{count} · {}", player::total_time((duration / 1000) as u32))
}

fn queue(s: &State, l: Layout, t: &Strings, width: f32) -> El {
    let queue = s.queue_snapshot();
    let upcoming = queue.upcoming();
    let searching = s.pages.queue_search;
    let sections = !searching && queue.current.is_some();
    let origin = if sections {
        player::queue_origin(s, l, t, "manage-queue-origin")
    } else {
        None
    };
    let tools = searching.then(|| queue_search(s, l, t, width));
    let command = |key: &str, name: &str, symbol| {
        l.queue_action(key.into(), symbol)
            .role("button")
            .focusable(true)
            .press_on_return()
            .label(name)
            .help(name)
            .hover_fill(l.accent.alpha(0.08))
    };
    let toggle = command(
        "queue-tools",
        if searching { t.close } else { t.search_short },
        if searching {
            &crate::settings::CLOSE
        } else {
            &crate::navigation::SEARCH
        },
    )
    .on_press(|s: &mut State, tx: &mut Tx| {
        s.pages.queue_search ^= true;
        s.pages.queue_gesture = QueueGesture::Idle;
        if s.pages.queue_search {
            tx.focus("queue-query", false);
        } else {
            tx.blur();
        }
    });
    let has_query = searching && !s.pages.queue_query.text.trim().is_empty();
    let shows_upcoming = !searching || matches!(s.pages.queue_section, 0 | 2);
    let menu = (shows_upcoming && !has_query).then(|| {
        command("queue-sort", t.more, &MORE)
            .disabled(upcoming.is_empty() && !queue.can_extend(s))
            .on_press(|s: &mut State, tx: &mut Tx| {
                tx.blur();
                s.pages.queue_gesture = QueueGesture::Idle;
                s.pages.queue_menu = QueueMenu::Actions;
            })
    });
    let snapshot = queue.clone();
    let save = command("save-upcoming", t.save_upcoming, &ADD)
        .disabled(upcoming.is_empty())
        .on_press(move |s: &mut State, tx: &mut Tx| {
            s.show(Route::Editor(None), tx);
            s.pages.draft.tracks = snapshot.upcoming().to_vec();
        });
    let shuffle =
        command("shuffle", t.shuffle, &crate::look::SHUFFLE).on_press(State::shuffle_queue);
    let restore = s
        .before_shuffle
        .as_ref()
        .map(|_| action("unshuffle", t.restore_order, l).on_press(State::restore_queue));
    let (more, reorder, remove) = (t.more, t.reorder, t.remove);
    let filtering = has_query || (searching && s.pages.queue_section != 0);
    let rows = if filtering {
        queue.rows(s, s.pages.queue_section, &s.pages.queue_query.text)
    } else {
        queue.rows(s, 0, "")
    };
    let ids = rows.ids;
    let count = ids.len();
    let empty = count == 0;
    let summary = if filtering {
        library::song_count(count, t)
    } else {
        format!(
            "{} · {}",
            library::song_count(count, t),
            player::total_time((queue.total_ms() / 1000) as u32)
        )
    };
    // Preview only mounted rows. Publish the reorder to playback on release.
    let moving = match s.pages.queue_gesture {
        QueueGesture::Moving(m) if !filtering && m.to < count && ids.get(m.from) == Some(&m.id) => {
            Some(m)
        }
        _ => None,
    };
    let now = rows
        .current
        .map(|at| moving.map_or(at, |m| m.destination(at)));
    let (earlier, current, next) = (t.earlier, t.now_playing, t.upcoming);
    let show_position = origin.is_none();
    let of = t.queue_of;
    let numbered = !filtering && crate::queue::numbered(l, width, count, now);
    let height = queue_row_height(l);
    let length_room = width
        - if numbered {
            l.number_width(count) + 10.
        } else {
            0.
        };
    let songs = super::library::track_rows_versioned(
        s,
        col().w_full().key("queue-content").role("list"),
        count,
        height,
        (rows.revision, moving, sections, now),
        move |at| ids[moving.map_or(at, |m| m.source(at))],
        move |songs, s, at, i| {
            let title = &s.catalog.tracks()[i].title;
            let cover = s.cover_id(i);
            let playing = i == s.selected;
            let heading = if !sections {
                None
            } else if playing {
                let position = (show_position && width >= 160. * l.scale + 24.)
                    .then(|| format!("{} {of} {count}", at + 1));
                Some(("queue-now", current, position))
            } else if at == 0 {
                Some(("queue-earlier", earlier, now.map(|n| n.to_string())))
            } else if now == Some(at - 1) {
                let left = queue_summary(count - at, queue.preview_after_ms(at - 1, moving));
                Some(("queue-upcoming", next, Some(left)))
            } else {
                None
            };
            let songs = songs.children(heading.map(|(key, title, detail)| {
                row()
                    .key(key)
                    .w_full()
                    .h(queue_heading_height(l))
                    .gap(8.)
                    .px(8.)
                    .center_y()
                    .child(
                        l.home_label(title, 15., 620., l.primary)
                            .grow(1.)
                            .min_w(0.)
                            .truncate(),
                    )
                    .children(
                        detail.map(|value| l.home_label(&value, 13., 470., l.secondary).truncate()),
                    )
            }));
            let art = if playing {
                l.playing_record(cover, 44., |size| {
                    crate::player::stage_record(s, size, false, true)
                })
            } else {
                l.heard_record(cover, 40.)
            };
            let credit = s.playback_credit(i);
            let (name, artist) = player::song_credit(title, credit);
            let (size, weight, ink) = if playing {
                (16., 620., l.accent)
            } else {
                (
                    15.,
                    if l.style == crate::Style::Liquid {
                        540.
                    } else {
                        570.
                    },
                    l.primary,
                )
            };
            let song = row()
                .center_y()
                .min_h(crate::look::ACTION_TARGET)
                .grow(1.)
                .min_w(0.)
                .gap(10.)
                .key(format!("queue-entry-{i}"))
                .role("button")
                .focusable(true)
                .press_on_return()
                .label(format!("{title}, {credit} · {more}"))
                .a11y_selected(playing)
                .on_press(move |s: &mut State, tx: &mut Tx| s.show(Route::Track(i), tx))
                .children(numbered.then(|| {
                    l.queue_number(at + 1, count)
                        .key(format!("queue-number-{i}"))
                }))
                .child(art)
                .child(
                    col()
                        .grow(1.)
                        .min_w(0.)
                        .gap(2.)
                        .child(l.home_label(name, size, weight, ink).truncate())
                        .child(
                            l.home_label(
                                &artist,
                                if playing { 14. } else { 13. },
                                440.,
                                l.secondary,
                            )
                            .truncate(),
                        ),
                );
            let offset = match s.pages.queue_gesture {
                QueueGesture::Swiping { id, offset } if id == i => offset,
                _ => 0.,
            };
            let song = row()
                .grow(1.)
                .min_w(0.)
                .key(format!("queue-swipe-{i}"))
                .clip_rounded(0.)
                .claims_drag_axis(true)
                .touch_drag_axis(true)
                .on_drag(move |s: &mut State, drag, _| swipe_track(s, i, drag))
                .child(song.offset(offset, 0.));
            let mut line = row().center_y().child(song);
            if length_room >= 275. * l.scale {
                let length = crate::player::time(duration_ms(i) / 1000);
                line = line.child(l.home_label(&length, 13., 450., l.secondary).shrink_by(0.));
            }
            if matches!(s.pages.queue_gesture, QueueGesture::RevealRemove(id) if id == i)
                && i != s.selected
            {
                line = line.child(
                    action(&format!("drop-{i}"), remove, l)
                        .w(102. * l.scale)
                        .px(10.)
                        .min_h(44.)
                        .on_press(move |s: &mut State| remove_track(s, i)),
                );
            } else if (filtering && i != s.selected) || (!filtering && count > 1) {
                let (symbol, label) = if filtering {
                    (&MORE, more)
                } else {
                    (&crate::home_order::GRIP, reorder)
                };
                let mut grip = l
                    .queue_action(format!("queue-grip-{i}"), symbol)
                    .role("button")
                    .focusable(true)
                    .press_on_return()
                    .label(format!("{label} · {title}"))
                    .help(label)
                    .hover_fill(l.primary.alpha(0.07))
                    .on_press(move |s: &mut State, tx: &mut Tx| {
                        tx.blur();
                        s.pages.queue_gesture = QueueGesture::Idle;
                        s.pages.queue_menu = QueueMenu::Track {
                            id: i,
                            filtered: filtering,
                        };
                    });
                if !filtering {
                    if matches!(s.pages.queue_gesture, QueueGesture::Moving(m) if m.id == i) {
                        grip = grip.fill(l.accent.alpha(0.18));
                    }
                    grip = grip
                        .touch_drags_at_once()
                        .on_drag(move |s: &mut State, drag, _| {
                            drag_track(s, l, i, at, drag);
                        });
                }
                line = line.child(grip);
            }
            let radius = match l.style {
                crate::Style::Liquid => 10.,
                crate::Style::Material => 20.,
                crate::Style::Miuix => 16.,
            };
            let line = line
                .key(format!("queue-row-{i}"))
                .role("listitem")
                .position_in_set(at + 1, count)
                .w_full()
                .min_h(height)
                .pl(8.)
                .gap(6.)
                .radius(radius)
                .hover_fill(l.primary.alpha(0.06));
            songs.child(if playing {
                line.fill(l.accent.alpha(0.08))
            } else {
                line
            })
        },
    );
    let caption = l
        .home_label(&summary, 14., 470., l.secondary)
        .key("queue-summary")
        .pl(8.)
        .min_w(0.);
    let controls = if menu.is_some() { 4. } else { 3. };
    let buttons = row()
        .center_y()
        .child(toggle)
        .child(shuffle)
        .child(save)
        .children(menu);
    let header = if width < controls * crate::look::ACTION_TARGET + 108. * l.scale {
        col().w_full().child(caption).child(buttons.self_center())
    } else {
        row()
            .w_full()
            .center_y()
            .child(caption.grow(1.))
            .child(buttons)
    };
    col()
        .w_full()
        .gap(if searching { 10. } else { 4. })
        .child(header)
        .children(restore)
        .children(tools)
        .children(origin)
        .children(empty.then(|| note(t.queue_no_match, l).key("queue-no-match")))
        .child(songs)
}

#[cfg(test)]
#[test]
fn short_queue_rows_keep_their_positions_and_targets_across_styles() {
    for (width, scale) in [(440., 1.), (320., 2.)] {
        let mut rt = crate::tests::album_runtime(width, 956., scale);
        rt.update(|s, tx| {
            s.settings.language = 1;
            s.replace_queue(vec![3, 1, 5]);
            s.show(Route::Queue, tx);
        });
        for style in [
            crate::Style::Liquid,
            crate::Style::Material,
            crate::Style::Miuix,
        ] {
            rt.update(move |s, tx| {
                tx.instant();
                s.style = style;
            });
            rt.frame(0.016);
            let rect = |key: &str| rt.presented(key).unwrap().0;
            for key in ["queue-tools", "shuffle", "save-upcoming", "queue-sort"] {
                let [x, _, w, h] = rect(key);
                assert!(
                    x >= 0. && x + w <= width + 0.5 && w >= 48. && h >= 48.,
                    "{key}"
                );
            }
            let tree = rt.accessibility_tree();
            let (_, list) = tree
                .nodes
                .iter()
                .find(|(_, n)| n.author_id() == Some("queue-content"))
                .unwrap();
            assert_eq!(list.size_of_set(), Some(3));
            let mut bottom = rect("queue-sort")[1];
            for (at, (id, heading)) in [
                (3, "queue-earlier"),
                (1, "queue-now"),
                (5, "queue-upcoming"),
            ]
            .into_iter()
            .enumerate()
            {
                let key = format!("queue-row-{id}");
                let (_, item) = tree
                    .nodes
                    .iter()
                    .find(|(_, n)| n.author_id() == Some(&key))
                    .unwrap();
                assert_eq!(item.position_in_set(), Some(at));
                assert!(rt.find(&format!("queue-number-{id}")).is_none());
                let [_, y, _, h] = rect(&key);
                let [_, top, _, header] = rect(heading);
                assert!(
                    bottom <= top && top + header <= y + 0.5,
                    "{style:?}: {heading}"
                );
                assert!((h - (48. * scale + 4.)).abs() <= 1., "{style:?}: {key} {h}");
                bottom = y + h;
            }
        }
    }
}

#[cfg(test)]
#[test]
fn narrow_queue_filters_keep_their_touch_targets_with_large_text() {
    for style in [
        crate::Style::Liquid,
        crate::Style::Material,
        crate::Style::Miuix,
    ] {
        let mut rt = crate::tests::album_runtime(320., 900., 2.);
        rt.update(move |s, tx| {
            s.style = style;
            s.settings.language = 1;
            s.show(Route::Queue, tx);
            s.pages.queue_search = true;
        });
        rt.frame(0.016);
        for i in 0..4 {
            let key = format!("queue-section-{i}");
            let rect = rt.presented(&key).unwrap().0;
            let [x, _, w, h] = rect;
            assert!(
                x >= 0. && x + w <= 320.5 && w >= 44. && h >= 44.,
                "{style:?} {key} {rect:?}"
            );
        }
        crate::tests::tap(&mut rt, "queue-section-3");
        assert_eq!(rt.state.pages.queue_section, 3);
    }
}

#[cfg(test)]
#[test]
fn queue_filter_replaces_virtual_keys_even_when_the_count_is_unchanged() {
    let mut rt = crate::tests::album_runtime(390., 844., 1.);
    rt.update(|s, tx| {
        s.catalog = girabrani_library::Catalog::fixture(128);
        s.ratings.items.resize(128, 0);
        s.favorites.items.resize(128, false);
        s.pages.covers.items.resize(128, None);
        s.pages.artwork.saved.items.resize(128, None);
        s.pages.years.items.resize(128, String::new());
        s.pages.composers.items = (0..128)
            .map(|id| {
                if id < 64 {
                    "Prima".into()
                } else {
                    "Seconda".into()
                }
            })
            .collect();
        s.replace_queue((0..128).collect());
        s.show(Route::Queue, tx);
        s.pages.queue_search = true;
        s.pages.queue_query = TextEdit::new("Prima");
    });
    rt.frame(0.016);
    assert!(rt.find("queue-entry-0").is_some());
    assert!(rt.find("queue-entry-63").is_none());
    rt.update(|s, _| s.pages.queue_query = TextEdit::new("Seconda"));
    rt.frame(0.016);
    assert!(rt.panic_report().is_none());
    assert!(rt.find("queue-entry-0").is_none());
    assert!(rt.find("queue-entry-64").is_some());
    assert!(rt.find("queue-entry-127").is_none());
    assert!(rt.find("queue-number-64").is_none());
    rt.update(|s, _| s.pages.queue_search = false);
    rt.frame(0.016);
    // Closing search preserves the first match as the scroll anchor.
    assert!(rt.find("queue-number-64").is_some());
    assert!(rt.find("queue-number-127").is_none());
}

#[derive(Copy, Clone)]
pub(super) enum ProfileState {
    Loading,
    Ready(i8, [i8; 10]),
    Failed,
}

fn profile_controls(s: &State, i: usize, revision: &'static str, l: Layout, t: &Strings) -> El {
    let profile = s
        .pages
        .profile
        .filter(|(id, _)| *id == i)
        .map(|(_, state)| state);
    match profile {
        Some(ProfileState::Loading) => note(t.loading, l),
        Some(ProfileState::Ready(preamp, gains)) => {
            let values = gains
                .iter()
                .map(|g| format!("{g:+}"))
                .collect::<Vec<_>>()
                .join("  ");
            col()
                .gap(8.)
                .child(note(&format!("{} {preamp:+} dB\n{values} dB", t.preamp), l))
                .child(action("apply-eq", t.profile_actions[1], l).on_press(
                    move |s: &mut State, tx: &mut Tx| {
                        s.settings.gains = gains;
                        s.settings.preamp = preamp;
                        s.save_settings();
                        s.show(Route::Eq, tx);
                    },
                ))
        }
        _ => {
            let label = t.profile_actions[if profile.is_some() { 2 } else { 0 }];
            action("download-eq", label, l).on_press(move |s: &mut State| {
                let Some(handle) = s.handle.clone() else {
                    return;
                };
                s.pages.profile = Some((i, ProfileState::Loading));
                std::thread::spawn(move || {
                    let value = girabrani_platform::autoeq(revision, catalog()[i].2)
                        .map_or(ProfileState::Failed, |(preamp, gains)| {
                            ProfileState::Ready(preamp, gains)
                        });
                    handle.update(move |s, _| {
                        if matches!(s.pages.profile, Some((id, ProfileState::Loading)) if id == i) {
                            s.pages.profile = Some((i, value));
                        }
                    });
                });
            })
        }
    }
}

#[derive(PartialEq)]
struct MembershipStamp {
    track: usize,
    lists: usize,
    catalog: u64,
    composers: u64,
    years: u64,
    favorites: u64,
    ratings: u64,
    plays: u64,
    filter: girabrani_library::LibraryFilter,
}

pub(super) struct TrackPlaylists {
    stamp: MembershipStamp,
    indices: Vec<usize>,
}

fn track_playlists(s: &State, track: usize, l: Layout, t: &Strings) -> El {
    // Resolve smart lists once per visit, unless playback or the library changes.
    let stamp = MembershipStamp {
        track,
        lists: s.pages.lists.len(),
        catalog: s.catalog.revision(),
        composers: s.pages.composers.revision(),
        years: s.pages.years.revision(),
        favorites: s.favorites.revision(),
        ratings: s.ratings.revision(),
        plays: s.play_counts.revision(),
        filter: s.settings.filter,
    };
    let mut cache = s.pages.track_playlists.borrow_mut();
    if cache.as_ref().is_some_and(|held| held.stamp != stamp) {
        *cache = None;
    }
    let matches = cache.get_or_insert_with(|| {
        let mut indices = Vec::new();
        for (index, list) in s.pages.lists.iter().enumerate() {
            let included = if list.rule.is_some() {
                s.playlist_ids(list).contains(&track)
            } else {
                list.tracks.contains(&track)
            };
            if included {
                indices.push(index);
            }
        }
        TrackPlaylists { stamp, indices }
    });
    if matches.indices.is_empty() {
        return note(t.no_track_playlists, l).key("no-track-playlists");
    }
    let mut rows = Vec::new();
    for &index in &matches.indices {
        let list = &s.pages.lists[index];
        let (symbol, kind) = if list.rule.is_some() {
            (&STATS, t.smart)
        } else {
            (&player::LIST, t.playlist)
        };
        let button = row().key(format!("track-playlist-{index}")).on_press(
            move |s: &mut State, tx: &mut Tx| {
                // A collection sits below the expanded player, unlike track information.
                if s.player.open {
                    s.pages.player_returns.push(s.pages.stack.len());
                    s.player.open = false;
                }
                s.show(Route::List(index), tx);
            },
        );
        rows.push(
            command(button, symbol, &list.name, l)
                .label(format!("{}, {kind}", list.name))
                .child(rune::icon(&library::CHEVRON, 16.).color(l.secondary)),
        );
    }
    col()
        .w_full()
        .gap(6.)
        .child(section(t.track_playlists, l))
        .child(commands(rows, l))
}

/// A short value sits opposite its label. When the pair cannot fit, let the
/// value use a line of its own, including long file names and enlarged text.
pub(super) fn audio_detail(name: &str, value: &str, linked: bool, l: Layout, width: f32) -> El {
    let ink = if linked { l.accent } else { l.primary };
    let available = width / fact_columns(l, width) as f32 - 32. - if linked { 24. } else { 0. };
    let measure = |text, size, weight| {
        let font = l.home_font(rune::TextStyle::new(size * l.scale, weight));
        rune::text::measure(text, &[], font, None).0.ceil()
    };
    let label = l.preference_label(name, 14., 490., l.secondary);
    let amount = l.preference_label(value, 16., 600., ink);
    let pair = if measure(name, 14., 490.) + 12. + measure(value, 16., 600.) <= available {
        row()
            .center_y()
            .gap(12.)
            .child(label.grow(1.))
            .child(amount)
    } else {
        col().gap(4.).child(label).child(amount)
    };
    row()
        .w_full()
        .min_h(if linked { 56. } else { 48. })
        .center_y()
        .px(16.)
        .py(8.)
        .gap(8.)
        .radius(12.)
        .child(pair.min_w(0.).grow(1.))
        .children(linked.then(|| rune::icon(&library::CHEVRON, 16.).color(l.secondary)))
}

fn file_details(s: &State, i: usize, l: Layout, t: &Strings, summary: bool, width: f32) -> El {
    let mut rows = Vec::new();
    let mut field = |name: &str, value: &str, route: Option<Route>| {
        if value.is_empty() {
            return;
        }
        let mut item = audio_detail(name, value, route.is_some(), l, width);
        if let Some(route) = route {
            item = item
                .key(format!("file-{route:?}"))
                .role("button")
                .focusable(true)
                .press_on_return()
                .label(format!("{name}, {value}"))
                .hover_fill(l.primary.alpha(0.06))
                .press_fill(l.accent.alpha(0.12))
                .on_press(move |s: &mut State, tx: &mut Tx| s.show(route, tx));
        }
        rows.push(item);
    };
    if !summary {
        field(t.title, &s.catalog.tracks()[i].title, None);
    }
    field(
        t.artist,
        t.artist_name(s.catalog.artist(i)),
        Some(Route::Group(5, i)),
    );
    field(t.album, library::track_album(i), Some(Route::Release(i)));
    if summary {
        return facts(rows, l, width);
    }
    let local = girabrani_library::local_track(i);
    if let Some(track) = local {
        if let Some(artist) = &track.album_artist {
            field(t.album_artist, artist, Some(Route::Group(0, i)));
        }
        if let Some(genre) = &track.genre {
            field(t.genre, genre, Some(Route::Group(4, i)));
        }
    }
    field(t.composer, &s.pages.composers[i], Some(Route::Group(2, i)));
    field(t.year, &s.pages.years[i], Some(Route::Group(1, i)));
    if let Some(track) = local {
        if let Some(disc) = track.disc {
            field(t.disc, &disc.to_string(), None);
        }
        if let Some(number) = track.number {
            field(t.track_number, &number.to_string(), None);
        }
        if let Some(folder) = track.path.parent().and_then(|p| p.file_name()) {
            field(
                t.folder,
                &folder.to_string_lossy(),
                Some(Route::Group(3, i)),
            );
        }
        if let Some(name) = track.path.file_name() {
            field(t.file_name, &name.to_string_lossy(), None);
        }
    }
    field(t.audio_format, t.track_quality(i), None);
    if let Some(track) = local {
        field(t.channel_mode, &t.channel_info(track), None);
    }
    field(t.duration, &player::time(duration_ms(i) / 1000), None);
    facts(rows, l, width)
}

#[cfg(test)]
#[test]
fn narrow_track_shortcuts_and_file_links_fit_large_text() {
    for style in [
        crate::Style::Liquid,
        crate::Style::Material,
        crate::Style::Miuix,
    ] {
        let mut rt = crate::tests::album_runtime(320., 1200., 2.);
        rt.update(move |s, tx| {
            s.style = style;
            s.settings.language = 1;
            s.favorites[1] = true;
            s.show(Route::Track(1), tx);
        });
        rt.frame(0.016);
        let mut bottom = 0.;
        for key in ["track-favorite", "add-to-list", "pin", "page-Eq"] {
            let [x, y, w, h] = rt.presented(key).unwrap().0;
            assert!(
                y >= bottom && x >= 0. && x + w <= 320.5 && h >= 48.,
                "{style:?}: {key}"
            );
            bottom = y + h;
        }
        crate::tests::tap(&mut rt, "track-favorite");
        assert!(!rt.state.favorites[1]);
        rt.update(|s, tx| s.show(Route::AudioFile(1), tx));
        rt.frame(0.016);
        let key = "file-Release(1)";
        let [x, y, w, h] = rt.presented(key).unwrap().0;
        let elements = rt.elements();
        let labels = elements
            .iter()
            .filter(|e| e.path.contains(key) && e.text.is_some());
        assert_eq!(labels.clone().count(), 2);
        for label in labels {
            let [left, top, width, height] = label.rect;
            assert!(left >= x - 0.5 && left + width <= x + w + 0.5);
            assert!(top >= y - 0.5 && top + height <= y + h + 0.5);
        }
    }
}

fn show_welcome(s: &mut State, tx: &mut Tx) {
    tx.instant();
    tx.blur();
    #[cfg(any(
        target_os = "ios",
        target_os = "android",
        target_env = "ohos",
        feature = "capture"
    ))]
    if !s.pages.import.busy() {
        s.pages.import = super::imports::Progress::Idle;
    }
    s.welcome = Some(crate::welcome::Step::Intro);
}

const CODE: rune::Icon = rune::Icon {
    name: "repository-code",
    view: 24.,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" d="m7 7-5 5 5 5m10-10 5 5-5 5M14 4l-4 16"/>"#,
};

fn about_header(l: Layout, width: f32) -> El {
    let version = concat!("v", env!("CARGO_PKG_VERSION"));
    if l.style != crate::Style::Liquid {
        return col()
            .w_full()
            .center()
            .gap(8.)
            .pt(12.)
            .child(crate::branded_record(
                if width < 400. { 104. } else { 144. },
                false,
            ))
            .child(l.preference_label("Girabrani", 30., 800., l.primary))
            .child(l.preference_label(version, 15., 560., l.secondary));
    }

    let side = (width * 0.62).min(316.);
    let height = (side * 0.68).clamp(128., 196.);
    let size = (width * 0.095 / l.scale).min(46.);
    let mut sleeve = col()
        .key("about-sleeve")
        .w_full()
        .min_h(height)
        .clip_rounded(l.tokens().group_radius)
        .continuous_corners()
        .gradient(
            l.background.mix(l.accent, 0.19),
            l.background.mix(l.accent, 0.06),
        )
        .border_gradient(1., l.primary.alpha(0.16), l.primary.alpha(0.04));
    if width >= 260. {
        sleeve =
            sleeve.child(blank_record(side, l).absolute(width - side * 0.72, (height - side) / 2.));
    }
    sleeve.child(
        col()
            .w_full()
            .min_h(height)
            .center()
            .px(20.)
            .gap(4.)
            .child(
                l.preference_label("Girabrani", size, 790., l.primary)
                    .w_full(),
            )
            .child(l.preference_label(version, 16., 560., l.secondary).w_full()),
    )
}

fn about(s: &State, l: Layout, t: &Strings, width: f32) -> El {
    let expanded = s.pages.licenses_open;
    let chevron = || rune::icon(&library::CHEVRON, 16.).color(l.secondary);
    let welcome = command(
        row().key("show-welcome").on_press(show_welcome),
        &HEADPHONES,
        t.show_welcome,
        l,
    )
    .child(chevron());
    let github = command(
        row()
            .key("repository")
            .href("https://github.com/cmdr-chara/Girabrani"),
        &CODE,
        "GitHub",
        l,
    )
    .child(rune::icon(&services::videos::EXTERNAL, 16.).color(l.secondary));
    let licenses = command(
        row()
            .key("about-licenses")
            .on_press(|s: &mut State, _: &mut Tx| {
                s.pages.licenses_open = !s.pages.licenses_open;
            }),
        &INFO,
        t.licenses,
        l,
    )
    .child(chevron().rotate(if expanded {
        std::f32::consts::FRAC_PI_2
    } else {
        0.
    }));
    let liquid = l.style == crate::Style::Liquid;
    let limit = if liquid { 584. } else { 500. };
    let updates = super::updates::panel(s, l, t);
    let mut body = col()
        .w_full()
        .max_w(limit)
        .self_center()
        .gap(if liquid { 14. } else { 20. })
        .child(about_header(l, width.min(limit)))
        .child(if liquid {
            updates.w_full()
        } else {
            updates.max_w(320.).self_center()
        })
        .child(l.settings_group(vec![welcome, github, licenses], 51.));
    if expanded {
        body = body
            .child(
                entry("app-license", "Girabrani Source-Available License 1.0", l)
                    .href("https://github.com/cmdr-chara/Girabrani/blob/determination/LICENSE"),
            )
            .child(section("AutoEq", l))
            .child(note(NOTICE, l))
            .child(note(LICENSE, l))
            .child(section("Lindera · IPADIC", l))
            .child(note(DICTIONARY_NOTICE, l));
    }
    body
}

pub(super) fn content(s: &State, r: Route, l: Layout, t: &Strings, width: f32) -> El {
    use Route::*;
    let body = col().w_full().gap(10.);
    match r {
        Home => crate::home_order::editor(s, l, t),
        Library if s.catalog.tracks().is_empty() => body
            .child(note(t.empty_library, l))
            .child(routes(l, t, &[Backup])),
        Library if girabrani_library::local_count() > 0 => body
            .child(section(
                &library::song_count(girabrani_library::local_count(), t),
                l,
            ))
            .child(routes(
                l,
                t,
                &[
                    Folders,
                    Facets(4),
                    Duplicates,
                    Tags(None),
                    Artwork(None),
                    Backup,
                ],
            )),
        Library => body.child(section(library::ALBUM_TITLE, l)).child(routes(
            l,
            t,
            &[Folders, Duplicates, Tags(None), Artwork(None), Backup],
        )),
        Queue => queue(s, l, t, width),
        Backup => backup(s, l, t),
        Visual if s.catalog.tracks().is_empty() => body.child(note(t.empty_library, l)),
        Visual => waveform(s, l, t, width),
        AutoEq => autoeq(s, l, t),
        Profile(i) => {
            let (name, source, path) = catalog()[i];
            let revision = CATALOG
                .lines()
                .next()
                .unwrap_or_default()
                .trim_start_matches("# revision=");
            let body = body.child(section(name, l)).child(note(source, l)).child(
                entry("source", "GitHub · AutoEQ", l).href(format!(
                    "https://github.com/jaakkopasanen/AutoEq/tree/{revision}/results/{path}"
                )),
            );
            body.child(profile_controls(s, i, revision, l, t))
        }
        Info(i) => {
            let duration = player::time(duration_ms(i) / 1000);
            let details = format!("{} · {duration}", t.track_quality(i));
            let badge = l
                .preference_label(&details, 14., 500., l.secondary)
                .shrink()
                .min_w(0.);
            about_song(s, i, l, width, Some(badge), |width| {
                body.child(file_details(s, i, l, t, true, width))
                    .child(routes(l, t, &[AudioFile(i), Processing, Output]))
                    .child(track_playlists(s, i, l, t))
            })
        }
        AudioFile(i) => about_song(s, i, l, width, None, |width| {
            let edit = link(Tags(Some(i)), l, t).key("edit-file-tags");
            body.child(file_details(s, i, l, t, false, width))
                .child(commands(vec![edit], l))
        }),
        Processing => {
            let body = body.child(section("PCM 2.0", l));
            let body = body.child(l.settings_group(
                effects(s, l, t).into_iter().map(|(_, item)| item).collect(),
                16.,
            ));
            body.child(routes(l, t, &[Eq, AutoEq, Visual]))
        }
        #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
        OutputRate => rate_picker(s, l, t),
        Output => {
            let backend = if cfg!(target_os = "android") {
                "Media3"
            } else if cfg!(target_os = "ios") {
                "AVFoundation"
            } else {
                "CPAL"
            };
            let body = body
                .child(section(t.audio_format, l))
                .child(note(
                    if s.catalog.tracks().is_empty() {
                        t.empty_library
                    } else if s.status == girabrani_platform::Status::Failed {
                        t.failed
                    } else {
                        t.track_quality(s.selected)
                    },
                    l,
                ))
                .child(section(&format!("{} · {backend}", t.device), l));
            #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
            let body = {
                let devices = s.pages.devices.as_deref().unwrap_or_default();
                let mut body = body;
                if let Some(active) = s.output.as_ref().and_then(|output| output.active_route()) {
                    body = body.child(note(&active, l));
                }
                if s.pages.devices.is_none() {
                    body = body.child(note(t.loading, l));
                } else if devices.is_empty() {
                    body = body.child(note(t.output_choices[2], l));
                }
                if let Some(saved) = &s.settings.device
                    && s.pages.devices.is_some()
                    && !devices.iter().any(|device| device.name == *saved)
                {
                    body = body.child(note(&format!("{saved} · {}", t.failed), l));
                }
                let default_label = match &s.system_device {
                    Some(name) => format!("{} · {name}", t.output_choices[0]),
                    None => t.output_choices[0].to_owned(),
                };
                let choices = std::iter::once(None)
                    .chain(devices.iter().map(|device| Some(device.name.clone())))
                    .enumerate()
                    .map(|(i, name)| {
                        let selected = s.settings.device == name;
                        entry(
                            &format!("output-{i}"),
                            name.as_deref().unwrap_or(&default_label),
                            l,
                        )
                        .role("radio")
                        .checked(selected)
                        .child(l.radio(selected))
                        .on_press(move |s: &mut State| s.choose_device(name.clone()))
                    })
                    .collect();
                body = body.child(l.settings_group(choices, 16.));
                if let Some(device) = s.selected_output() {
                    let label = rate_label(s.output_rate(), device, t);
                    body = body
                        .child(section(t.sample_rate, l))
                        .child(
                            l.settings_group(vec![OutputRate.named("output-rate", &label, l)], 16.),
                        )
                        .child(note(t.output_eq, l));
                }
                body.child(
                    action("refresh-devices", t.output_choices[1], l)
                        .on_press(State::refresh_outputs),
                )
            };
            #[cfg(any(target_os = "ios", target_os = "android", target_env = "ohos"))]
            let body = body.child(note(&format!("USB · {}", t.not_connected), l));
            body.child(routes(l, t, &[Eq]))
        }
        About => about(s, l, t, width),
        Online(index) => covers::page(s, index, l, t, width),
        _ => unreachable!(),
    }
}

#[test]
fn skips_only_the_silence_under_the_playhead() {
    let pauses = [(0, 350), (1000, 1500)];
    assert_eq!(silence_target(&pauses, 0, 2000), Some(350));
    assert_eq!(silence_target(&pauses, 350, 2000), None);
    assert_eq!(silence_target(&pauses, 999, 2000), None);
    assert_eq!(silence_target(&pauses, 1000, 2000), Some(1500));
    assert_eq!(silence_target(&pauses, 1499, 2000), Some(1500));
    assert_eq!(silence_target(&pauses, 1500, 2000), None);
}

#[test]
fn silence_skip_stays_short_of_the_track_or_loop_end() {
    let pauses = [(1000, 1500)];
    assert_eq!(silence_target(&pauses, 1200, 1300), None);
    assert_eq!(silence_target(&pauses, 1200, 1500), None);
    assert_eq!(silence_target(&pauses, 1200, 1501), Some(1500));
}
