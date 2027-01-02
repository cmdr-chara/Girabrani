//! Home and Search share a source, not the player's queue.
use super::*;
use crate::{Style, Tab, navigation::SEARCH, search::Filter};
use girabrani_platform::services::{AccountError, CatalogHit, VideoFeed, VideoPage};
use girabrani_platform::services::{public_apple_search, public_youtube_search};
use rune::Color;
use std::sync::Arc;

pub(crate) mod youtube_home;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Source {
    #[default]
    Local,
    Online(Service),
    Mixed,
}

impl Source {
    fn services(self) -> &'static [Service] {
        match self {
            Self::Local => &[],
            Self::Mixed => &[Service::YouTube, Service::Apple],
            Self::Online(Service::YouTube) => &[Service::YouTube],
            Self::Online(Service::Apple) => &[Service::Apple],
            Self::Online(Service::Tidal) => &[Service::Tidal],
        }
    }

    fn name(self, t: &Strings) -> &'static str {
        match self {
            Self::Local => t.local_source,
            Self::Mixed => t.mixed_source,
            Self::Online(service) => service.name(),
        }
    }
}

#[derive(Default)]
pub(crate) struct Sources {
    selected: Source,
    picker: bool,
    request: Option<Arc<()>>,
    term: String,
    groups: Vec<Group>,
    pub(super) youtube: videos::Browser,
    link: Option<String>,
}

struct Group {
    service: Service,
    images: Vec<Option<art::Sleeve>>,
    results: Option<Result<Vec<CatalogHit>, AccountError>>,
    preferred: Vec<usize>,
    expanded: bool,
}

impl Sources {
    pub(crate) fn local_only(&self) -> bool {
        self.selected == Source::Local
    }

    pub(crate) fn youtube_only(&self) -> bool {
        self.selected == Source::Online(Service::YouTube)
    }

    pub(crate) fn includes_local(&self) -> bool {
        !matches!(self.selected, Source::Online(_))
    }

    pub(crate) fn close_picker(&mut self) {
        self.picker = false;
    }

    pub(crate) fn reset_results(&mut self) {
        *self = Self {
            selected: self.selected,
            ..Default::default()
        };
    }

    pub(super) fn current_link(&self) -> Option<&str> {
        self.link.as_deref()
    }

    fn busy(&self) -> bool {
        self.groups.iter().any(|g| g.results.is_none())
    }
}

fn choose(s: &mut State, tx: &mut Tx, source: Source) {
    let sources = &mut s.pages.sources;
    sources.close_picker();
    if sources.selected != source {
        sources.selected = source;
        sources.reset_results();
        s.search_filter = Filter::All;
        s.scroll_positions[Tab::Home as usize] = 0.;
        s.scroll_positions[Tab::Search as usize] = 0.;
    }
    tx.blur();
    tx.scroll_to_instant("viewport", 0., 0.);
}

pub(super) fn search_service(s: &mut State, tx: &mut Tx, service: Service) {
    s.close_settings();
    s.pages.clear();
    choose(s, tx, Source::Online(service));
    s.search_filter = Filter::All;
    Tab::Search.select(s, tx);
}

fn picker(s: &State, l: Layout, t: &Strings) -> El {
    let selected = s.pages.sources.selected;
    let mut options = vec![];
    for source in [
        Source::Local,
        Source::Mixed,
        Source::Online(Service::YouTube),
        Source::Online(Service::Apple),
        Source::Online(Service::Tidal),
    ] {
        let active = source == selected;
        let title = source.name(t);
        let item = row()
            .key(format!("source-{source:?}"))
            .w_full()
            .min_h(48.)
            .role("radio")
            .checked(active)
            .label(title)
            .focusable(true)
            .press_on_return()
            .center_y()
            .px(14.)
            .gap(8.)
            .radius(16.)
            .fill(if active {
                l.accent.alpha(0.10)
            } else {
                Color::TRANSPARENT
            })
            .press_fill(l.accent.alpha(0.17))
            .on_press(move |s: &mut State, tx: &mut Tx| choose(s, tx, source))
            .child(l.home_label(title, 16., 540., l.primary).min_w(0.).grow(1.))
            .children(active.then(|| rune::icon(&crate::look::CHECK, 18.).color(l.accent)));
        options.push(item);
    }
    commands(options, l)
}

pub(crate) fn source_button(s: &State, l: Layout, t: &Strings, width: f32, heading: bool) -> El {
    let src = &s.pages.sources;
    let compact = heading && width < 340. * l.scale;
    let name = src.selected.name(t);
    let beside_title = heading && (src.includes_local() || s.tab == Tab::Search);
    let toggle = row()
        .key("source-picker")
        .role("button")
        .focusable(true)
        .tab_always(heading)
        .press_on_return()
        .label(format!("{}: {name}", t.source))
        .min_h(44.)
        .min_w(0.)
        .center_y()
        .gap(8.)
        .radius(source_radius(l))
        .expanded(src.picker)
        .on_press(|s: &mut State, tx: &mut Tx| {
            s.pages.sources.picker ^= true;
            if s.pages.sources.picker && (s.pages.sources.includes_local() || s.tab == Tab::Search)
            {
                tx.scroll_to_instant("viewport", 0., 0.);
            }
            tx.blur();
        });
    let toggle = if beside_title {
        // The entire heading remains tappable. Only the source and its chevron
        // receive feedback, even if the title column fills a desktop window.
        toggle
            .press_group()
            .gap(2.)
            .shrink()
            .flex_wrap()
            .child(l.home_page_title(s.tab.title(t)).key("source-title"))
    } else if heading {
        let size = if compact { 18. } else { 24. };
        toggle
            .shrink()
            .press_fill(l.accent.alpha(0.14))
            .child(l.home_label(name, size, 640., l.primary).min_w(0.))
    } else {
        toggle
            .gap(6.)
            .px(6.)
            .hover_fill(l.primary.alpha(0.06))
            .press_fill(l.accent.alpha(0.14))
            .child(l.home_label(name, 15., 540., l.secondary).min_w(0.))
    };
    const CHEVRON_DOWN: rune::Icon = rune::Icon {
        name: "source-chevron-down",
        view: 24.0,
        body: r#"<path d="M5 9l7 7 7-7" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="2" fill="none"/>"#,
    };
    const CHEVRON_UP: rune::Icon = rune::Icon {
        name: "source-chevron-up",
        view: 24.0,
        body: r#"<path d="M5 15l7-7 7 7" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="2" fill="none"/>"#,
    };
    let chevron = rune::icon(
        if src.picker {
            &CHEVRON_UP
        } else {
            &CHEVRON_DOWN
        },
        12.,
    )
    .color(if src.picker { l.accent } else { l.secondary });
    if beside_title {
        toggle.child(
            row()
                .key("source-name")
                .group_press()
                .radius(source_radius(l).min(16.))
                .px(7.)
                .min_h(32.)
                .gap(5.)
                .min_w(0.)
                .center_y()
                .fill(if src.picker {
                    l.accent.alpha(0.12)
                } else {
                    Color::TRANSPARENT
                })
                .press_fill(l.accent.alpha(0.20))
                .child(
                    l.home_label(
                        name,
                        15.,
                        540.,
                        if src.picker { l.accent } else { l.secondary },
                    )
                    .min_w(0.)
                    .truncate(),
                )
                .child(chevron),
        )
    } else {
        toggle.child(chevron)
    }
}

