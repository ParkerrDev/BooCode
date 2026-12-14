use super::{Choice, Input};
use crate::{
    Action, Panel, Studio,
    controls::{CAPTION, Icon, LABEL, TITLE, button, named, scroll, small},
};
use rune::{Align, El, Side, col, el, row, text, text_input};

fn filled_star(size: f32, color: rune::Color) -> El {
    static STAR: rune::Icon = rune::Icon {
        name: "Favorite model",
        view: 24.,
        body: r#"<path d="M12 2.6l3.1 6.1 6.7 1-4.9 4.8 1.2 6.7-6.1-3.1-6.1 3.1 1.2-6.7-4.9-4.8 6.7-1z" stroke-linejoin="round" stroke-width="1.5" stroke="currentColor" fill="currentColor"/>"#,
    };
    rune::icon(&STAR, size).color(color)
}

fn rail_button(item: El, selected: bool, c: crate::theme::Colors) -> El {
    let base = item.w(36.).h(36.).px(0.).center().radius(6.);
    if !selected {
        return base;
    }
    base.child(
        el().pin(None, Some(8.), Some(0.), None)
            .w(3.)
            .h(20.)
            .radius(2.)
            .fill(c.text),
    )
}

fn jump(index: usize, c: crate::theme::Colors) -> El {
    let modifier = if cfg!(target_os = "macos") {
        "⌘"
    } else {
        "Ctrl+"
    };
    row()
        .center()
        .h(20.)
        .min_w(20.)
        .px(4.)
        .radius(4.)
        .fill(c.text.alpha(0.07))
        .child(
            text(format!("{modifier}{}", index.saturating_add(1)))
                .font(rune::TextStyle::new(12., 500.))
                .color(c.muted),
        )
}

impl Studio {
    pub fn picker(&self, width: f32, height: f32) -> El {
        let c = self.data.colors;
        let models = self.choices();
        let cursor = self.cursor(&models);
        let current = models.get(cursor);
        let narrow = width < 640.;
        let w = (width - 22.).min(if narrow { 362. } else { 554. });
        let h = (height - 82.).clamp(240., if narrow { 527. } else { 393. });
        let left = self.picker_list(&models, cursor);
        let right = self.reasoning(current);
        let body = if narrow {
            col()
                .grow(1.)
                .min_h(0.)
                .child(left.h(((h - 47.) * 0.5).min(224.)))
                .child(el().h(1.).fill(c.text.alpha(0.10)))
                .child(right.grow(1.).min_h(0.))
        } else {
            row()
                .grow(1.)
                .min_h(0.)
                .child(left.w(360.))
                .child(el().w(1.).fill(c.text.alpha(0.10)))
                .child(right.w(191.))
        };
        let panel = col()
            .key("model-picker")
            .w(w)
            .h(h)
            .fill(c.rail.mix(c.text, 0.009))
            .radius(8.)
            .border(1., c.text.alpha(0.14))
            .anchored_fit(
                format!("pane-{}/providers", self.active.number),
                Side::Top,
                Align::Start,
                6.,
            )
            .modal_tx(true, |s: &mut Self, tx| s.dismiss(tx))
            .child(body)
            .child(el().h(1.).fill(c.text.alpha(0.10)));
        let panel = if current
            .is_some_and(|m| self.transfers_to(&m.provider) && !self.returns_to(&m.provider))
        {
            panel.child(
                col().key("handoff-notice").w_full().px(12.).pt(6.).child(
                    text("Your next send shares up to 32 recent messages (96 KiB) and the files in your draft.")
                        .font(CAPTION)
                        .color(c.muted)
                        .wrap(),
                ),
            )
        } else {
            panel
        };
        panel.child(self.picker_footer(current, narrow))
    }

    fn picker_list(&self, models: &[Choice], cursor: usize) -> El {
        let c = self.data.colors;
        let mut items = scroll("picker-entries").gap(2.).px(8.).py(6.);
        for (i, m) in models.iter().enumerate() {
            items = items.child(self.model_row(m, i, i == cursor));
        }
        if models.is_empty() {
            let label = if self.selector.loading {
                "Looking for models…"
            } else if self.selector.tab.is_none() && self.field.text.is_empty() {
                "Star a model to keep it here."
            } else {
                "No matching models"
            };
            items = items.child(text(label).color(c.muted).font(LABEL).padding(12.).wrap());
        }
        row()
            .min_h(0.)
            .child(self.model_rail())
            .child(el().w(1.).fill(c.text.alpha(0.10)))
            .child(
                col()
                    .grow(1.)
                    .shrink()
                    .min_w(0.)
                    .child(self.picker_filter())
                    .child(items),
            )
    }

