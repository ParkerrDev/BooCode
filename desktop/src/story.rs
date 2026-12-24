//! What `BooCode` itself did, in the conversation: an Action answered, an
//! Action or skill was learned, or a self-improvement run looked at a reply.
use crate::{
    Studio,
    controls::{CAPTION, Icon, LABEL},
    threads::clock,
};
use omarchycode::{
    Message,
    story::{Happened, Kind},
};
use rune::{El, col, row, text};

fn icon(kind: Kind) -> Icon {
    match kind {
        Kind::ActionRan => Icon::Actions,
        Kind::ActionLearned => Icon::Flask,
        Kind::ActionChanged => Icon::Refresh,
        Kind::Improvement => Icon::Sparkle,
        Kind::SkillCreated => Icon::Star,
        Kind::SkillChanged => Icon::Edit,
        Kind::SkillUndone => Icon::UndoEdit,
    }
}

impl Studio {
    /// Events below one message, or with `None` those from before the first.
    pub fn story_rows(&self, thread: i64, after: Option<i64>) -> Option<El> {
        let history = self.data.histories.get(&thread)?;
        let rows: Vec<El> = history
            .story
            .iter()
            .filter(|event| event.after == after)
            .take(64)
            .map(|event| self.story_row(event))
            .collect();
        (!rows.is_empty()).then(|| {
            col()
                .key(format!(
                    "story-below-{thread}-{}",
                    after.unwrap_or_default()
                ))
                .max_w(self.column_width())
                .w_full()
                .gap(2.)
                .children(rows)
        })
    }

    /// Events before the first message, for the oldest page.
    pub fn story_start(&self, thread: i64, messages: &[Message], older: Option<i64>) -> Option<El> {
        if older.is_some() && !messages.is_empty() {
            return None;
        }
        self.story_rows(thread, None)
    }

    fn story_row(&self, event: &Happened) -> El {
        let c = self.data.colors;
        let key = format!("story-{}", event.id);
        let words = text(event.title.clone())
            .font(LABEL)
            .color(c.muted)
            .min_w(0.)
            .shrink()
            .truncate();
        let stamp = text(clock::stamp(self.now(), event.at, self.data.sidebar.offset))
            .font(CAPTION)
            .color(c.muted)
            .group_opacity(0., 1.);
        let more = !event.detail.is_empty();
        let label = (icon(event.kind), event.title.as_str());
        let line = row()
            .center_y()
            .gap(8.)
            .child(self.log_row(key.clone(), label, more, words))
            .child(stamp);
        let block = col()
            .key(format!("{key}-row"))
            .hover_group()
            .w_full()
            .gap(4.)
            .child(line);
        if !more || !self.work.folds.contains(&key) {
            return block;
        }
        let detail = text(event.detail.clone()).font(LABEL).color(c.muted);
        block.child(self.detail_box(&key).child(detail.wrap_anywhere()))
    }
}
