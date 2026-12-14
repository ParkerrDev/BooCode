use super::{Action, Command, Input, Metric, PlanUsage, Studio, graph};
use crate::controls::{CAPTION, CODE, Icon, LABEL, button, small};
use num_traits::ToPrimitive;
use rune::{El, Tx, col, row, text, text_input};

fn input(cmd: Command) -> Action {
    Action::Pick(Input::Plan(cmd))
}

fn dollars(value: f64) -> String {
    if value < -0.005 {
        format!("-${:.2}", value.abs())
    } else {
        format!("${:.2}", value.abs())
    }
}

fn monthly(cents: Option<u32>) -> String {
    cents.map_or_else(
        || "Set fee".into(),
        |v| format!("{}/mo", dollars(f64::from(v) / 100.)),
    )
}

impl Studio {
    pub(super) fn plan_caption(&self) -> El {
        let c = self.data.colors;
        let plans = &self.selector.plans;
        let report = &plans.report;
        let scores = &self.selector.scores;
        let status = if plans.metric == Metric::Intelligence {
            scores
                .warning()
                .map(str::to_owned)
                .or_else(|| {
                    scores
                        .info()
                        .map(|s| s.lines().next().unwrap_or_default().to_owned())
                })
                .unwrap_or_else(|| "No measurements".into())
        } else if let Some(warning) = &report.warning {
            warning.clone()
        } else if let Some(period) = &report.period {
            let metric = if plans.metric == Metric::Usage {
                "T3 API estimate"
            } else {
                "T3 API estimate less prorated fee"
            };
            format!("{metric} · USD · {period}")
        } else {
            "Reading T3 usage…".into()
        };
        let hint = if plans.metric == Metric::Intelligence {
            scores.info().unwrap_or_default()
        } else {
            let time = report.retrieved.as_deref().unwrap_or("unavailable");
            format!(
                "Local T3 report · {time}\nUses each calendar day in the report, including partial days. Subscription fees come from you."
            )
        };
        text(status)
            .font(CAPTION)
            .color(c.muted)
            .help(hint)
            .wrap_anywhere()
    }

    fn cost_line(&self, usage: &PlanUsage, net: bool, max: f64) -> El {
        let c = self.data.colors;
        let line = row().center_y().gap(7.);
        let Some(usd) = usage.api_usd else {
            let hint = usage.warning.unwrap_or("No report");
            return line.child(text(hint).font(CAPTION).color(c.muted).shrink().truncate());
        };
        let (amount, label) = if net {
            let fee = usage
                .period_fee_usd()
                .map_or_else(|| "fee unknown".into(), dollars);
            (usage.net_usd(), format!("{} less {fee}", dollars(usd)))
        } else {
            (
                Some(usd),
                format!("{} in · {} out", usage.input_tokens, usage.output_tokens),
            )
        };
        let color = if amount.is_some_and(|n| n < 0.) {
            c.error
        } else {
            c.accent
        };
        let bar = amount.and_then(|n| n.abs().to_f32());
        line.child(
            text(label.clone())
                .help(label)
                .w(163.)
                .font(CAPTION)
                .color(c.muted)
                .shrink()
                .min_w(0.)
                .truncate(),
        )
        .child(
            graph(bar, max.to_f32().unwrap_or_default(), color, 6.)
                .min_w(12.)
                .grow(1.),
        )
        .child(
            text(amount.map_or_else(|| "n/a".into(), dollars))
                .font(CODE)
                .min_w(75.)
                .color(c.text),
        )
    }

    pub(super) fn usage_detail(&self, name: &str, usage: &PlanUsage, max: f64) -> El {
        let c = self.data.colors;
        let net = self.selector.plans.metric == Metric::Net;
        let line = self.cost_line(usage, net, max);
        if !net || usage.api_usd.is_none() {
            return line;
        }
        if self.selector.plans.editing.as_deref() == Some(name) {
            return col().gap(4.).child(self.fee_editor()).child(line);
        }
        let fee = monthly(usage.monthly_cents);
        line.child(
            button(
                format!("plan-fee-{name}"),
                format!("Edit monthly fee for {name}"),
                c,
                input(Command::Edit(name.into())),
            )
            .disabled(self.selector.plans.loading || self.selector.plans.editing.is_some())
            .help("Monthly cost after credits and subsidies")
            .h(28.)
            .min_w(95.)
            .fill(c.tint)
            .child(text(fee).font(CAPTION).color(c.text)),
        )
    }

    fn fee_editor(&self) -> El {
        let c = self.data.colors;
        let plans = &self.selector.plans;
        let field = text_input(&plans.amount, CODE)
            .key("plan-amount")
            .single_line()
            .color(c.text)
            .label("Monthly fee in USD after credits and subsidies")
            .placeholder("USD", c.muted)
            .w_full()
            .on_edit(|s: &mut Self| &mut s.selector.plans.amount)
            .on_submit(|s: &mut Self, tx: &mut Tx| s.plan_input(Command::Save, tx));
        let field = row()
            .center_y()
            .h(32.)
            .w(105.)
            .px(6.)
            .radius(6.)
            .border(
                1.,
                if plans.amount.focused {
                    c.signal
                } else {
                    c.line
                },
            )
            .child(field);
        row()
            .center_y()
            .gap(6.)
            .flex_wrap()
            .child(text("Monthly USD after credits").font(LABEL).color(c.text))
            .child(field)
            .child(
                button("plan-save", "Save monthly fee", c, input(Command::Save))
                    .fill(c.tint)
                    .disabled(plans.loading)
                    .child(
                        text(if plans.amount.text.trim().is_empty() {
                            "Clear"
                        } else {
                            "Save"
                        })
                        .font(LABEL)
                        .color(c.text),
                    ),
            )
            .child(
                small("plan-cancel", "Cancel", Icon::X, c, input(Command::Cancel))
                    .disabled(plans.loading),
            )
    }
}