    fn picker_filter(&self) -> El {
        let c = self.data.colors;
        let field = text_input(&self.field, LABEL)
            .key("picker-filter")
            .single_line()
            .label("Search models")
            .placeholder("Search models...", c.muted)
            .color(c.text)
            .min_w(0.)
            .grow(1.)
            .shrink()
            .on_edit(|s: &mut Studio| &mut s.field)
            .on_input_key(|s: &mut Studio, e, tx| {
                s.picker_shortcut(e, tx) || s.picker_key(&e.key, tx)
            });
        col()
            .h(43.)
            .px(12.)
            .pt(9.)
            .child(
                row()
                    .h(32.)
                    .pb(6.)
                    .gap(4.)
                    .center_y()
                    .child(Icon::Search.draw(16., c.muted.alpha(0.65)))
                    .child(field),
            )
            .child(el().h(1.).fill(c.signal.alpha(0.65)))
    }

    fn model_rail(&self) -> El {
        let c = self.data.colors;
        let selected = &self.selector.tab;
        let first = button("favorites", "Favorites", c, Action::Pick(Input::Tab(None)))
            .help("Favorites")
            .child(filled_star(20., c.text));
        let mut rail = scroll("model-rail")
            .gap(4.)
            .child(rail_button(first, selected.is_none(), c))
            .child(el().h(1.).fill(c.text.alpha(0.10)));
        for p in self.data.profiles.iter().take(64) {
            let pickable = self.can_pick(&p.name);
            let label = self.rail_label(&p.name, pickable);
            let direct = self.active.target.thread.is_none()
                && !matches!(p.command.as_str(), "codex" | "claude" | "bs" | "opencode")
                && Some(&p.name) != selected.as_ref()
                && self.field.text.is_empty();
            let (key, action) = if direct {
                (format!("choose-{}", p.name), Action::Choose(p.name.clone()))
            } else {
                (
                    format!("tab-{}", p.name),
                    Action::Pick(Input::Tab(Some(p.name.clone()))),
                )
            };
            let tab = button(key, label.clone(), c, action)
                .help(label)
                .disabled(!pickable)
                .child(self.provider_mark(&p.name, 20.));
            rail = rail.child(rail_button(
                self.account_number(tab, p),
                Some(&p.name) == selected.as_ref(),
                c,
            ));
        }
        col().w(44.).gap(4.).padding(4.).child(rail).child(
            button(
                "picker-add",
                "Add provider",
                c,
                Action::Show(Panel::AddProfile),
            )
            .w(36.)
            .h(36.)
            .px(0.)
            .center()
            .help("Add provider")
            .child(Icon::Add.draw(20., c.muted)),
        )
    }

    /// What a provider's rail button says: where a pick would take the
    /// thread, or why it cannot be picked.
    fn rail_label(&self, name: &str, pickable: bool) -> String {
        let provider = super::provider_name(name);
        if pickable && self.returns_to(name) {
            format!("Return to {provider}")
        } else if pickable && self.transfers_to(name) && self.pending_handoff().is_some() {
            format!("Hand off to {provider}")
        } else if pickable && self.transfers_to(name) {
            format!("Hand off to {provider} on a new branch")
        } else if pickable {
            provider.to_owned()
        } else if self.enabled(name) {
            format!("Start a new thread to use {provider}")
        } else {
            format!("{provider} is disabled in Settings")
        }
    }

    fn account_number(&self, tab: El, profile: &omarchycode::Profile) -> El {
        let mut same = self
            .data
            .profiles
            .iter()
            .take(64)
            .filter(|p| p.command == profile.command);
        if same.clone().take(2).count() < 2 {
            return tab;
        }
        let Some(index) = same.position(|p| p.name == profile.name) else {
            return tab;
        };
        let c = self.data.colors;
        tab.child(
            row()
                .key(format!("account-number-{}", profile.name))
                .pin(None, None, Some(0.), Some(0.))
                .center()
                .h(14.)
                .min_w(14.)
                .radius(7.)
                .fill(c.surface)
                .border(1., c.line)
                .child(
                    text(index.saturating_add(1).to_string())
                        .font(rune::TextStyle::new(10., 600.))
                        .color(c.text),
                ),
        )
    }

