use crate::{
    Action, Panel, Studio,
    controls::{CAPTION, Icon, LABEL, button, named, scroll},
};
use rune::{Align, El, Side, Tx, col, el, row, text, text_input};

impl Studio {
    pub fn picker(&self) -> El {
        let c = self.data.colors;
        let filter = self.picker_filter();
        let query = self.field.text.trim().to_lowercase();
        let (items, height) = self.picker_items(&query);
        let delegate = self.active.target.thread.is_some() && self.space();
        let extra = if delegate { 183. } else { 145. };
        let mut card = col()
            .key("model-picker")
            .w(324.)
            .h((extra + height).min(402.))
            .gap(4.)
            .padding(8.)
            .fill(c.rail)
            .radius(15.)
            .border(1., c.line)
            .anchored_fit(
                format!("pane-{}/providers", self.active.number),
                Side::Top,
                Align::End,
                7.,
            )
            .modal_tx(true, |s: &mut Self, tx| s.dismiss(tx))
            .child(filter)
            .child(el().h(1.).fill(c.line))
            .child(items)
            .child(el().h(1.).fill(c.line));
        if delegate {
            card = card.child(named(
                "delegate-provider",
                "Delegate to another provider",
                Icon::People,
                c,
                Action::Show(Panel::Delegate),
            ));
        }
        card.child(named(
            "pick-model",
            "Compare or enter model ID",
            Icon::Models,
            c,
            Action::Show(Panel::Models),
        ))
        .child(named(
            "picker-usage",
            "Providers and usage",
            Icon::Sliders,
            c,
            Action::Show(Panel::Providers),
        ))
    }

    fn picker_filter(&self) -> El {
        let c = self.data.colors;
        let field = text_input(&self.field, LABEL)
            .key("picker-filter")
            .single_line()
            .label("Search providers and recent models")
            .placeholder("Search providers and models", c.muted)
            .color(c.text)
            .min_w(0.)
            .grow(1.)
            .shrink()
            .on_edit(|s: &mut Studio| &mut s.field);
        row()
            .h(37.)
            .px(8.)
            .gap(9.)
            .center_y()
            .child(Icon::Search.draw(16., c.muted))
            .child(field)
    }

    fn quick_provider(&self, p: &omarchycode::Provider, current: bool) -> El {
        let c = self.data.colors;
        let mut item = button(
            format!("choose-{}", p.name),
            p.name.clone(),
            c,
            Action::Choose(p.name.clone()),
        )
        .gap(10.)
        .child(self.provider_mark(&p.name, 18.))
        .child(
            text(p.name.clone())
                .font(LABEL)
                .color(c.text)
                .truncate()
                .min_w(0.)
                .shrink()
                .grow(1.),
        );
        if let Some(used) = p.peak {
            item = item.child(
                text(format!("{:.0}% left", 100. - used))
                    .font(CAPTION)
                    .color(c.muted),
            );
        }
        if current {
            item = item.child(Icon::Check.draw(15., c.signal));
        }
        item
    }

    fn quick_model(&self, t: &omarchycode::Thread, id: &str) -> El {
        let c = self.data.colors;

        button(
            format!("model-{}", t.id),
            id,
            c,
            Action::RecentModel(id.to_owned()),
        )
        .disabled(self.busy())
        .child(self.provider_mark(&t.provider, 16.))
        .child(
            text(id)
                .color(c.text)
                .font(LABEL)
                .truncate()
                .min_w(0.)
                .shrink(),
        )
    }

    fn picker_items(&self, q: &str) -> (El, f32) {
        let c = self.data.colors;
        let fixed = self.active.target.thread.is_some();
        let mut list = scroll("picker-entries").gap(2.);
        let mut height = 0_f32;
        for p in self.data.overview.providers.iter().take(64) {
            let current = p.name == self.active.provider;
            if (!fixed || current) && p.name.to_lowercase().contains(q) {
                list = list.child(self.quick_provider(p, current));
                height += 36.;
            }
        }
        let mut seen = std::collections::BTreeSet::new();
        for t in self
            .data
            .overview
            .threads
            .iter()
            .take(256)
            .filter(|t| t.provider == self.active.provider)
        {
            let Some(id) = t
                .model
                .as_deref()
                .filter(|id| id.to_lowercase().contains(q))
            else {
                continue;
            };
            if !seen.insert(id) {
                continue;
            }
            if seen.len() == 1 {
                height += 30.;
                list = list.child(
                    text(format!("Recent · {}", self.active.provider))
                        .font(CAPTION)
                        .color(c.muted)
                        .px(9.)
                        .py(6.),
                );
            }
            height += 36.;
            list = list.child(self.quick_model(t, id));
            if seen.len() >= 8 {
                break;
            }
        }
        if height > 0. {
            (list, height)
        } else {
            (
                list.child(
                    text("No matching providers or models")
                        .color(c.muted)
                        .font(LABEL)
                        .padding(9.),
                ),
                42.,
            )
        }
    }

    pub fn use_model(&mut self, id: String, tx: &mut Tx) {
        if self.panel == Some(Panel::Picker) && !self.busy() {
            self.show(Panel::Models, tx);
            self.name = rune::TextEdit::new(id);
            self.set_model();
        }
    }
}