fn source_radius(l: Layout) -> f32 {
    match l.style {
        Style::Liquid => 24.,
        Style::Material => 16.,
        Style::Miuix => 12.,
    }
}

pub(crate) fn panel(
    s: &State,
    l: Layout,
    t: &Strings,
    width: f32,
    settings: Option<El>,
    short: bool,
) -> Option<El> {
    let src = &s.pages.sources;
    let selected = src.selected;
    let search = s.tab == Tab::Search;
    let music_home = !search && src.youtube_only();
    let mixed_home = !search && selected == Source::Mixed;
    let compact = music_home && width < 340. * l.scale;
    // Local results and lyrics need no extra row below the search field.
    let online = !src.local_only() && (!search || s.search_filter != Filter::Lyrics);
    if !online && !src.picker {
        return None;
    }
    // With no connected services Mixed has exactly the local shelves.
    // Its source selector and the Search tab already live outside the list.
    if mixed_home
        && !src.picker
        && !selected.services().iter().any(|&service| {
            s.pages.accounts.get(service).is_some()
                || s.pages
                    .accounts
                    .shelves
                    .iter()
                    .any(|shelf| shelf.service == service)
        })
    {
        return None;
    }
    let radius = source_radius(l);
    let term = s.search_query.text.trim();
    let youtube_link = cfg!(youtube_player)
        && search
        && src.youtube_only()
        && Stream::parse(term).is_some_and(|stream| stream.youtube_id().is_some());
    let show_action = !youtube_link
        && !src.picker
        && (!search
            || (!term.is_empty()
                && selected.services().iter().any(|service| {
                    s.pages
                        .accounts
                        .shelves
                        .iter()
                        .any(|p| p.service == *service)
                        || service.public_search_configured()
                })));
    let mut body = col()
        .key(if src.picker {
            "source-options"
        } else {
            "source-content"
        })
        .w_full()
        .gap(if short { 4. } else { 8. })
        .px(6.)
        .pb(12.);
    if !mixed_home && ((!search && online) || show_action) {
        let mut bar = row()
            .w_full()
            .center_y()
            .gap(if compact { 2. } else { 8. })
            .children((!search).then(|| source_button(s, l, t, width, music_home)))
            .child(el().grow(1.));
        if show_action {
            let title = if search {
                t.search_online
            } else {
                t.search_short
            };
            let mut go = row()
                .key("source-search")
                .role("button")
                .label(title)
                .focusable(true)
                .tab_always(music_home)
                .press_on_return()
                .min_h(44.)
                .min_w(44.)
                .center()
                .disabled(search && src.busy())
                .radius(radius)
                .gap(6.)
                .press_fill(l.accent.alpha(0.14))
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    if search {
                        submit(s, tx);
                    } else {
                        Tab::Search.select(s, tx);
                    }
                })
                .child(rune::icon(&SEARCH, 19.).color(l.accent));
            if width > 350. * l.scale || selected == Source::Mixed {
                go = go.child(l.home_label(title, 15., 560., l.accent));
            }
            bar = bar.child(go);
        }
        body = body.child(bar.children(settings));
    }
    if src.picker {
        return Some(body.child(picker(s, l, t)).child(note(t.mixed_hint, l)));
    }
    if s.pages.services.failed && src.link.is_some() {
        body = body.child(note(t.service_failed, l));
    }
    if youtube_link {
        return Some(body.child(action("youtube-link-play", t.embed_player, l).on_press(submit)));
    }
    let submitted = search && !term.is_empty() && src.term == term;
    if submitted && selected == Source::Mixed {
        body = body.children(preferred(s, l, t));
    }
    for &service in selected.services() {
        let group = src
            .groups
            .iter()
            .find(|g| submitted && g.service == service);
        let shelf = s
            .pages
            .accounts
            .shelves
            .iter()
            .find(|shelf| shelf.service == service);
        let guest = shelf.is_none() && s.pages.accounts.get(service).is_none();
        if selected == Source::Mixed && !search && guest {
            continue;
        }
        let action = if guest {
            t.connect
        } else if group.is_some() {
            t.playlists
        } else if shelf.is_some() {
            t.show_all
        } else {
            t.connect
        };
        let title = if selected == Source::Mixed || shelf.is_none() && group.is_none() {
            service.name()
        } else if group.is_some() {
            t.tracks
        } else {
            t.playlists
        };
        let heading = row()
            .key(format!("source-account-{service:?}"))
            .w_full()
            .min_h(44.)
            .focusable(true)
            .tab_always(music_home)
            .press_on_return()
            .role("button")
            .center_y()
            .gap(6.)
            .label(format!("{} · {action}", service.name()))
            .on_press(move |s: &mut State, tx: &mut Tx| s.show(Route::Account(service), tx))
            .child(l.home_title(title).min_w(0.).grow(1.))
            .child(l.home_label(action, 14., 510., l.accent).min_w(0.))
            .child(rune::icon(&library::CHEVRON, 12.).color(l.accent));
        if guest && group.is_none() {
            let description = if service.public_search_configured() {
                t.guest_search
            } else {
                t.guest_web
            };
            if music_home {
                body = body
                    .child(
                        col()
                            .w_full()
                            .padding(16.)
                            .gap(12.)
                            .radius(l.tokens().group_radius)
                            .fill(l.home_surface())
                            .child(
                                l.preference_label(description, 15., 460., l.secondary)
                                    .w_full(),
                            )
                            .child(
                                l.playlist_action(&library::NOTE, t.connect)
                                    .key("source-account-YouTube")
                                    .press_on_return()
                                    .on_press(|s: &mut State, tx: &mut Tx| {
                                        s.show(Route::Account(Service::YouTube), tx)
                                    }),
                            )
                            .child(
                                l.playlist_action(&videos::EXTERNAL, t.shared_link)
                                    .key("youtube-shared-link")
                                    .press_on_return()
                                    .on_press(|s: &mut State, tx: &mut Tx| {
                                        s.show(Route::Services, tx)
                                    }),
                            ),
                    )
                    .child(accounts::web_library(l, t))
                    .child(youtube_home::recent(s, l, t));
                continue;
            }
            let mut card = col()
                .w_full()
                .px(16.)
                .py(16.)
                .gap(8.)
                .radius(radius)
                .fill(if l.style == Style::Miuix {
                    l.surface()
                } else {
                    l.accent.alpha(0.09)
                })
                .child(heading);
            if !search || term.is_empty() {
                card = card.child(
                    l.preference_label(description, 15., 460., l.secondary)
                        .w_full(),
                );
            }
            if service == Service::Apple && selected != Source::Mixed {
                card = card.child(
                    l.preference_label(t.apple_preview, 14., 460., l.secondary)
                        .w_full(),
                );
            }
            if search && let Some(web) = web_action(service, term, l, t) {
                card = card.child(web);
            }
            body = body.child(card);
            continue;
        }
        if music_home {
            body = body.child(youtube_home::sections(s, l, t, width, short));
            if !s.pages.youtube_home.show_playlists(s) {
                continue;
            }
        }
        body = body.child(heading);
        if let Some(group) = group {
            if guest && service == Service::Apple && selected != Source::Mixed {
                body = body.child(note(t.apple_preview, l));
            }
            body = body.child(results(src, group, l, t, width));
            if matches!(group.results, Some(Err(_))) {
                body = body.children(web_action(service, term, l, t));
            }
        } else if let Some(shelf) = shelf
            && (!search || term.is_empty())
        {
            let mut links = Vec::new();
            let tile = |name: &str, cover: Option<&art::Sleeve>, icon: &'static rune::Icon| {
                if music_home {
                    l.image_shortcut(name, cover.map(|c| c.palette), |side, _| {
                        service_cover(l, cover, side, icon)
                    })
                    .tab_always(true)
                } else if l.style == Style::Liquid {
                    l.tall_card(
                        name,
                        service.name(),
                        cover.map(|c| (&c.pixels, c.palette)),
                        width + 32.,
                        icon,
                    )
                } else {
                    l.image_shortcut(name, cover.map(|c| c.palette), |side, radius| {
                        cover_image(l, cover, side, radius, icon)
                    })
                }
                .press_on_return()
            };
            if service == Service::YouTube {
                links.push(
                    tile(t.youtube_likes, None, &player::HEART_FILLED)
                        .key("source-liked")
                        .role("button")
                        .focusable(true)
                        .label(t.youtube_likes)
                        .on_press(videos::liked),
                );
            }
            for (i, (name, image)) in shelf
                .items
                .iter()
                .take(if selected == Source::Mixed { 2 } else { 6 })
                .enumerate()
            {
                links.push(
                    tile(name, image.as_ref(), &player::LIST)
                        .key(format!("source-list-{service:?}-{i}"))
                        .role("button")
                        .focusable(true)
                        .label(name.as_str())
                        .on_press(move |s: &mut State, tx: &mut Tx| {
                            if service == Service::YouTube {
                                videos::playlist(s, tx, i);
                            } else {
                                s.show(Route::Account(service), tx);
                                accounts::select(s, tx, Some(i), 0);
                            }
                        }),
                );
            }
            body = body.child(if links.is_empty() {
                note(t.account_empty, l)
            } else if l.style == Style::Liquid && !music_home {
                l.shelf(
                    row()
                        .key(format!("source-lists-{service:?}"))
                        .children(links),
                )
            } else {
                l.shortcuts(links, width)
            });
            if music_home && s.pages.youtube_home.playlists_only() {
                body = body
                    .child(
                        entry("youtube-create", t.youtube_private, l)
                            .tab_always(true)
                            .press_on_return()
                            .child(rune::icon(&crate::pages::ADD, 17.).color(l.accent))
                            .on_press(accounts::edits::create),
                    )
                    .child(accounts::web_library(l, t));
                if s.pages.services.failed {
                    body = body.child(note(t.service_failed, l));
                }
            }
        }
    }
    if selected == Source::Mixed {
        body = body.child(l.home_title(t.local_source).pt(8.));
    }
    Some(body)
}