    fn model_row(&self, m: &Choice, index: usize, highlight: bool) -> El {
        let c = self.data.colors;
        let pick = self.model_button(m);
        let key = m.row_key();
        let hovered = self.selector.hover.as_ref() == Some(&key);
        let line = row()
            .key(format!("row-{key}"))
            .h(32.)
            .center_y()
            .px(8.)
            .gap(8.)
            .radius(4.)
            .on_hover_change(move |s: &mut Self, on, _| {
                if on {
                    s.selector.hover = Some(key.clone());
                } else if s.selector.hover.as_ref() == Some(&key) {
                    s.selector.hover = None;
                }
            });
        let mut line = if highlight || hovered {
            line.fill(c.text.alpha(0.09))
        } else {
            line
        };
        line = line.child(pick.hover(c.text.alpha(0.)));
        let mut trailing = row().center_y().gap(6.);
        if !m.id.is_empty() {
            if let Some(badge) = self.score_badge(m) {
                trailing = trailing.child(badge);
            }
            trailing = trailing.child(self.favorite_button(m, highlight || hovered));
        }
        if index < 9 {
            trailing = trailing.child(jump(index, c));
        }
        line.child(trailing)
    }

    fn model_button(&self, m: &Choice) -> El {
        let c = self.data.colors;
        let (name, sub) = m.display();
        let provider = super::provider_name(&m.provider);
        let context = m
            .context
            .map(|v| format!(" · {}k context", v / 1000))
            .unwrap_or_default();
        let mut pick = button(
            m.row_key(),
            format!("{name}, {provider}"),
            c,
            Action::Pick(Input::Highlight(m.provider.clone(), m.id.clone())),
        )
        .help(format!("{provider} · {}{context}", m.id))
        .min_w(0.)
        .grow(1.)
        .shrink()
        .px(0.)
        .gap(8.)
        .h(32.)
        .disabled(self.busy())
        .child(self.provider_mark(&m.provider, 16.))
        .child(
            text(name.to_owned())
                .color(c.text)
                .font(LABEL)
                .min_w(0.)
                .shrink()
                .truncate(),
        );
        if self.current_choice(m) {
            pick = pick.child(Icon::Check.draw(14., c.muted));
        }
        if let Some(origin) = sub {
            pick = pick.child(
                text(origin.to_owned())
                    .font(CAPTION)
                    .color(c.muted.alpha(0.8))
                    .min_w(0.)
                    .shrink()
                    .truncate(),
            );
        }
        pick
    }

    pub fn star(&self, m: &Choice) -> El {
        self.favorite_button(m, true)
    }

    fn favorite_button(&self, m: &Choice, show: bool) -> El {
        let c = self.data.colors;
        let saved = self.prefs.favorites.contains(&m.key());
        let label = if saved {
            "Remove from favorites"
        } else {
            "Add to favorites"
        };
        let item = button(
            format!("star-{}", m.row_key()),
            label,
            c,
            Action::Pick(Input::Favorite(m.provider.clone(), m.id.clone())),
        )
        .w(24.)
        .h(24.)
        .px(0.)
        .radius(6.)
        .center()
        .help(label);
        if saved {
            item.child(filled_star(12., rune::Color::srgb(0x00ee_b347)))
        } else if show {
            item.child(Icon::Star.draw(12., c.muted))
        } else {
            item
        }
    }

    fn effort_header(&self, model: Option<&Choice>) -> El {
        let c = self.data.colors;
        let header = if model.is_some_and(|m| !m.variants.is_empty()) {
            "Variant"
        } else if model.is_some_and(|m| !m.levels.is_empty() && m.provider == "Codex") {
            "Reasoning"
        } else {
            "Effort"
        };
        let caption = model.map_or("", |m| m.display().0);
        col()
            .h(43.)
            .px(12.)
            .pt(9.)
            .child(
                row()
                    .h(32.)
                    .pb(6.)
                    .gap(8.)
                    .center_y()
                    .child(text(header).font(LABEL).color(c.muted))
                    .child(el().grow(1.))
                    .child(
                        text(caption.to_owned())
                            .min_w(0.)
                            .shrink()
                            .truncate()
                            .font(CAPTION)
                            .color(c.muted),
                    ),
            )
            .child(el().h(1.).fill(c.text.alpha(0.10)))
    }

