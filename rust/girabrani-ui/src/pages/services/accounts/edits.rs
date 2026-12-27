use super::*;
use girabrani_platform::services::{Video, YouTubeEdit};

const YOUTUBE: Service = Service::YouTube;

fn entry(key: &str, label: &str, l: Layout) -> El {
    crate::settings::entry(key, label, l)
        .tab_always(true)
        .press_on_return()
}

fn action(key: &str, label: &str, l: Layout) -> El {
    crate::pages::action(key, label, l)
        .tab_always(true)
        .press_on_return()
}

#[derive(Default)]
pub(super) struct Draft {
    video: Option<Video>,
    liked: Option<bool>,
    naming: bool,
    rename: Option<String>,
    name: TextEdit,
    pending: Option<YouTubeEdit>,
}

impl Draft {
    pub(super) fn active(&self) -> bool {
        self.video.is_some() || self.naming
    }
}

pub(crate) fn connected(s: &State) -> bool {
    s.pages.accounts.get(YOUTUBE).is_some()
}

fn show(s: &mut State, tx: &mut Tx, edit: Draft) {
    s.show(Route::Account(YOUTUBE), tx);
    s.pages.accounts.form = Form {
        edit,
        ..Default::default()
    };
}

pub(in crate::pages::services) fn create(s: &mut State, tx: &mut Tx) {
    show(
        s,
        tx,
        Draft {
            naming: true,
            ..Default::default()
        },
    );
}

pub(in crate::pages::services) fn rename(s: &mut State, tx: &mut Tx, index: usize) {
    let Some(account) = s.pages.accounts.get(YOUTUBE) else {
        return;
    };
    let Some(id) = account.owned_youtube_playlist(index) else {
        return;
    };
    let Some(title) = account.playlists().nth(index) else {
        return;
    };
    let draft = Draft {
        naming: true,
        rename: Some(id.to_owned()),
        name: TextEdit::new(title),
        ..Default::default()
    };
    show(s, tx, draft);
}

pub(crate) fn track(s: &mut State, tx: &mut Tx, video: Video) {
    if !connected(s) {
        return;
    }
    let Some(id) = video.id.clone() else { return };
    show(
        s,
        tx,
        Draft {
            video: Some(video),
            ..Default::default()
        },
    );
    let Some(handle) = s.handle.clone() else {
        return;
    };
    let Some(account) = s.pages.accounts.get(YOUTUBE).cloned() else {
        return;
    };
    let job = Arc::new(());
    s.pages.playlist_transfer = Transfer::Busy(job.clone());
    std::thread::spawn(move || {
        let liked = account.youtube_liked(&id);
        handle.update(move |s, _| {
            if active(s, YOUTUBE, &job) {
                s.pages.playlist_transfer = Transfer::Idle;
                s.pages.accounts.form.edit.liked = liked.ok();
            }
        });
    });
}

fn grant(s: &mut State, tx: &mut Tx) {
    let Some(account) = s.pages.accounts.get(YOUTUBE).cloned() else {
        return;
    };
    let Some(handle) = s.handle.clone() else {
        return;
    };
    let form = &mut s.pages.accounts.form;
    if form.edit.pending.is_none() || matches!(s.pages.playlist_transfer, Transfer::Busy(_)) {
        return;
    }
    tx.blur();
    form.error = None;
    let use_token = !YOUTUBE.native_available();
    let token = form.token.take_secret();
    let pending = Arc::new(());
    let job = Arc::downgrade(&pending);
    s.pages.playlist_transfer = Transfer::Busy(pending);
    std::thread::spawn(move || {
        let browser = handle.clone();
        let pending = job.clone();
        let result = account.authorize_youtube_edits(
            move |url| browser.update(move |s, tx| open_browser(s, tx, &url, pending)),
            || job.strong_count() != 0,
            use_token.then(|| token.expose_secret(|v| v.trim().to_owned())),
        );
        handle.update(move |s, _| {
            let Some(job) = job.upgrade() else { return };
            if !active(s, YOUTUBE, &job) {
                return;
            }
            s.pages.playlist_transfer = Transfer::Idle;
            match result {
                Ok(editor) => s.pages.accounts.editor = Some(Arc::new(editor)),
                Err(error) => s.pages.accounts.form.error = Some(error),
            }
        });
    });
}

