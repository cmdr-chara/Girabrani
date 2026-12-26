//! The playlist editor uses the same rule and resolver for preview and save.
use super::*;
use girabrani_library::MatchMode;

impl Pages {
    // One text buffer per row keeps edits when temporarily switching rule type.
    fn set_rule(&mut self, index: usize, next: Rule) {
        let Some(rule) = &mut self.draft.rule else {
            return;
        };
        if let Some(item) = rule.items_mut().get_mut(index) {
            *item = next;
        } else {
            self.list_queries.push(TextEdit::default());
            match rule {
                Rule::Group { rules, .. } => rules.push(next),
                first => {
                    *first = Rule::Group {
                        mode: MatchMode::All,
                        rules: vec![first.clone(), next],
                    };
                }
            }
        }
    }

    fn remove_rule(&mut self, index: usize) {
        if let Some(Rule::Group { rules, .. }) = &mut self.draft.rule {
            rules.remove(index);
            self.list_queries.remove(index);
            if rules.len() == 1 {
                self.draft.rule = rules.pop();
            }
        }
    }

    pub(super) fn edited_rule(&self) -> Option<Rule> {
        let mut rule = self.draft.rule.clone()?;
        for (index, condition) in rule.items_mut().iter_mut().enumerate() {
            if let Rule::Search(query) = condition {
                let text = self.list_queries[index].text.trim();
                if text.is_empty() || text.len() > 256 {
                    return None;
                }
                *query = text.to_owned();
            }
        }
        Some(rule)
    }
}

fn rule_label(rule: &Rule, t: &Strings) -> &'static str {
    match rule {
        Rule::Group { .. } => t.rules,
        Rule::Favorites => t.favorites,
        Rule::Recent => t.recent,
        Rule::MostPlayed => t.frequent,
        Rule::NeverPlayed => t.never_played,
        Rule::Unrated => t.unrated,
        Rule::Minimum(_) => t.minimum,
        Rule::Search(_) => t.saved_query,
    }
}

pub(super) fn picker(s: &State, l: Layout, t: &Strings) -> El {
    let index = s.pages.rule_index;
    let current = s
        .pages
        .draft
        .rule
        .as_ref()
        .and_then(|rule| rule.items().get(index));
    let mut options = vec![];
    for (key, rule) in [
        ("rule-0", Rule::Favorites),
        ("rule-recent", Rule::Recent),
        ("rule-frequent", Rule::MostPlayed),
        ("rule-unplayed", Rule::NeverPlayed),
        ("rule-unrated", Rule::Unrated),
        ("rule-minimum", Rule::Minimum(4)),
        ("rule-search", Rule::Search(String::new())),
    ] {
        let selected = current
            .is_some_and(|active| std::mem::discriminant(active) == std::mem::discriminant(&rule));
        options.push(
            choice(key, rule_label(&rule, t), l, selected)
                .role("radio")
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    if !selected {
                        s.pages.set_rule(index, rule.clone());
                    }
                    s.leave(tx);
                }),
        );
    }
    l.preference_group(options, 16.)
}

fn rule_key(name: &str, index: usize) -> String {
    if index == 0 {
        name.into()
    } else {
        format!("{name}-{index}")
    }
}

fn ratings(index: usize, minimum: u8, l: Layout, t: &Strings) -> El {
    let liquid = l.style == crate::Style::Liquid;
    let mut ratings = if liquid {
        row().pl(44.).pb(8.)
    } else {
        row().w_full().gap(4.).px(10.)
    };
    for score in 1..=5 {
        let selected = minimum == score;
        let button = if liquid {
            el().w(44.)
                .press_scale(0.88)
                .press_scale_snap_reduced_motion(true)
                .child(liquid::star(score <= minimum, l))
        } else {
            let color = if selected { l.background } else { l.accent };
            let fill = if selected {
                l.accent
            } else {
                l.accent.alpha(0.1)
            };
            el().w(0.)
                .grow(1.)
                .radius(14.)
                .fill(fill)
                .child(l.preference_label(&score.to_string(), 17., 600., color))
        };
        ratings = ratings.child(
            button
                .key(rule_key(&format!("rule-{score}"), index))
                .role("radio")
                .checked(selected)
                .focusable(true)
                .label(format!("{} · {score}", t.minimum))
                .min_h(48.)
                .center()
                .on_press(move |s: &mut State| s.pages.set_rule(index, Rule::Minimum(score))),
        );
    }
    ratings.key(rule_key("minimum-rating", index))
}

