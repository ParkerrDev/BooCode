mod browse;
mod chart;
pub(crate) mod fixture;
mod map;
pub(crate) mod plans;
pub(crate) mod scores;
pub(crate) mod sources;
use crate::{
    Action, Change, Panel, Studio,
    controls::{CODE, Icon, LABEL, small},
};
use omarchycode::{Comparison, Variant};
use rune::{El, TextEdit, Tx, col, row, text};

impl Studio {
    pub(super) fn copy_scores(&self, tx: &mut Tx) {
        if let Some(result) = &self.models {
            tx.copy(format!("{}\n{}", self.ranking.title(), result.report()));
        }
    }

    pub(super) fn accept_models(
        &mut self,
        target: crate::Target,
        provider: &str,
        request: u64,
        result: Result<Comparison, String>,
    ) {
        if self.pending.benchmark != Some(request) {
            return;
        }
        self.pending.benchmark = None;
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
        if self.panel != Some(Panel::Models) {
            self.selector.reference = None;
            self.selector.plans.visible = false;
        }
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
        if self.panel != Some(Panel::Models) {
            return;
        }
        let Some(v) = self.models.as_ref().and_then(|m| m.variants.get(index)) else {
            return;
        };
        if self.variant == Some(index) {
            self.clear_variant();
        } else {
            let id = v
                .link
                .as_ref()
                .and_then(omarchycode::ModelLink::saved)
                .map(str::to_owned)
                .or_else(|| self.compatible(v).map(|m| m.0))
                .unwrap_or_default();
            self.variant = Some(index);
            self.name = TextEdit::new(id);
            tx.scroll_into_view(format!("variant-details-{index}"));
        }
        tx.focus("name", false);
    }

    pub(super) fn set_model(&mut self) {
        if self.panel != Some(Panel::Models) || self.busy() {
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
            if let Some((id, level)) = self.compatible(variant)
                && model == id
            {
                self.write(Change::Pick(
                    self.active.target,
                    self.active.provider.clone(),
                    Some(id),
                    level,
                ));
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

    pub(super) fn compare_model(&mut self, tx: &mut Tx) {
        if self.panel == Some(Panel::Models) && self.selector.reference.take().is_none() {
            self.selector.reference = self.selected_variant().cloned();
            self.clear_variant();
            tx.scroll_to_instant("results", 0., 0.);
            tx.focus("field", false);
        }
    }

    pub(super) fn models(&self) -> El {
        if self.selector.plans.visible {
            return self.plans();
        }
        let body = match self.selector.sources.current {
            omarchycode::ModelSource::Analysis => self.board(),
            other => self.browse_source(other),
        };
        col()
            .grow(1.)
            .min_h(0.)
            .gap(10.)
            .child(self.source_switch())
            .child(body)
    }

    fn board(&self) -> El {
        let c = self.data.colors;
        let mut content = col()
            .grow(1.)
            .min_h(0.)
            .gap(8.)
            .child(self.model_search())
            .child(self.ranking_bar());
        if let Some(reference) = &self.selector.reference
            && self.variant.is_none()
        {
            content = content.child(self.compare_hint(reference));
        }
        if let Some(result) = &self.models {
            content = content.child(self.measurements(result));
        } else if self.pending.benchmark.is_some() {
            content = content.child(
                text("Loading the public leaderboard…")
                    .font(LABEL)
                    .color(c.muted),
            );
        }
        content.child(self.apply_row())
    }

    fn model_search(&self) -> El {
        let c = self.data.colors;
        row()
            .center_y()
            .gap(6.)
            .child(
                self.search("Filter measured models")
                    .grow(1.)
                    .shrink()
                    .min_w(0.),
            )
            .child(
                crate::controls::button(
                    "model-plans",
                    "Plans",
                    c,
                    Action::Pick(crate::picker::Input::Plans),
                )
                .help("Compare account intelligence, T3 usage and subscription value")
                .child(text("Plans").font(LABEL).color(c.text)),
            )
            .child(
                small(
                    "copy-results",
                    "Copy results",
                    Icon::Copy,
                    c,
                    Action::CopyModels,
                )
                .disabled(self.models.is_none()),
            )
            .child(small(
                "open-analysis",
                "Open Artificial Analysis in browser",
                Icon::Expand,
                c,
                Action::Pick(crate::picker::Input::Website),
            ))
    }

    fn apply_row(&self) -> El {
        let c = self.data.colors;
        let selected = self.selected_variant();
        let pair = selected.and_then(|v| self.compatible(v));
        let caption = if let Some((id, Some(level))) = &pair
            && id == self.name.text.trim()
        {
            format!("Use {}", crate::picker::effort_label(level))
        } else if selected.is_some() {
            "Save and apply".into()
        } else {
            "Apply".into()
        };
        let unavailable =
            selected.is_some_and(|v| v.link.is_none() || self.name.text.trim().is_empty());
        row()
            .center_y()
            .gap(8.)
            .child(
                self.provider_mark(&self.active.provider, 18.)
                    .help(self.active.provider.clone()),
            )
            .child(match &pair {
                // A matched row needs no typing: show the model it will use.
                Some((id, _)) if id == self.name.text.trim() => row()
                    .key("matched-model")
                    .grow(1.)
                    .min_w(0.)
                    .shrink()
                    .h(44.)
                    .px(14.)
                    .center_y()
                    .radius(8.)
                    .fill(c.surface)
                    .border(1., c.line)
                    .help("Matched from this benchmark row")
                    .child(text(id.clone()).font(CODE).color(c.text).truncate()),
                _ => self.field("Provider model ID", true),
            })
            .child(
                crate::controls::button("set-model", caption.clone(), c, Action::SetModel)
                    .fill(c.accent)
                    .disabled(self.busy() || unavailable)
                    .child(text(caption).font(LABEL).color(c.ink())),
            )
    }
}

#[cfg(test)]
mod tests;
