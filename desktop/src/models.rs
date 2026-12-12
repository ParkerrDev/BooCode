use crate::{
    Action, Change, Panel, Studio,
    controls::{CAPTION, CODE, Icon, LABEL, button, named, primary, scroll},
};
use omarchycode::{Comparison, Variant};
use rune::{El, TextEdit, Tx, col, row, text};

impl Studio {
    pub(super) fn copy_scores(&self, tx: &mut Tx) {
        if let Some(result) = &self.models {
            tx.copy(result.report());
        }
    }

    pub(super) fn accept_models(
        &mut self,
        target: crate::Target,
        provider: &str,
        result: Result<Comparison, String>,
    ) {
        self.pending.search = false;
        if self.panel == Some(Panel::Models)
            && target == self.active.target
            && provider == self.active.provider
        {
            match result {
                Ok(list) => self.models = Some(list),
                Err(e) => self.note = Some(e),
            }
        }
    }

    fn selected_variant(&self) -> Option<&Variant> {
        self.models.as_ref()?.variants.get(self.variant?)
    }

    pub(super) fn clear_variant(&mut self) {
        self.variant = None;
        self.name = TextEdit::new(
            self.active
                .target
                .thread
                .and_then(|id| self.thread(id))
                .and_then(|t| t.model.clone())
                .unwrap_or_default(),
        );
    }

    pub(super) fn pick_variant(&mut self, index: usize, tx: &mut Tx) {
        if self.panel != Some(Panel::Models) || self.pending.search {
            return;
        }
        let Some(link) = self
            .models
            .as_ref()
            .and_then(|m| m.variants.get(index))
            .and_then(|v| v.link.as_ref())
            .filter(|l| l.provider() == self.active.provider)
        else {
            return;
        };
        if self.variant == Some(index) {
            self.clear_variant();
        } else {
            self.variant = Some(index);
            self.name = TextEdit::new(link.saved().unwrap_or_default().to_owned());
        }
        tx.focus("name", false);
    }

    pub(super) fn set_model(&mut self) {
        if self.panel != Some(Panel::Models) || self.busy() || self.pending.search {
            return;
        }
        let model = self.name.text.trim();
        if let Some(variant) = self.selected_variant() {
            let Some(link) = variant
                .link
                .as_ref()
                .filter(|l| l.provider() == self.active.provider)
            else {
                self.note = Some("Search again for the current provider.".into());
                return;
            };
            if model.is_empty() {
                self.note = Some("Enter the model ID used by this provider.".into());
                return;
            }
            self.write(Change::Link(
                self.active.target,
                Box::new(link.clone()),
                model.to_owned(),
            ));
            return;
        }
        if model.is_empty() && self.active.target.thread.is_none() {
            self.note = Some("This pane already uses the provider default.".into());
            return;
        }
        self.write(Change::Model(
            self.active.target,
            self.active.provider.clone(),
            (!model.is_empty()).then(|| model.to_owned()),
        ));
    }

    pub(super) fn models(&self) -> El {
        let c = self.data.colors;
        let selected = self.selected_variant();
        let provider = &self.active.provider;
        let hint = selected.map_or_else(
            || format!("{provider} · Select a result or enter a model ID. Clear the ID to use the default."),
            |v| format!("{provider} · {} · Use the exact ID for this variant. Select it again to cancel.",v.name)
        );
        let action = if selected.is_some() {
            "Save and apply"
        } else {
            "Apply to pane"
        };
        let mut content = col()
            .grow(1.)
            .min_h(0.)
            .gap(12.)
            .child(self.search("Search language models"))
            .child(
                row()
                    .center_y()
                    .gap(8.)
                    .child(self.provider_mark(provider, 18.))
                    .child(
                        text(hint)
                            .font(LABEL)
                            .color(c.muted)
                            .min_w(0.)
                            .shrink()
                            .wrap_anywhere(),
                    ),
            )
            .child(
                row()
                    .center_y()
                    .gap(10.)
                    .child(self.field("Provider model ID", true))
                    .child(primary("set-model", action, c, Action::SetModel).disabled(
                        self.busy()
                            || self.pending.search
                            || (selected.is_some() && self.name.text.trim().is_empty()),
                    )),
            );
        if let Some(result) = &self.models {
            content = content.child(self.measurements(result));
        }
        content
    }

    fn measurements(&self, result: &Comparison) -> El {
        let c = self.data.colors;
        let mut list = scroll("results").gap(16.);
        let timestamp = if result.retrieved.ends_with("+00:00") {
            result
                .retrieved
                .get(..19)
                .map(|t| format!("{} UTC", t.replace('T', " ")))
        } else {
            None
        };
        let heading = format!(
            "Highest Intelligence Index first · version {} · performance v3\n{} · {}",
            result.version,
            timestamp.as_ref().unwrap_or(&result.retrieved),
            result.source
        );
        if let Some(note) = &result.warning {
            list = list.child(
                text(note.clone())
                    .color(c.accent)
                    .font(CAPTION)
                    .wrap_anywhere(),
            );
        }
        list = list.child(
            row()
                .w_full()
                .center_y()
                .gap(8.)
                .child(
                    text(heading)
                        .grow(1.)
                        .min_w(0.)
                        .font(CAPTION)
                        .color(c.muted)
                        .wrap_anywhere(),
                )
                .child(named(
                    "copy-results",
                    "Copy results",
                    Icon::Copy,
                    c,
                    Action::CopyModels,
                )),
        );
        if result.variants.is_empty() {
            list = list.child(
                text("No measured models matched.")
                    .font(LABEL)
                    .color(c.text),
            );
        }
        for (index, variant) in result.variants.iter().enumerate() {
            list = list.child(self.measurement(index, variant));
        }
        list
    }

    fn measurement(&self, index: usize, variant: &Variant) -> El {
        let c = self.data.colors;
        let selected = self.variant == Some(index);
        let ink = if selected { c.accent } else { c.text };
        let name = &variant.name;
        let status = if selected {
            "Selected"
        } else if let Some(link) = &variant.link {
            link.saved().unwrap_or("Select")
        } else {
            "No variant ID"
        };
        let choice = button(
            format!("variant-{index}"),
            format!("{name} · {status}"),
            c,
            Action::PickVariant(index),
        )
        .w_full()
        .disabled(variant.link.is_none())
        .child(
            text(name.clone())
                .font(LABEL)
                .grow(1.)
                .min_w(0.)
                .truncate()
                .color(ink),
        )
        .child(
            text(status.to_owned())
                .font(CAPTION)
                .shrink()
                .truncate()
                .color(ink),
        );
        let choice = if selected {
            choice.fill(c.tint)
        } else {
            choice
        };
        col()
            .w_full()
            .gap(4.)
            .child(choice.help(format!("{}\n{}", name, variant.url)))
            .child(self.numbers(variant))
    }

    fn numbers(&self, variant: &Variant) -> El {
        let c = self.data.colors;
        let mut line = row().w_full().px(9.).flex_wrap().gap(8.);
        let headings = [
            "Index",
            "Tokens/s",
            "First token (s)",
            "First answer (s)",
            "Input $/1M",
            "Output $/1M",
        ];
        for (label, value) in headings.iter().zip(&variant.measurements) {
            line = line.child(
                col()
                    .w(98.)
                    .grow(1.)
                    .gap(2.)
                    .child(text(*label).font(CAPTION).color(c.muted))
                    .child(
                        text(value.clone())
                            .font(CODE)
                            .color(c.text)
                            .selectable(true),
                    ),
            );
        }
        line
    }
}