fn web_action(service: Service, term: &str, l: Layout, t: &Strings) -> Option<El> {
    let url = service.web_search(term)?;
    let label = t.search_web.replace("%s", service.name());
    Some(
        row()
            .key(format!("source-web-{service:?}"))
            .role("button")
            .label(&label)
            .focusable(true)
            .press_on_return()
            .w_full()
            .min_h(48.)
            .center_y()
            .gap(8.)
            .press_fill(l.accent.alpha(0.12))
            .child(
                l.preference_label(&label, 16., 600., l.accent)
                    .grow(1.)
                    .min_w(0.),
            )
            .child(rune::icon(&videos::EXTERNAL, 18.).color(l.accent))
            .on_press(move |s: &mut State, tx: &mut Tx| {
                if s.search_filter == Filter::Lyrics
                    || service.web_search(&s.search_query.text).as_ref() != Some(&url)
                {
                    return;
                }
                tx.blur();
                s.pages.sources.link = Some(url.clone());
                let current = url.clone();
                s.pages.services.failed = tx
                    .open_url_redacted_then(&url, move |s: &mut State, result, _| {
                        if s.pages.sources.current_link() == Some(&current) {
                            s.pages.services.failed = result.is_err();
                        }
                    })
                    .is_err();
            }),
    )
}