    fn score_badge(&self, m: &Choice) -> Option<El> {
        if !m.variants.is_empty() && self.effort_index(m) > 0 {
            return None;
        }
        let scores = &self.selector.scores;
        let current = self
            .effort_index(m)
            .checked_sub(1)
            .and_then(|i| m.levels.get(i));
        let default = current.unwrap_or(&m.default);
        let best = m
            .levels
            .iter()
            .take(12)
            .filter_map(|level| {
                let v = scores.get(&m.id, level)?;
                Some((level, crate::models::scores::value(v)?))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1));
        let (label, title) = if let Some(score) = scores.label(&m.id, default) {
            (score, format!("{} {}", m.name, default))
        } else {
            if !default.is_empty() {
                return None;
            }
            let (level, score) = best?;
            (
                format!("{score:.1}"),
                format!("{} · highest measured at {level}", m.name),
            )
        };
        let c = self.data.colors;
        let help = format!("{title}\n{}", scores.info()?);
        Some(
            text(label)
                .key(format!("index-{}", m.row_key()))
                .font(CAPTION)
                .color(c.muted)
                .help(help),
        )
    }

    fn reasoning(&self, model: Option<&Choice>) -> El {
        let c = self.data.colors;
        let head = self.effort_header(model);
        let mut levels = scroll("levels").gap(2.).px(8.).pt(10.).pb(6.);
        if let Some(m) = model.filter(|v| !v.options().is_empty()) {
            let default = m
                .levels
                .iter()
                .position(|l| l == &m.default)
                .map(|i| i.saturating_add(1));
            let selected = self.effort_index(m);
            let selected = if selected == 0 {
                default.unwrap_or(0)
            } else {
                selected
            };
            let base = if m.variants.is_empty() {
                "Default"
            } else {
                "Provider default"
            };
            for (i, level) in std::iter::once(base)
                .chain(m.options().iter().map(String::as_str))
                .enumerate()
            {
                if i == 0 && default.is_some() {
                    continue;
                }
                levels =
                    levels.child(self.effort_row(m, (i, level), i == selected, Some(i) == default));
            }
        } else {
            levels = levels.child(
                text("No effort options")
                    .font(LABEL)
                    .color(c.muted)
                    .padding(8.)
                    .wrap(),
            );
        }
        if let Some(m) = model {
            levels = levels.child(self.score_summary(m));
        }
        col().key("effort-column").child(head).child(levels)
    }

    fn effort_row(
        &self,
        model: &Choice,
        (i, level): (usize, &str),
        selected: bool,
        default: bool,
    ) -> El {
        let c = self.data.colors;
        let label = if model.variants.is_empty() {
            super::effort_label(level)
        } else {
            level.to_owned()
        };
        let mut btn = button(
            format!("effort-{i}"),
            label.clone(),
            c,
            Action::Pick(Input::Effort(
                model.key(),
                if i == 0 {
                    String::new()
                } else {
                    level.to_owned()
                },
            )),
        )
        .px(7.)
        .h(32.)
        .radius(4.)
        .gap(5.)
        .hover(c.text.alpha(0.09))
        .child(
            text(label)
                .font(LABEL)
                .color(c.text)
                .grow(1.)
                .min_w(0.)
                .shrink()
                .truncate(),
        );
        if selected {
            btn = btn.child(Icon::Check.draw(14., c.text));
        } else if default {
            btn = btn.child(text("Default").font(CAPTION).color(c.muted.alpha(0.8)));
        }
        if i > 0 && model.variants.is_empty() && self.selector.scores.ready() {
            let score = self
                .selector
                .scores
                .label(&model.id, level)
                .unwrap_or_else(|| "n/a".into());
            btn = btn.child(
                text(score)
                    .key(format!("effort-score-{i}"))
                    .font(CAPTION)
                    .color(c.muted),
            );
        }

        btn
    }

