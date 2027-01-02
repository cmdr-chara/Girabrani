use super::*;
use crate::look;
use rune::{Icon, icon};

const GRID: Icon = Icon {
    name: "playlist-grid",
    view: 24.,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.85" stroke-linejoin="round" d="M4 3h5q1 0 1 1v5q0 1-1 1H4q-1 0-1-1V4q0-1 1-1ZM15 3h5q1 0 1 1v5q0 1-1 1h-5q-1 0-1-1V4q0-1 1-1ZM4 14h5q1 0 1 1v5q0 1-1 1H4q-1 0-1-1v-5q0-1 1-1ZM15 14h5q1 0 1 1v5q0 1-1 1h-5q-1 0-1-1v-5q0-1 1-1Z"/>"#,
};
const ROWS: Icon = Icon {
    name: "playlist-rows",
    view: 24.,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" d="M3 5h1m4 0h13M3 12h1m4 0h13M3 19h1m4 0h13"/>"#,
};

pub(super) fn remove(pages: &mut Pages, name: &str) {
    pages.playlist_groups.take();
    pages.list_folders.remove(name);
    if let Some(active) = &pages.open_folder
        && !pages.list_folders.values().any(|folder| folder == active)
    {
        pages.open_folder = None;
    }
}

pub(super) fn assign(pages: &mut Pages, index: Option<usize>, name: &str) {
    let active = pages.open_folder.clone();
    if let Some(i) = index {
        let old = pages.lists[i].name.clone();
        remove(pages, &old);
    }
    let folder = pages.folder_name.text.trim();
    if !folder.is_empty() {
        let folder = pages
            .list_folders
            .values()
            .find(|f| f.eq_ignore_ascii_case(folder))
            .cloned()
            .unwrap_or_else(|| folder.to_owned());
        if active.as_ref() == Some(&folder) {
            pages.open_folder = active;
        }
        pages.list_folders.insert(name.to_owned(), folder);
    }
}

fn count(n: usize, t: &Strings) -> String {
    format!(
        "{n} {}",
        if n == 1 { t.playlist } else { t.playlists }.to_lowercase()
    )
}

pub(super) fn toolbar(s: &State, l: Layout, t: &Strings, grid: Option<bool>) -> El {
    let mut bar = row().key("playlist-toolbar").center_y().w_full().min_h(44.);
    if let Some(name) = &s.pages.open_folder {
        bar = bar.child(
            row()
                .key("close-folder")
                .min_h(44.)
                .center_y()
                .gap(8.)
                .role("button")
                .focusable(true)
                .press_on_return()
                .label(format!("{} · {name}", t.back))
                .min_w(0.)
                .grow(1.)
                .on_press(State::leave)
                .child(icon(&look::BACK, 20.).color(l.accent))
                .child(
                    l.home_label(name, 19., 640., l.primary)
                        .truncate()
                        .grow(1.)
                        .min_w(0.),
                ),
        );
    } else {
        bar = bar.child(
            l.home_label(&count(s.pages.lists.len(), t), 15., 540., l.secondary)
                .min_w(0.)
                .grow(1.)
                .truncate(),
        );
    }
    if let Some(grid) = grid {
        for (value, key, label, symbol) in [
            (true, "playlist-grid", t.view_grid, &GRID),
            (false, "playlist-list-view", t.view_list, &ROWS),
        ] {
            let active = value == grid;
            bar = bar.child(
                el().key(key)
                    .size(44., 44.)
                    .center()
                    .radius(15.)
                    .focusable(true)
                    .press_on_return()
                    .role("radio")
                    .checked(active)
                    .label(label)
                    .help(label)
                    .hover_fill(l.primary.alpha(0.06))
                    .press_fill(l.accent.alpha(0.12))
                    .child(icon(symbol, 21.).color(if active { l.accent } else { l.secondary }))
                    .on_press(move |s: &mut State, tx: &mut Tx| {
                        if !active {
                            s.settings.playlist_grid = Some(value);
                            tx.scroll_to_instant("page-body", 0., 0.);
                            s.save_panels();
                        }
                    }),
            );
        }
    }
    bar
}

pub(super) fn tile(
    s: &State,
    l: Layout,
    t: &Strings,
    name: &str,
    members: &[usize],
    side: Option<f32>,
) -> El {
    let covers: Vec<_> = members
        .iter()
        .filter_map(|&i| s.shortcut_covers(i, &s.pages.lists[i]).1.first().copied())
        .take(3)
        .collect();
    let name = name.to_owned();
    l.playlist_tile(
        &name,
        &count(members.len(), t),
        &covers,
        look::PlaylistTile::Folder,
        side,
    )
    .key(format!("playlist-folder-{}", members[0]))
    .role("button")
    .on_press(move |s: &mut State, tx: &mut Tx| {
        s.forward.clear();
        s.pages.open_folder = Some(name.clone());
        tx.scroll_to_instant("page-body", 0., 0.);
    })
}