fn youtube_hits(page: &VideoPage) -> Vec<CatalogHit> {
    page.videos
        .iter()
        .map(|v| CatalogHit {
            artwork: None,
            title: v.title.clone(),
            artist: v
                .channel
                .strip_suffix(" - Topic")
                .unwrap_or(&v.channel)
                .to_owned(),
            duration: v.duration,
            link: v
                .id
                .as_deref()
                .and_then(Stream::youtube_video)
                .map(|stream| stream.link().to_owned())
                .unwrap_or_default(),
        })
        .collect()
}

pub(crate) fn submit(s: &mut State, tx: &mut Tx) {
    tx.blur();
    tx.scroll_to_instant("viewport", 0., 0.);
    if s.pages.sources.includes_local() {
        s.remember_search();
    }
    let selected = s.pages.sources.selected;
    let term = s.search_query.text.trim();
    #[cfg(youtube_player)]
    if s.pages.sources.youtube_only()
        && s.search_filter != Filter::Lyrics
        && let Some(stream) = Stream::parse(term)
        && stream.youtube_id().is_some()
    {
        let link = stream.link().to_owned();
        s.pages.sources.link = Some(link.clone());
        return play_stream(s, tx, &link, Some(stream));
    }
    if term.is_empty()
        || selected == Source::Local
        || s.search_filter == Filter::Lyrics
        || s.pages.sources.busy()
    {
        return;
    }
    search(s, term.to_owned(), selected.services(), Catalog::Search);
}

#[derive(Clone, Copy, PartialEq)]
enum Catalog {
    Search,
    Artist,
}

impl Catalog {
    fn sources(self, pages: &mut Pages) -> &mut Sources {
        match self {
            Self::Search => &mut pages.sources,
            Self::Artist => &mut pages.artist_sources,
        }
    }
}

fn current(s: &State) -> Catalog {
    if s.tab == Tab::Library {
        Catalog::Artist
    } else {
        Catalog::Search
    }
}

fn artist_name(s: &State) -> Option<&'static str> {
    if s.settings.private_session {
        return None;
    }
    match s.collection {
        library::Page::Artist(name) | library::Page::AlbumArtist(name)
            if s.tab == Tab::Library && !matches!(name.trim(), "" | "—") =>
        {
            Some(name)
        }
        _ => None,
    }
}

pub(crate) fn load_artist(s: &mut State) {
    let Some(name) = artist_name(s) else { return };
    if s.pages.artist_sources.term != name {
        search(
            s,
            name.to_owned(),
            &[Service::YouTube, Service::Apple, Service::Tidal],
            Catalog::Artist,
        );
    }
}

pub(crate) fn artist_panel(s: &State, l: Layout, t: &Strings, width: f32) -> Option<El> {
    let src = &s.pages.artist_sources;
    if artist_name(s)? != src.term || src.groups.is_empty() || !s.query.text.trim().is_empty() {
        return None;
    }
    let mut panel = col().w_full().gap(12.).key("artist-streaming");
    if s.pages.services.failed && src.link.is_some() {
        panel = panel.child(note(t.service_failed, l));
    }
    for group in &src.groups {
        panel = panel
            .child(l.home_title(group.service.name()))
            .child(results(src, group, l, t, width));
    }
    Some(panel)
}

fn credited_to(credit: &str, artist: &str) -> bool {
    let name = artist.trim().to_lowercase();
    let credit = credit.trim().to_lowercase();
    !name.is_empty()
        && (credit == name
            || credit
                .strip_suffix("vevo")
                .is_some_and(|channel| channel.replace(' ', "") == name.replace(' ', ""))
            || credit
                .split([',', ';', '&'])
                .any(|part| part.trim() == name)
            || credit.split(" feat. ").any(|part| part.trim() == name))
}

fn search(s: &mut State, term: String, services: &[Service], catalog: Catalog) {
    let Some(handle) = &s.handle else {
        return;
    };
    let src = catalog.sources(&mut s.pages);
    src.reset_results();
    let request = Arc::new(());
    src.request = Some(request.clone());
    src.term = term.clone();
    let selected = src.selected;
    for &service in services {
        let account = s.pages.accounts.get(service).cloned();
        if account.is_none() && (catalog == Catalog::Artist || !service.public_search_configured())
        {
            continue;
        }
        catalog.sources(&mut s.pages).groups.push(Group {
            service,
            images: vec![],
            results: None,
            preferred: vec![],
            expanded: false,
        });
        let handle = handle.clone();
        let request = request.clone();
        let term = term.to_owned();
        std::thread::spawn(move || {
            let mut youtube = None;
            let mut result = match (service, account.as_ref()) {
                (Service::YouTube, user) => match user {
                    Some(user) => user.videos(&VideoFeed::Search(term.clone()), None),
                    None => public_youtube_search(term.clone()),
                }
                .map(|mut page| {
                    if catalog == Catalog::Artist {
                        page.videos.retain(|v| {
                            v.id.is_some()
                                && credited_to(v.channel.trim_end_matches(" - Topic"), &term)
                        });
                    }
                    let hits = youtube_hits(&page);
                    youtube = Some(Arc::new(page));
                    hits
                }),
                (Service::Apple, Some(user)) => user.apple_search(&term),
                (Service::Apple, None) => public_apple_search(&term),
                (Service::Tidal, Some(user)) => user.tidal_search(&term),
                (Service::Tidal, None) => return,
            };
            if catalog == Catalog::Artist
                && service != Service::YouTube
                && let Ok(hits) = &mut result
            {
                hits.retain(|hit| !hit.link.is_empty() && credited_to(&hit.artist, &term));
            }
            let preferred = if selected == Source::Mixed
                && let Ok(hits) = &result
            {
                local_matches(hits)
            } else {
                vec![]
            };
            let covers: Vec<_> = result
                .iter()
                .flatten()
                .map(|hit| hit.artwork.clone())
                .collect();
            drop(account);
            let active = Arc::downgrade(&request);
            let count = covers.len();
            let thumbnails = handle.clone();
            handle.update(move |s, _| {
                let src = catalog.sources(&mut s.pages);
                if !src
                    .request
                    .as_ref()
                    .is_some_and(|id| Arc::ptr_eq(id, &request))
                {
                    return;
                }
                let Some(group) = src.groups.iter_mut().find(|g| g.service == service) else {
                    return;
                };
                group.results = Some(result);
                group.images = vec![None; count];
                group.preferred = preferred;
                if let Some(page) = youtube {
                    src.youtube.images = vec![None; page.videos.len()];
                    src.youtube.page = Some(page.clone());
                    videos::thumbnails(thumbnails, page, true);
                }
            });
            for (i, url) in covers.iter().enumerate() {
                if active.strong_count() == 0 {
                    break;
                }
                let Some(bytes) = url.as_deref().and_then(|url| service.artwork(url)) else {
                    continue;
                };
                let Some(image) = art::Sleeve::decode(&bytes).map(art::Sleeve::new) else {
                    continue;
                };
                let source = active.clone();
                handle.update(move |s, _| {
                    let src = catalog.sources(&mut s.pages);
                    if src
                        .request
                        .as_ref()
                        .is_some_and(|r| source.ptr_eq(&Arc::downgrade(r)))
                        && let Some(group) = src.groups.iter_mut().find(|g| g.service == service)
                    {
                        group.images[i] = Some(image);
                    }
                });
            }
        });
    }
}