    fn score_summary(&self, m: &Choice) -> El {
        let c = self.data.colors;
        let scores = &self.selector.scores;
        let level = self
            .effort_index(m)
            .checked_sub(1)
            .and_then(|i| m.levels.get(i))
            .unwrap_or(&m.default);
        let title = if let Some(error) = scores.warning() {
            if scores.ready() {
                "Saved scores"
            } else {
                error
            }
        } else if scores.ready() {
            "Intelligence Index"
        } else if scores.info().is_some() {
            "Loading benchmarks…"
        } else {
            "Benchmarks"
        };
        let mut card = col().px(7.).pt(6.).gap(4.);
        if (m.variants.is_empty() || self.effort_index(m) == 0)
            && let Some(v) = scores.get(&m.id, level)
        {
            let [_, speed, _, answer, _, _] = &v.measurements;
            card = card.child(
                text(format!("{speed} t/s · {answer} s"))
                    .font(CAPTION)
                    .color(c.muted)
                    .help("Output tokens per second · time to first answer")
                    .truncate(),
            );
        }
        card.child(
            button("score-source", title, c, Action::Show(Panel::Models))
                .help(scores.info().unwrap_or_else(|| title.to_owned()))
                .px(0.)
                .h(26.)
                .child(Icon::Models.draw(14., c.muted))
                .child(
                    text(title.to_owned())
                        .font(CAPTION)
                        .color(c.muted)
                        .shrink()
                        .truncate(),
                ),
        )
    }

    fn picker_footer(&self, choice: Option<&Choice>, narrow: bool) -> El {
        let c = self.data.colors;
        let mut bar = row()
            .gap(4.)
            .px(12.)
            .h(44.)
            .center_y()
            .child(small(
                "pick-model",
                "Compare or enter model ID",
                Icon::Models,
                c,
                Action::Show(Panel::Models),
            ))
            .child(small(
                "picker-usage",
                "Providers and usage",
                Icon::Settings,
                c,
                Action::Show(Panel::Settings),
            ));
        if !narrow {
            bar = bar.child(
                small(
                    "refresh-picker",
                    "Refresh provider models",
                    Icon::Refresh,
                    c,
                    Action::Pick(Input::Refresh),
                )
                .disabled(self.selector.loading || self.selector.tab.is_none()),
            );
        }
        if !narrow && self.active.target.thread.is_some() && self.space() {
            bar = bar.child(small(
                "delegate-provider",
                "Delegate to another provider",
                Icon::People,
                c,
                Action::Show(Panel::Delegate),
            ));
        }
        self.picker_commit(bar, choice)
    }

    fn picker_commit(&self, bar: El, choice: Option<&Choice>) -> El {
        let c = self.data.colors;
        let caption = if self.selector.loading {
            "Refreshing models…".into()
        } else {
            self.picker_usage(choice)
        };
        bar.child(self.picker_account(choice, &caption)).child(
            named(
                "apply-pick",
                if choice.is_some_and(|m| {
                    self.transfers_to(&m.provider) && !self.returns_to(&m.provider)
                }) {
                    "Hand off"
                } else {
                    "Done"
                },
                Icon::Check,
                c,
                Action::Pick(Input::Apply),
            )
            .h(28.)
            .px(8.)
            .disabled(choice.is_none() || self.busy())
            .fill(c.tint),
        )
    }

    fn picker_account(&self, choice: Option<&Choice>, caption: &str) -> El {
        let c = self.data.colors;
        let label = |caption: &str| {
            text(caption.to_owned())
                .font(CAPTION)
                .color(c.muted)
                .min_w(0.)
                .grow(1.)
                .shrink()
                .truncate()
        };
        let Some(p) = choice.and_then(|choice| {
            self.data.profiles.iter().find(|p| {
                p.name == choice.provider && matches!(p.command.as_str(), "codex" | "claude")
            })
        }) else {
            return label(caption);
        };
        let logged_out = matches!(
            self.accounts.known.get(&p.name),
            Some(Ok(omarchycode::AccountStatus::SignedOut))
        );
        let hint = format!("Manage {} account", p.name);
        button(
            "picker-account",
            hint.clone(),
            c,
            Action::Account(crate::accounts::Input::Open(p.name.clone())),
        )
        .min_w(0.)
        .grow(1.)
        .shrink()
        .help(hint)
        .child(self.provider_mark(&p.name, 15.))
        .child(if logged_out {
            label(&format!("{}  ·  Sign in", super::provider_name(&p.name)))
        } else {
            label(caption)
        })
    }
}