fn save(s: &mut State, tx: &mut Tx) {
    let accounts = &mut s.pages.accounts;
    if accounts.saving {
        return;
    }
    let Some(account) = accounts.get(YOUTUBE).cloned() else {
        return;
    };
    let Some(editor) = accounts.editor.clone() else {
        return;
    };
    let Some(edit) = accounts.form.edit.pending.clone() else {
        return;
    };
    let Some(handle) = s.handle.clone() else {
        return;
    };
    tx.blur();
    accounts.saving = true;
    accounts.form.error = None;
    let job = Arc::new(());
    s.pages.playlist_transfer = Transfer::Busy(job.clone());
    std::thread::spawn(move || {
        let result = editor.apply(&account, &edit);
        handle.clone().update(move |s, tx| {
            // A submitted edit may complete after the sheet closes. Never install
            // its result over another sign-in or reopen a dismissed sheet.
            if !s
                .pages
                .accounts
                .get(YOUTUBE)
                .is_some_and(|a| Arc::ptr_eq(a, &account))
            {
                return;
            }
            s.pages.accounts.saving = false;
            let visible = active(s, YOUTUBE, &job);
            if visible {
                s.pages.playlist_transfer = Transfer::Idle;
                tx.scroll_to_instant("page-body", 0., 0.);
            }
            let updated = match result {
                Err(error) => {
                    if error == AccountError::Unauthorized {
                        s.pages.accounts.editor = None;
                    }
                    if visible {
                        s.pages.accounts.form.error = Some(error);
                        if error == AccountError::AlreadyAdded {
                            s.pages.accounts.form.edit.pending = None;
                        }
                    }
                    return;
                }
                Ok(updated) => updated,
            };
            if let Some(updated) = updated {
                let form = std::mem::take(&mut s.pages.accounts.form);
                install_account(s, handle, updated);
                s.pages.accounts.editor = Some(editor);
                s.pages.accounts.form = form;
            }
            if matches!(
                edit,
                YouTubeEdit::Like { .. } | YouTubeEdit::Create { .. } | YouTubeEdit::Rename { .. }
            ) {
                s.pages.youtube_home.refresh_likes();
            }
            s.pages.videos.edited(&edit);
            if !visible {
                return;
            }
            let draft = &mut s.pages.accounts.form.edit;
            draft.pending = None;
            match edit {
                YouTubeEdit::Like { liked, .. } => draft.liked = Some(liked),
                YouTubeEdit::Remove { .. } => {
                    if let Some(video) = &mut draft.video {
                        video.playlist_item = None;
                    }
                }
                YouTubeEdit::Create { .. } | YouTubeEdit::Rename { .. } => {
                    draft.naming = false;
                    draft.rename = None;
                    draft.name = TextEdit::default();
                }
                YouTubeEdit::Add { .. } => {}
            }
            s.pages.playlist_transfer = Transfer::Saved;
        });
    });
}

fn choose(s: &mut State, tx: &mut Tx, edit: YouTubeEdit) {
    tx.blur();
    s.pages.accounts.form.error = None;
    s.pages.accounts.form.edit.pending = Some(edit);
    s.pages.playlist_transfer = Transfer::Idle;
    tx.scroll_to_instant("page-body", 0., 0.);
}

fn title(s: &mut State, tx: &mut Tx) {
    let draft = &s.pages.accounts.form.edit;
    let title = draft.name.text.trim().to_owned();
    if title.is_empty() || title.chars().count() > 150 || title.contains(['<', '>']) {
        return;
    }
    let edit = match draft.rename.clone() {
        Some(playlist) => YouTubeEdit::Rename { playlist, title },
        None => YouTubeEdit::Create { title },
    };
    choose(s, tx, edit);
}

fn playlist_name<'a>(account: &'a Account, id: &str) -> Option<&'a str> {
    account
        .playlists()
        .enumerate()
        .find_map(|(i, name)| (account.owned_youtube_playlist(i) == Some(id)).then_some(name))
}