fn local_matches(hits: &[CatalogHit]) -> Vec<usize> {
    let rows: Vec<_> = hits
        .iter()
        .filter(|h| !h.link.is_empty())
        .map(|h| (h.title.clone(), h.artist.clone()))
        .collect();
    let (ids, _) = girabrani_library::playlist::match_tracks(&rows);
    ids.into_iter()
        .filter(|&id| {
            let Some(track) = girabrani_library::local_track(id) else {
                return false;
            };
            hits.iter().any(|h| {
                !h.link.is_empty()
                    && same_recording(h, &track.title, &track.artist, track.duration_ms)
            })
        })
        .collect()
}

fn same_recording(hit: &CatalogHit, title: &str, artist: &str, ms: u32) -> bool {
    !artist.trim().is_empty()
        && !title.trim().is_empty()
        && hit.artist.trim().to_lowercase() == artist.trim().to_lowercase()
        && hit.title.trim().to_lowercase() == title.trim().to_lowercase()
        && hit.duration.is_some_and(|seconds| {
            seconds > 0 && ms > 0 && seconds.saturating_mul(1000).abs_diff(ms.into()) <= 2000
        })
}

fn preferred(s: &State, l: Layout, t: &Strings) -> Option<El> {
    let mut ids = Vec::new();
    for &id in s.pages.sources.groups.iter().flat_map(|g| &g.preferred) {
        if id < s.catalog.tracks().len() && s.visible_in_library(id) && !ids.contains(&id) {
            ids.push(id);
        }
    }
    if ids.is_empty() {
        return None;
    }
    let mut rows = l.song_group();
    for (i, &id) in ids.iter().enumerate() {
        let queue = ids.clone();
        let item = crate::track_row(s, id, l)
            .key(format!("preferred-{id}"))
            .on_press(move |s: &mut State| s.select_track(id, Some(queue.clone())));
        rows = l.append_song(rows, i, item);
    }
    Some(
        col()
            .w_full()
            .child(l.home_title(t.local_source))
            .child(rows),
    )
}

pub(super) fn open_result(s: &mut State, tx: &mut Tx, service: Service, i: usize, external: bool) {
    let src = current(s).sources(&mut s.pages);
    let Some(hit) = src
        .groups
        .iter()
        .find(|g| g.service == service)
        .and_then(|g| g.results.as_ref()?.as_ref().ok()?.get(i))
    else {
        return;
    };
    let Some(mut stream) = Stream::parse(&hit.link) else {
        return;
    };
    let embedded = !external && PROVIDER_EMBEDS && service != Service::YouTube;
    if service == Service::YouTube {
        let Some(page) = src.youtube.page.clone() else {
            return;
        };
        let Some(v) = page.videos.get(i) else {
            return;
        };
        let Some(video) = v.id.as_deref().and_then(Stream::youtube_video) else {
            return;
        };
        stream = video;
        #[cfg(youtube_player)]
        if v.embeddable && !external {
            let images = src.youtube.images.clone();
            return videos::play_in_player(s, tx, page, i, images);
        }
    }
    let link = stream.link().to_owned();
    src.link = Some(link.clone());
    play_stream(s, tx, &link, embedded.then_some(stream));
}

fn results(src: &Sources, group: &Group, l: Layout, t: &Strings, width: f32) -> El {
    let service = group.service;
    let hits = match &group.results {
        None => return note(t.loading, l),
        Some(Err(error)) => {
            return note(
                match error {
                    AccountError::Unauthorized => t.account_failed,
                    AccountError::Quota if service == Service::YouTube => t.youtube_quota,
                    _ => t.catalog_error,
                },
                l,
            );
        }
        Some(Ok(hits)) if hits.is_empty() => return note(t.empty, l),
        Some(Ok(hits)) => hits,
    };
    let mixed = src.selected == Source::Mixed;
    let limit = if mixed && !group.expanded {
        2
    } else {
        hits.len()
    };
    let mut rows = l.song_group();
    let mut section = col().w_full().gap(10.);
    for (i, hit) in hits.iter().take(limit).enumerate() {
        let images = if service == Service::YouTube {
            &src.youtube.images
        } else {
            &group.images
        };
        let image = images.get(i).and_then(Option::as_ref);
        let video = src
            .youtube
            .page
            .as_ref()
            .filter(|_| service == Service::YouTube)
            .and_then(|page| page.videos.get(i));
        let line = if let Some(video) = video.filter(|_| i != 0 || hit.link.is_empty()) {
            videos::video_row(i, video, image.map(|c| &c.pixels), l, t, width, true)
        } else {
            let embedded = video.map_or(PROVIDER_EMBEDS, |v| cfg!(youtube_player) && v.embeddable);
            song_row(service, i, hit, image, l, t, (width, embedded))
        };
        if i == 0 {
            section = section.child(line);
        } else {
            rows = l.append_song(rows, i - 1, line);
        }
    }
    if mixed && hits.len() > 2 {
        let name = if group.expanded {
            t.show_less
        } else {
            t.show_all
        };
        rows = rows.child(
            entry(&format!("source-more-{service:?}"), name, l).on_press(move |s: &mut State| {
                if let Some(group) = s
                    .pages
                    .sources
                    .groups
                    .iter_mut()
                    .find(|g| g.service == service)
                {
                    group.expanded ^= true;
                }
            }),
        );
    }
    section.child(rows)
}