fn heading(rule: &Rule, l: Layout, t: &Strings, width: f32) -> El {
    let title = |name| {
        if l.style == crate::Style::Liquid {
            l.preference_label(name, 21., 680., l.primary).px(4.)
        } else {
            section(name, l)
        }
    };
    let Rule::Group { mode, .. } = rule else {
        return title(t.rule);
    };
    let choices = [("match-all", MatchMode::All), ("match-any", MatchMode::Any)]
        .into_iter()
        .enumerate()
        .map(|(i, (key, value))| {
            l.segment("rule-mode", t.match_rules[i], [i, 2], *mode == value)
                .key(key)
                .on_press(move |s: &mut State| {
                    if let Some(Rule::Group { mode, .. }) = &mut s.pages.draft.rule {
                        *mode = value;
                    }
                })
        });
    let title = title(t.rules);
    let modes = l.segments(choices.collect());
    let liquid = l.style == crate::Style::Liquid;
    let inline = if liquid {
        68. + 208. * l.scale
    } else {
        120. + 240. * l.scale
    };
    if width < inline {
        col()
            .w_full()
            .gap(8.)
            .child(title)
            .child(row().px(if liquid { 4. } else { 12. }).child(modes))
    } else {
        row()
            .w_full()
            .center_y()
            .pr(if liquid { 4. } else { 12. })
            .child(title.grow(1.))
            .child(modes)
    }
}