fn confirm(
    accounts: &Sessions,
    account: &Account,
    edit: &YouTubeEdit,
    l: Layout,
    t: &Strings,
) -> El {
    let label = match edit {
        YouTubeEdit::Like { liked, .. } => if *liked {
            t.youtube_like
        } else {
            t.youtube_unlike
        }
        .to_owned(),
        YouTubeEdit::Add { playlist, .. } => format!(
            "{} · {}",
            t.add_to,
            playlist_name(account, playlist).unwrap_or_default()
        ),
        YouTubeEdit::Remove { playlist, .. } => format!(
            "{} · {}",
            t.youtube_remove,
            playlist_name(account, playlist).unwrap_or_default()
        ),
        YouTubeEdit::Create { title } => format!("{} · {title}", t.youtube_private),
        YouTubeEdit::Rename { title, .. } => format!("{} · {title}", t.youtube_rename),
    };
    let mut panel = col().w_full().gap(12.).child(
        l.preference_label(&label, 18., 620., l.primary)
            .w_full()
            .wrap_anywhere(),
    );
    if accounts.editor.is_none() {
        let manual = !YOUTUBE.native_available();
        panel = panel.child(note(t.youtube_manage_hint, l));
        if manual {
            let input = rune::secret_input(&accounts.form.token, l.search_font())
                .key("yt-edit-token")
                .label(t.youtube_edit_token)
                .color(l.primary)
                .placeholder(t.youtube_edit_token, l.secondary)
                .on_secret_edit(|s: &mut State| &mut s.pages.accounts.form.token);
            panel = panel.child(l.input_field(input, false).w_full());
        }
        panel = panel.child(
            action(
                "yt-grant",
                if manual { t.connect } else { t.youtube_grant },
                l,
            )
            .disabled(manual && accounts.form.token.is_empty())
            .on_press(grant),
        );
    } else {
        panel = panel.child(action("yt-save", t.youtube_change, l).on_press(save));
    }
    panel.child(
        action("yt-cancel", t.back, l).on_press(|s: &mut State, tx: &mut Tx| {
            tx.blur();
            s.pages.accounts.form.token.take_secret();
            s.pages.accounts.form.edit.pending = None;
            s.pages.accounts.form.error = None;
        }),
    )
}

pub(super) fn view(accounts: &Sessions, account: &Account, l: Layout, t: &Strings) -> El {
    let draft = &accounts.form.edit;
    let mut body = col().w_full().gap(12.);
    if let Some(video) = &draft.video {
        body = body.child(
            col()
                .w_full()
                .gap(4.)
                .child(
                    l.video_title(video.display_title(), 22., 680.)
                        .w_full()
                        .max_lines(3),
                )
                .child(
                    l.home_label(video.display_channel(), 15., 480., l.secondary)
                        .w_full()
                        .truncate(),
                ),
        );
    }
    if let Some(edit) = &draft.pending {
        return body.child(confirm(accounts, account, edit, l, t));
    }
    if draft.naming {
        let label = if draft.rename.is_some() {
            t.youtube_rename
        } else {
            t.youtube_private
        };
        let field = rune::text_input(&draft.name, l.search_font())
            .key("youtube-name")
            .single_line()
            .label(t.name)
            .color(l.primary)
            .placeholder(t.name, l.secondary)
            .on_edit(|s: &mut State| &mut s.pages.accounts.form.edit.name)
            .on_submit(title);
        let name = draft.name.text.trim();
        return body
            .child(section(label, l))
            .child(l.input_field(field, false).w_full())
            .child(
                action("yt-title", t.save, l)
                    .disabled(
                        name.is_empty() || name.chars().count() > 150 || name.contains(['<', '>']),
                    )
                    .on_press(title),
            );
    }
    let Some(video) = &draft.video else {
        return body;
    };
    let Some(id) = &video.id else { return body };
    if let Some(liked) = draft.liked {
        let video = id.clone();
        body = body.child(
            entry(
                "yt-like",
                if liked {
                    t.youtube_unlike
                } else {
                    t.youtube_like
                },
                l,
            )
            .child(rune::icon(&player::HEART_FILLED, 18.).color(if liked {
                l.accent
            } else {
                l.secondary
            }))
            .on_press(move |s: &mut State, tx: &mut Tx| {
                choose(
                    s,
                    tx,
                    YouTubeEdit::Like {
                        video: video.clone(),
                        liked: !liked,
                    },
                )
            }),
        );
    } else {
        body = body.child(note(t.youtube_rating_error, l));
    }
    if let Some((playlist, item)) = &video.playlist_item
        && playlist_name(account, playlist).is_some()
    {
        let edit = YouTubeEdit::Remove {
            playlist: playlist.clone(),
            item: item.clone(),
        };
        body = body.child(
            entry("yt-remove", t.youtube_remove, l)
                .on_press(move |s: &mut State, tx: &mut Tx| choose(s, tx, edit.clone())),
        );
    }
    let mut rows = vec![
        entry("yt-create", t.youtube_private, l)
            .child(rune::icon(&crate::pages::ADD, 17.).color(l.accent))
            .on_press(|s: &mut State| s.pages.accounts.form.edit.naming = true),
    ];
    for (i, name) in account.playlists().enumerate() {
        if let Some(playlist) = account.owned_youtube_playlist(i) {
            let edit = YouTubeEdit::Add {
                playlist: playlist.to_owned(),
                video: id.clone(),
            };
            rows.push(
                entry(&format!("yt-add-{i}"), name, l)
                    .child(rune::icon(&library::CHEVRON, 16.).color(l.secondary))
                    .on_press(move |s: &mut State, tx: &mut Tx| choose(s, tx, edit.clone())),
            );
        }
    }
    body.child(section(t.add_to, l)).child(commands(rows, l))
}