fn cover_image(
    l: Layout,
    image: Option<&art::Sleeve>,
    side: f32,
    radius: f32,
    symbol: &'static rune::Icon,
) -> El {
    let tile = el()
        .size(side, side)
        .clip_rounded(radius)
        .fill(l.accent.alpha(0.12))
        .center();
    match image {
        Some(cover) => tile.pixels_fit(&cover.pixels, rune::SurfaceFit::Fit),
        None => tile.child(rune::icon(symbol, side * 0.46).color(l.accent)),
    }
}

fn song_row(
    service: Service,
    i: usize,
    hit: &CatalogHit,
    image: Option<&art::Sleeve>,
    l: Layout,
    t: &Strings,
    (width, embedded): (f32, bool),
) -> El {
    let open = t.external_player.replace("%s", service.name());
    let label = if embedded { t.play } else { &open };
    let button = row()
        .key(format!("source-song-{service:?}-{i}"))
        .role("button")
        .focusable(!hit.link.is_empty())
        .disabled(hit.link.is_empty())
        .press_on_return()
        .label(format!("{label}: {}, {}", hit.title, hit.artist))
        .on_press(move |s: &mut State, tx: &mut Tx| open_result(s, tx, service, i, false));
    let external = el()
        .key(format!("source-open-{service:?}-{i}"))
        .role("button")
        .label(format!("{open}: {}", hit.title))
        .focusable(true)
        .press_on_return()
        .press_fill(l.accent.alpha(0.14))
        .on_press(move |s: &mut State, tx: &mut Tx| open_result(s, tx, service, i, true));
    let duration = hit
        .duration
        .and_then(|seconds| u32::try_from(seconds).ok())
        .map(player::time);
    if i == 0 && !hit.link.is_empty() {
        let credit = match &duration {
            Some(time) if !hit.artist.is_empty() => format!("{} · {time}", hit.artist),
            Some(time) => time.clone(),
            None => hit.artist.clone(),
        };
        return l.search_collection(
            button,
            external,
            &hit.title,
            &credit,
            crate::search::CollectionArt::Catalog(image, &videos::EXTERNAL),
            width,
        );
    }
    let button = button
        .min_w(0.)
        .grow(1.)
        .center_y()
        .min_h(l.height)
        .py(6.)
        .pl(12.)
        .gap(14.)
        .radius(16.)
        .press_fill(l.accent.alpha(0.12))
        .child(cover_image(
            l,
            image,
            48.,
            l.tokens().cover_radius,
            &library::NOTE,
        ))
        .child(
            col()
                .w(0.)
                .grow(1.)
                .gap(2.)
                .child(
                    l.preference_label(&hit.title, 16., 600., l.primary)
                        .w_full()
                        .max_lines(2),
                )
                .child(
                    l.preference_label(&hit.artist, 13., 450., l.secondary)
                        .w_full()
                        .truncate(),
                ),
        )
        .children(duration.map(|time| l.home_label(&time, 13., 440., l.secondary)));
    row()
        .w_full()
        .center_y()
        .child(button)
        .children((!hit.link.is_empty()).then(|| {
            external
                .size(44., 44.)
                .center()
                .radius(22.)
                .child(rune::icon(&videos::EXTERNAL, 16.).color(l.secondary))
        }))
}

