use crate::{
    Studio,
    controls::{CAPTION, Icon, LABEL, TITLE},
};
use num_traits::ToPrimitive;
use omarchycode::{Provider, ProviderLimit};
use rune::{El, col, el, row, text};
use time::{OffsetDateTime, UtcOffset, format_description::well_known::Rfc3339};

impl Studio {
    pub fn provider_summary(&self, p: &Provider, selected: bool) -> El {
        let c = self.data.colors;
        let mut heading = row()
            .center_y()
            .gap(10.)
            .child(self.provider_mark(&p.name, 21.))
            .child(
                text(p.name.clone())
                    .font(TITLE)
                    .color(c.text)
                    .truncate()
                    .shrink()
                    .min_w(0.),
            );
        if selected {
            heading = heading.child(Icon::Check.draw(16., c.signal));
        }
        if p.limits.is_empty() {
            return heading.child(el().grow(1.)).child(
                text(p.usage_status.clone())
                    .font(LABEL)
                    .color(c.muted)
                    .shrink()
                    .wrap(),
            );
        }
        let mut sheet = col().gap(13.).child(heading);
        for limit in p.limits.iter().take(13) {
            sheet = sheet.child(self.meter(limit));
        }
        sheet
    }

    fn meter(&self, limit: &ProviderLimit) -> El {
        let c = self.data.colors;
        let mut line = row()
            .center_y()
            .gap(8.)
            .child(
                text(limit.label.clone())
                    .font(LABEL)
                    .color(c.text)
                    .truncate()
                    .min_w(0.)
                    .shrink(),
            )
            .child(el().grow(1.));
        if let Some(used) = limit.used {
            line = line.child(
                text(format!("{used:.0}% used"))
                    .font(CAPTION)
                    .color(c.muted),
            );
        }
        let mut cell = col().gap(6.).child(line);
        if let Some(value) = limit.used.and_then(|value| value.to_f32()) {
            let amount = value.clamp(0., 100.);
            let color = if value >= 100. { c.error } else { c.signal };
            let bar = row()
                .h(4.)
                .w_full()
                .radius(2.)
                .fill(c.text.alpha(0.11))
                .child(el().w(0.).grow(amount).h(4.).radius(2.).fill(color))
                .child(el().w(0.).grow(100. - amount));
            cell = cell.child(bar);
        }
        if let Some(at) = &limit.resets_at {
            let reset = format!(
                "{} · {}",
                if limit.credit {
                    "Next expiry"
                } else {
                    "Resets"
                },
                timestamp(at)
            );
            cell = cell.child(text(reset).font(CAPTION).color(c.muted).wrap_anywhere());
        }
        cell
    }
}

pub(crate) fn timestamp(raw: &str) -> String {
    let Ok(t) = OffsetDateTime::parse(raw, &Rfc3339) else {
        return raw.into();
    };
    let Some(t) = t.checked_to_offset(UtcOffset::UTC) else {
        return raw.into();
    };
    format!(
        "{} {}, {} at {:02}:{:02} UTC",
        t.month(),
        t.day(),
        t.year(),
        t.hour(),
        t.minute()
    )
}
