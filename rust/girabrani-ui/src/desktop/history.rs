use super::*;

// A collection already has its parent on the page stack. Keep just the
// popped route, even when stepping back through a long run of playlists.
pub(crate) enum Next {
    Collection(Route, f32),
    Folder(String, f32),
    Visit(Box<library::Visit>),
}

pub(super) fn select(s: &mut State, tx: &mut Tx, tab: Tab, remember: bool) {
    // Returning to Library restores the collection, like the bottom dock.
    // Favorites has its own destination. Reselect Library to return to its root.
    let overview = tab == Tab::Library
        && s.collection != Page::Overview
        && (s.tab == tab || s.collection == Page::Favorites);
    if remember && !s.settings.open && (overview || tab != s.tab || s.pages.current().is_some()) {
        let query = s.query.clone();
        Page::remember(s, tx);
        s.query = query;
        s.forward.clear();
        s.pages.clear();
        if s.history.len() > 64 {
            s.history.remove(0);
        }
    } else if overview && s.tab == tab && !s.settings.open {
        s.history.clear();
    }
    if overview {
        s.collection = Page::Overview;
        s.query = Default::default();
        s.favorites_only = false;
        s.scroll_positions[Tab::Library as usize] = 0.;
    }
    tab.select(s, tx);
}

fn back(s: &mut State, tx: &mut Tx) {
    let mut forward = std::mem::take(&mut s.forward);
    if let Some(route) = s.pages.current() {
        if route == Route::Lists
            && let Some(name) = &s.pages.open_folder
        {
            forward.push(Next::Folder(name.clone(), 0.));
        } else {
            forward.push(Next::Collection(route, 0.));
        }
        tx.read_scroll_offset("page-body", |s: &mut State, pos, _| {
            if let (Some(Next::Collection(_, offset) | Next::Folder(_, offset)), Some(pos)) =
                (s.forward.last_mut(), pos)
            {
                *offset = pos.offset[1];
            }
        });
        s.leave(tx);
    } else if let Some(previous) = s.history.pop() {
        forward.push(Next::Visit(Box::new(library::Visit::take(s))));
        tx.read_scroll_offset("viewport", |s: &mut State, pos, _| {
            if let (Some(Next::Visit(visit)), Some(pos)) = (s.forward.last_mut(), pos) {
                visit.offset = pos.offset[1];
            }
        });
        previous.restore(s, tx);
    }
    s.forward = forward;
}

fn forward(s: &mut State, tx: &mut Tx) {
    let mut remaining = std::mem::take(&mut s.forward);
    match remaining.pop() {
        Some(Next::Collection(route, offset)) => {
            s.show(route, tx);
            tx.scroll_to_instant("page-body", 0., offset);
        }
        Some(Next::Folder(name, offset)) => {
            if s.pages.current() == Some(Route::Lists)
                && s.pages.list_folders.values().any(|f| f == &name)
            {
                s.pages.open_folder = Some(name);
                tx.scroll_to_instant("page-body", 0., offset);
            }
        }
        Some(Next::Visit(visit)) => {
            Page::remember(s, tx);
            visit.restore(s, tx);
        }
        None => return,
    }
    s.forward = remaining;
}

pub(super) fn arrow(s: &State, l: Layout, t: &Strings, ahead: bool) -> El {
    let current = s.pages.current();
    let available = if ahead {
        !s.forward.is_empty()
    } else {
        current.is_some() || !s.history.is_empty()
    };
    let enabled = available && !s.settings.open && current.is_none_or(Route::desktop_collection);
    let title = if ahead { t.forward } else { t.back };
    el().key(if ahead {
        "window-forward"
    } else {
        "window-back"
    })
    .size(32., 32.)
    .radius(8.)
    .center()
    .role("button")
    .no_window_drag()
    .press_on_return()
    .focusable(enabled)
    .disabled(!enabled)
    .label(title)
    .help(title)
    .hover_fill(l.primary.alpha(0.08))
    .press_fill(l.primary.alpha(0.14))
    .child(
        icon(&crate::look::ARROW, 19.)
            .rotate(if ahead { std::f32::consts::PI } else { 0. })
            .color(l.primary.alpha(if enabled { 0.82 } else { 0.32 })),
    )
    .on_press(
        move |s: &mut State, tx: &mut Tx| {
            if ahead { forward(s, tx) } else { back(s, tx) }
        },
    )
}