#[cfg(any(test, feature = "capture"))]
pub(crate) fn preview(s: &mut State, mode: &str) {
    if mode == "guest" {
        s.tab = Tab::Search;
        s.pages.sources.selected = Source::Online(Service::Apple);
        s.search_query = TextEdit::new("Luce");
        return;
    }
    if mode == "online-home" {
        s.tab = Tab::Home;
        s.pages.sources.selected = Source::Mixed;
        for (service, names, offset) in [
            (Service::YouTube, ["Onde notturne", "Acustica"], 0),
            (Service::Apple, ["Primi raggi", "Voci italiane"], 2),
        ] {
            let items = names
                .iter()
                .enumerate()
                .map(|(i, name)| {
                    (
                        name.to_string(),
                        Some(art::Sleeve::new(art::welcome_cover(i + offset).clone())),
                    )
                })
                .collect();
            s.pages
                .accounts
                .shelves
                .push(accounts::Shelf { service, items });
        }
        return;
    }
    if mode == "sources" {
        s.tab = Tab::Home;
        s.pages.sources.picker = true;
        return;
    }
    s.tab = Tab::Search;
    s.search_query = TextEdit::new("Luce");
    videos::preview(s);
    let src = &mut s.pages.sources;
    src.selected = match mode {
        "tidal" => Source::Online(Service::Tidal),
        "apple" => Source::Online(Service::Apple),
        "videos" => Source::Online(Service::YouTube),
        _ => Source::Mixed,
    };
    src.term = s.search_query.text.clone();
    let browser = std::mem::take(&mut s.pages.videos);
    let hits = youtube_hits(browser.page.as_ref().unwrap());
    if src.selected.services().contains(&Service::YouTube) {
        src.youtube = browser;
    }
    for &service in src.selected.services() {
        s.pages.accounts.shelves.push(accounts::Shelf {
            service,
            items: vec![],
        });
        let mut songs = hits.clone();
        if service != Service::YouTube {
            for (i, hit) in songs.iter_mut().enumerate() {
                hit.link = if service == Service::Apple {
                    format!("https://music.apple.com/it/song/42{i}")
                } else {
                    format!("https://tidal.com/browse/track/42{i}")
                };
                hit.title = girabrani_library::ALBUM[i].0.to_owned();
            }
        }
        src.groups.push(Group {
            service,
            images: (0..songs.len())
                .map(|i| {
                    (i != 3 && service != Service::YouTube)
                        .then(|| art::Sleeve::new(art::welcome_cover(i).clone()))
                })
                .collect(),
            results: Some(Ok(songs)),
            preferred: vec![],
            expanded: false,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{album_runtime, tap};

    #[test]
    fn mixed_and_local_share_one_header_and_a_compact_source_highlight() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            for width in [375., 390., 1280.] {
                let mut rt = album_runtime(width, 834., 1.);
                rt.update(move |s, _| {
                    s.tab = Tab::Home;
                    s.style = style;
                    s.settings.language = 1;
                });
                rt.frame(0.016);
                let original = rt.presented("source-title").unwrap().0;
                for key in ["source-Mixed", "source-Local"] {
                    tap(&mut rt, "source-picker");
                    tap(&mut rt, key);
                    let [x, y, w, h] = rt.presented("source-title").unwrap().0;
                    let [left, top, width, height] = rt.presented("source-name").unwrap().0;
                    assert_eq!([x, y, w, h], original);
                    assert!(left >= x + w - 1. && top < y + h && y < top + height);
                    assert!(width < 110. && height <= 44.);
                    assert!(rt.find("source-content").is_none());
                    assert!(rt.find("source-options").is_none());
                    assert!(rt.find("tab-search").is_some());
                }
            }
        }
    }

    #[test]
    fn account_and_source_changes_preserve_the_playback_palette() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            for width in [375., 1280.] {
                let mut rt = album_runtime(width, 834., 1.);
                rt.update(move |s, _| {
                    s.tab = Tab::Home;
                    s.style = style;
                    s.sync_playback(1, girabrani_platform::Status::Paused, 0);
                });
                rt.frame(0.016);
                let blue = rt.state.app_theme().unwrap();
                for source in [Source::Mixed, Source::Online(Service::YouTube)] {
                    rt.update(move |s, tx| choose(s, tx, source));
                    rt.frame(0.016);
                    assert_eq!(rt.state.app_theme(), Some(blue));
                }
                tap(&mut rt, "source-account-YouTube");
                assert_eq!(rt.state.app_theme(), Some(blue));
                rt.update(|s, _| s.sync_playback(0, girabrani_platform::Status::Paused, 0));
                rt.frame(0.016);
                assert_ne!(rt.state.app_theme().unwrap()[0], blue[0]);
                rt.update(|s, _| s.settings.theme = Some([123, 56]));
                assert_eq!(rt.state.app_theme(), Some([123, 56]));
            }
        }
    }

    #[test]
    fn player_credit_opens_the_artist_without_changing_playback() {
        use crate::settings::PlayerView;
        for (width, height, view) in [
            (1280., 820., PlayerView::Turntable),
            (390., 844., PlayerView::Turntable),
            (390., 844., PlayerView::Classic),
            (390., 844., PlayerView::Vinyl),
            (390., 844., PlayerView::Fullscreen),
        ] {
            let mut rt = album_runtime(width, height, 1.);
            rt.update(move |s, _| {
                s.settings.player_view = view;
                s.player.open = true;
                s.queue = vec![3, 1, 0];
            });
            rt.frame(0.016);
            let artist = rt.state.catalog.artist(1);
            tap(&mut rt, "player-artist");
            assert_eq!(rt.state.collection, library::Page::Artist(artist));
            assert!(!rt.state.player.open);
            assert_eq!(rt.state.selected, 1);
            assert_eq!(rt.state.queue, [3, 1, 0]);
            assert!(rt.find("artist-streaming").is_none());
            assert!(rt.take_url_requests().is_empty());
        }
    }

    #[test]
    fn artist_results_use_their_own_catalog_and_match_artist_credits() {
        assert!(credited_to("Katy Perry", "katy perry"));
        assert!(credited_to("KatyPerryVEVO", "Katy Perry"));
        assert!(credited_to("Artist feat. Luce", "Luce"));
        assert!(!credited_to("Luce Tribute", "Luce"));
        let mut rt = album_runtime(1280., 1700., 1.);
        rt.update(|s, tx| {
            preview(s, "apple");
            s.pages.artist_sources = std::mem::take(&mut s.pages.sources);
            preview(s, "tidal");
            library::Page::Artist("Luce").open(s, tx);
        });
        rt.frame(0.016);
        assert!(rt.find("artist-streaming").is_some());
        tap(&mut rt, "source-open-Apple-0");
        assert_eq!(
            rt.take_url_requests(),
            ["https://music.apple.com/it/song/420"]
        );
        assert_eq!(
            rt.state.pages.sources.selected,
            Source::Online(Service::Tidal)
        );
    }

    #[test]
    fn guest_search_opens_only_on_press_and_never_pauses_local_playback() {
        let mut rt = album_runtime(320., 700., 1.);
        rt.update(|s, _| preview(s, "guest"));
        rt.frame(0.016);
        let queue = rt.state.queue.clone();
        let status = rt.state.status;
        assert!(rt.take_url_requests().is_empty());
        tap(&mut rt, "source-web-Apple");
        assert_eq!(rt.take_url_requests().len(), 1);
        assert_eq!(rt.state.queue, queue);
        assert!(rt.state.status == status);
    }

    #[test]
    #[cfg(all(youtube_player, any(windows, target_os = "linux")))]
    fn desktop_youtube_links_are_played_only_after_submission() {
        let mut rt = album_runtime(1280., 820., 1.);
        rt.update(|s, _| {
            s.tab = Tab::Search;
            s.pages.sources.selected = Source::Online(Service::YouTube);
            s.search_query = TextEdit::new("https://music.youtube.com/watch?v=fixture0001");
        });
        rt.frame(0.016);
        assert!(!rt.state.youtube_active());
        tap(&mut rt, "youtube-link-play");
        assert!(rt.state.youtube_active());
        assert!(rt.take_url_requests().is_empty());
        tap(&mut rt, "youtube-more");
        tap(&mut rt, "youtube-external");
        assert_eq!(
            rt.take_url_requests(),
            ["https://music.youtube.com/watch?v=fixture0001"]
        );
    }

    #[test]
    fn youtube_guest_can_search_from_home_without_connecting_or_pausing() {
        for (width, height) in [(390., 844.), (1440., 900.)] {
            let mut rt = album_runtime(width, height, 1.);
            rt.update(|s, _| {
                s.tab = Tab::Home;
                s.queue = vec![3, 1, 0];
                s.status = girabrani_platform::Status::Playing;
            });
            rt.frame(0.016);
            tap(&mut rt, "source-picker");
            tap(&mut rt, "source-Online(YouTube)");
            assert!(rt.find("source-account-YouTube").is_some());
            tap(&mut rt, "source-search");
            assert!(rt.state.tab == Tab::Search);
            rt.update(|s, _| s.search_query = TextEdit::new("Blue & Gold"));
            rt.frame(0.016);
            assert!(rt.state.pages.sources.request.is_none());
            assert!(rt.take_url_requests().is_empty());
            tap(&mut rt, "source-web-YouTube");
            assert_eq!(
                rt.take_url_requests(),
                ["https://music.youtube.com/search?q=Blue+%26+Gold"]
            );
            assert_eq!(rt.state.queue, [3, 1, 0]);
            assert!(rt.state.status == girabrani_platform::Status::Playing);
        }
    }

    #[test]
    fn narrow_youtube_home_switches_between_tracks_and_playlists() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = album_runtime(320., 720., 1.);
            rt.update(move |s, _| {
                s.style = style;
                preview(s, "online-home");
                s.pages.sources.selected = Source::Online(Service::YouTube);
                videos::preview(s);
                s.pages.youtube_home.liked = std::mem::take(&mut s.pages.videos);
            });
            rt.frame(0.016);
            assert!(rt.find("youtube-home-Picks-0").is_some());
            assert!(rt.find("source-liked").is_some());
            tap(&mut rt, "youtube-filter-Playlists");
            assert!(rt.find("youtube-picks").is_none());
            assert!(rt.find("source-list-YouTube-0").is_some());
            tap(&mut rt, "youtube-filter-Picks");
            assert!(rt.find("source-liked").is_none());
            assert!(rt.find("youtube-home-Picks-0").is_some());
            assert!(rt.take_url_requests().is_empty());
        }
    }

    #[test]
    fn mixed_home_only_shows_connected_services() {
        let mut rt = album_runtime(1280., 1200., 1.);
        rt.update(|s, _| preview(s, "online-home"));
        rt.frame(0.016);
        assert!(rt.find("source-list-Apple-0").is_some());

        rt.update(|s, _| {
            s.pages
                .accounts
                .shelves
                .retain(|shelf| shelf.service == Service::YouTube);
        });
        rt.frame(0.016);
        assert!(rt.find("source-account-Apple").is_none());
        assert!(rt.find("source-list-YouTube-0").is_some());

        rt.update(|s, tx| choose(s, tx, Source::Online(Service::Apple)));
        rt.frame(0.016);
        assert!(rt.find("source-account-Apple").is_some());
    }

    #[test]
    fn picker_shares_choice_without_changing_queue_or_sending_a_search() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            for (w, h) in [(320., 700.), (1280., 820.)] {
                let mut rt = album_runtime(w, h, 1.);
                rt.update(move |s, _| {
                    s.style = style;
                    s.tab = Tab::Home;
                    s.queue = vec![3, 1, 0];
                });
                rt.frame(0.016);
                tap(&mut rt, "source-picker");
                tap(&mut rt, "source-Online(Tidal)");
                assert_eq!(
                    rt.state.pages.sources.selected.services(),
                    &[Service::Tidal]
                );
                assert!(rt.find("shuffle-all").is_none());
                tap(&mut rt, "source-search");
                assert!(rt.state.tab == Tab::Search);
                rt.update(|s, _| s.search_query = TextEdit::new("Luce"));
                rt.frame(0.016);
                assert!(rt.state.pages.sources.request.is_none());
                assert!(rt.find("source-account-Tidal").is_some());
                assert!(rt.find("source-account-Apple").is_none());
                assert!(rt.find("source-search").is_none());
                tap(&mut rt, "source-picker");
                tap(&mut rt, "source-Mixed");
                assert!(rt.find("source-account-Tidal").is_none());
                assert!(rt.find("source-account-Apple").is_some());
                assert!(rt.find("source-account-YouTube").is_some());
                rt.update(|s, tx| {
                    s.search_filter = Filter::Lyrics;
                    submit(s, tx);
                });
                rt.frame(0.016);
                assert!(rt.find("source-account-Apple").is_none());
                assert!(rt.state.pages.sources.request.is_none());
                assert!(rt.take_url_requests().is_empty());
                assert_eq!(rt.state.queue, [3, 1, 0]);
            }
        }
    }

    #[test]
    fn missing_covers_keep_both_actions_and_stale_results_are_removed() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = album_runtime(320., 700., 1.);
            rt.update(move |s, _| {
                s.style = style;
                preview(s, "apple");
                s.pages.sources.groups[0].images.clear();
            });
            rt.frame(0.016);
            assert!(rt.find("source-song-Apple-0").is_some());
            assert!(rt.find("source-open-Apple-1").is_some());
            tap(&mut rt, "source-open-Apple-0");
            assert_eq!(
                rt.take_url_requests(),
                ["https://music.apple.com/it/song/420"]
            );
            rt.update(|s, tx| choose(s, tx, Source::Mixed));
            rt.frame(0.016);
            assert!(rt.find("source-song-Apple-0").is_none());
            assert!(rt.state.pages.sources.request.is_none());
        }
    }

    #[test]
    fn external_catalog_actions_keep_queue_and_only_open_the_selected_service() {
        for (mode, key, url) in [
            (
                "videos",
                "source-song-YouTube-0",
                "https://www.youtube.com/watch?v=fixture0000",
            ),
            (
                "videos",
                "source-yt-video-1",
                "https://www.youtube.com/watch?v=fixture0001",
            ),
            (
                "apple",
                "source-open-Apple-0",
                "https://music.apple.com/it/song/420",
            ),
            (
                "tidal",
                "source-open-Tidal-0",
                "https://tidal.com/browse/track/420",
            ),
        ] {
            let mut rt = album_runtime(390., 844., 1.);
            rt.update(move |s, _| {
                s.queue = vec![3, 1, 0];
                preview(s, mode);
            });
            rt.frame(0.016);
            assert!(rt.take_url_requests().is_empty());
            tap(&mut rt, key);
            assert_eq!(rt.take_url_requests(), [url]);
            assert_eq!(rt.state.queue, [3, 1, 0]);
            tap(&mut rt, "source-picker");
            tap(&mut rt, "source-Local");
            assert!(rt.state.pages.sources.groups.is_empty());
            assert!(rt.state.pages.sources.youtube.page.is_none());
        }
    }

    #[test]
    fn precedence_requires_matching_artist_title_and_duration() {
        let mut hit = CatalogHit {
            artwork: None,
            title: "Luce".into(),
            artist: "Vela".into(),
            duration: Some(181),
            link: String::new(),
        };
        assert!(same_recording(&hit, "luce", "Vela", 180_000));
        assert!(!same_recording(&hit, "luce", "Vela", 173_000));
        assert!(!same_recording(&hit, "luce (live)", "Vela", 180_000));
        assert!(!same_recording(&hit, "luce", "Altro", 180_000));
        hit.duration = None;
        assert!(!same_recording(&hit, "luce", "Vela", 180_000));
    }
}