impl Studio {
    pub fn model_settings(&self, mut list: El) -> El {
        let c = self.data.colors;
        let target = self
            .selector
            .tab
            .as_deref()
            .unwrap_or(&self.active.provider);
        list = list.child(
            row()
                .center_y()
                .gap(8.)
                .child(
                    text(if self.selector.loading {
                        "Refreshing models…"
                    } else {
                        "Star a favorite or hide a model from this window’s picker."
                    })
                    .font(LABEL)
                    .color(c.muted)
                    .wrap()
                    .grow(1.)
                    .shrink()
                    .min_w(0.),
                )
                .child(
                    small(
                        "refresh-models",
                        "Refresh models",
                        Icon::Refresh,
                        c,
                        Action::Pick(Input::Refresh),
                    )
                    .disabled(self.selector.loading),
                ),
        );
        let tabs = self.model_tabs(target);
        list = list.child(tabs);
        self.model_rows(list, target)
    }
    fn model_rows(&self, mut list: El, target: &str) -> El {
        let c = self.data.colors;
        let Some(p) = self.data.profiles.iter().find(|p| {
            p.name == target && matches!(p.command.as_str(), "codex" | "claude" | "opencode" | "bs")
        }) else {
            return list.child(
                text("Select an account that supports model overrides.")
                    .font(LABEL)
                    .color(c.muted)
                    .wrap(),
            );
        };
        list = list.child(
            row()
                .gap(8.)
                .center_y()
                .child(
                    col()
                        .min_w(0.)
                        .grow(1.)
                        .shrink()
                        .h(38.)
                        .child(self.field("Custom model ID", true)),
                )
                .child(
                    named(
                        "add-model",
                        "Add model",
                        Icon::Add,
                        c,
                        Action::Pick(Input::Add(p.name.clone())),
                    )
                    .fill(c.tint),
                ),
        );
        for m in self.catalog_for(p).into_iter().take(256) {
            list = list.child(self.model_option(m));
        }
        list
    }
    fn model_option(&self, m: Choice) -> El {
        let c = self.data.colors;
        let hidden = self.prefs.hidden.contains(&m.key());
        let mut line = row()
            .gap(7.)
            .center_y()
            .padding(6.)
            .radius(9.)
            .fill(c.rail)
            .child(self.star(&m))
            .child(
                col()
                    .grow(1.)
                    .shrink()
                    .min_w(0.)
                    .gap(3.)
                    .child(text(m.name.clone()).font(TITLE).color(c.text).truncate())
                    .child(text(m.id.clone()).font(CAPTION).color(c.muted).truncate()),
            );
        if self.prefs.custom.contains(&m.key()) {
            line = line.child(small(
                format!("remove-{}", m.row_key()),
                "Remove custom model",
                Icon::X,
                c,
                Action::Pick(Input::Remove(m.provider.clone(), m.id.clone())),
            ));
        }
        line.child(
            button(
                format!("toggle-{}", m.row_key()),
                "Show in picker",
                c,
                Action::Pick(Input::Hide(m.provider, m.id)),
            )
            .help("Show in picker")
            .child(crate::settings::switch(c, !hidden)),
        )
    }

    fn picker_usage(&self, choice: Option<&Choice>) -> String {
        let key = choice.map_or("", |m| m.provider.as_str());
        let provider = super::provider_name(key);
        let usage = self
            .data
            .overview
            .providers
            .iter()
            .find(|v| v.name == key)
            .and_then(|p| p.peak);
        usage.map_or_else(
            || provider.to_owned(),
            |v| format!("{provider}  ·  {:.0}% left", 100. - v),
        )
    }

    fn model_tabs(&self, target: &str) -> El {
        let c = self.data.colors;
        let mut tabs = row().gap(4.).center_y().wrap();
        for p in self
            .data
            .profiles
            .iter()
            .filter(|p| matches!(p.command.as_str(), "codex" | "claude" | "opencode" | "bs"))
            .take(32)
        {
            let mut tab = button(
                format!("models-{}", p.name),
                p.name.clone(),
                c,
                Action::Pick(Input::Tab(Some(p.name.clone()))),
            )
            .child(self.provider_mark(&p.name, 16.))
            .child(text(p.name.clone()).font(LABEL).color(c.text));
            if p.name == target {
                tab = tab.fill(c.tint);
            }
            tabs = tabs.child(tab);
        }

        tabs
    }
}