pub(super) fn controls(s: &State, rule: &Rule, l: Layout, t: &Strings, width: f32) -> El {
    let rules = rule.items();
    let liquid = l.style == crate::Style::Liquid;
    let mut grouped = Vec::new();
    let mut body = col()
        .w_full()
        .gap(if liquid { 12. } else { 8. })
        .child(heading(rule, l, t, width).key("rule-title"));
    for (index, item) in rules.iter().enumerate() {
        let label = rule_label(item, t);
        let key = rule_key("choose-rule", index);
        let choose = if liquid {
            liquid::rule_row(&key, label, Some(item), l)
        } else {
            entry(&key, label, l).child(rune::icon(&library::CHEVRON, 16.).color(l.secondary))
        }
        .on_press(move |s: &mut State, tx: &mut Tx| {
            s.pages.rule_index = index;
            s.show(Route::ListRule, tx);
        });
        let mut line = row()
            .w_full()
            .center_y()
            .child(el().min_w(0.).grow(1.).child(choose));
        if rules.len() > 1 {
            let key = format!("remove-rule-{index}");
            let remove = if liquid {
                liquid::remove(key, l)
            } else {
                l.queue_action(key, &crate::settings::CLOSE)
            };
            line = line.child(
                remove
                    .role("button")
                    .focusable(true)
                    .label(format!("{} · {label}", t.remove))
                    .on_press(move |s: &mut State, tx: &mut Tx| {
                        tx.blur();
                        s.pages.remove_rule(index);
                    }),
            );
        }
        let detail = match item {
            Rule::Minimum(score) => Some(ratings(index, *score, l, t)),
            Rule::Search(_) => {
                let input = rune::text_input(&s.pages.list_queries[index], l.search_font())
                    .key(rule_key("list-query", index))
                    .label(t.search_short)
                    .single_line()
                    .color(l.primary)
                    .placeholder(t.search_short, l.secondary)
                    .on_edit_opt(move |s: &mut State| s.pages.list_queries.get_mut(index));
                let field = l.input_field(input, true).w_full();
                Some(if liquid {
                    col().w_full().px(16.).pb(12.).child(field)
                } else {
                    field
                })
            }
            _ => None,
        };
        let key = rule_key("rule-choice", index);
        if liquid {
            grouped.push(col().key(key).w_full().child(line).children(detail));
        } else {
            body = body
                .child(l.preference_group(vec![line], 16.).key(key))
                .children(detail);
        }
    }
    let next = rules.len();
    let add = if liquid {
        liquid::rule_row("add-rule", t.add_rule, None, l)
    } else {
        entry("add-rule", t.add_rule, l).child(rune::icon(&ADD, 20.).color(l.accent))
    }
    .on_press(move |s: &mut State, tx: &mut Tx| {
        s.pages.rule_index = next;
        s.show(Route::ListRule, tx);
    });
    if liquid {
        grouped.push(add);
        body.child(l.settings_group(grouped, 52.))
    } else {
        body.child(add)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Style,
        tests::{album_runtime, tap},
    };

    #[test]
    fn liquid_confirmation_stays_available_after_scrolling_the_draft() {
        for width in [320., 430., 1280.] {
            let mut rt = album_runtime(width, 560., 1.);
            rt.update(|s, tx| {
                s.style = Style::Liquid;
                s.show(Route::Editor(None), tx);
            });
            rt.frame(0.016);
            tap(&mut rt, "save-list");
            assert!(rt.state.pages.lists.is_empty());
            tap(&mut rt, "edit-list-name");
            rt.paste("Notte");
            rt.frame(0.016);
            tap(&mut rt, "smart");
            tap(&mut rt, "choose-rule");
            tap(&mut rt, "rule-minimum");
            tap(&mut rt, "rule-5");
            let save = rt.find("save-list").unwrap();
            rt.update(|_, tx| tx.scroll_to_instant("page-body", 0., 600.));
            rt.frame(0.016);
            assert_eq!(rt.find("save-list"), Some(save));
            tap(&mut rt, "save-list");
            assert_eq!(rt.state.pages.lists[0].name, "Notte");
            assert_eq!(rt.state.pages.lists[0].rule, Some(Rule::Minimum(5)));
        }
    }

    #[test]
    fn smart_playlist_previews_saves_and_reopens_multiple_rules() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = album_runtime(430., 1200., 1.);
            rt.update(move |s, tx| {
                s.style = style;
                s.query = TextEdit::default();
                s.ratings[0] = 5;
                s.ratings[1] = 3;
                s.show(Route::Lists, tx);
            });
            rt.frame(0.016);
            tap(&mut rt, "create-list");
            rt.update(|s, _| s.pages.name = TextEdit::new("Sera"));
            rt.frame(0.016);
            tap(&mut rt, "smart");
            tap(&mut rt, "choose-rule");
            tap(&mut rt, "rule-minimum");
            tap(&mut rt, "rule-3");
            tap(&mut rt, "add-rule");
            tap(&mut rt, "rule-search");
            assert!(rt.state.pages.edited_rule().is_none());
            tap(&mut rt, "list-query-1");
            rt.paste(" Luce ");
            rt.frame(0.016);
            assert!(rt.find("detail-0").is_some());
            assert!(rt.find("detail-1").is_none());
            assert!(rt.find("detail-2").is_none());
            tap(&mut rt, "match-any");
            assert!(rt.find("detail-1").is_some());
            assert!(rt.find("detail-2").is_some());
            tap(&mut rt, "save-list");

            let mut restored = State::default();
            restored.restore(&rt.state.snapshot());
            assert_eq!(
                restored.pages.lists[0].rule,
                Some(Rule::Group {
                    mode: MatchMode::Any,
                    rules: vec![Rule::Minimum(3), Rule::Search("Luce".into())],
                })
            );
            assert_eq!(restored.playlist_ids(&restored.pages.lists[0]), [0, 1, 2]);
            restored.settings.filter.minimum_rating = 4;
            assert_eq!(restored.playlist_ids(&restored.pages.lists[0]), [0]);

            tap(&mut rt, "playlist-0");
            tap(&mut rt, "edit-list");
            assert_eq!(rt.state.pages.list_queries[1].text, "Luce");
            tap(&mut rt, "match-all");
            assert!(rt.find("detail-2").is_none());
            rt.update(|s, _| s.ratings[2] = 4);
            rt.frame(0.016);
            assert!(rt.find("detail-2").is_some());
            tap(&mut rt, "remove-rule-0");
            assert!(rt.find("match-all").is_none());
            assert!(rt.find("list-query").is_some());
            tap(&mut rt, "save-list");
            assert_eq!(
                rt.state.pages.lists[0].rule,
                Some(Rule::Search("Luce".into()))
            );
        }
    }

    #[test]
    fn changing_one_search_keeps_other_queries_and_blocks_invalid_saves() {
        let mut s = State::default();
        s.pages.lists.push(Playlist {
            name: "Sera".into(),
            rule: Some(Rule::Group {
                mode: MatchMode::Any,
                rules: vec![Rule::Search("Dune".into()), Rule::Search("Luce".into())],
            }),
            ..Default::default()
        });
        s.prepare_page(Route::Editor(Some(0)));
        s.pages.list_queries[0] = TextEdit::new(" ".repeat(3));
        assert_eq!(s.pages.edited_rule(), None);
        s.pages.list_queries[0] = TextEdit::new("x".repeat(257));
        assert_eq!(s.pages.edited_rule(), None);
        s.pages.set_rule(0, Rule::Unrated);
        s.pages.set_rule(2, Rule::Minimum(5));
        s.pages.remove_rule(0);
        assert_eq!(
            s.pages.edited_rule(),
            Some(Rule::Group {
                mode: MatchMode::Any,
                rules: vec![Rule::Search("Luce".into()), Rule::Minimum(5)],
            })
        );
        assert_eq!(
            s.pages.lists[0].rule.as_ref().unwrap().items()[0],
            Rule::Search("Dune".into())
        );
    }
}
