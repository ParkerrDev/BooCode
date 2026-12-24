//! A reply's words: Markdown with T3 Code's sizes, and a header with a copy
//! button on every code block.
use crate::{
    Studio,
    controls::{CAPTION, Icon},
    find::Marks,
    theme::Colors,
};
use omarchycode::thread_link::ThreadLink;
use rune::{El, TextStyle, Tx, col, el, row, text};
use rune_kit_core::{CodeFrame, Markdown, MarkdownStyle};
use std::hash::{DefaultHasher, Hash, Hasher};

/// The code block copied last, by its words.
pub type Copied = Option<u64>;

fn digest(source: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    source.hash(&mut hasher);
    hasher.finish()
}

impl Studio {
    pub(crate) fn prose(&self, source: &str, error: bool, marks: Marks<'_>) -> El {
        let c = self.data.colors;
        let body = col().w_full().max_w(self.column_width());
        if !crate::find::formatted(source, self.display.chat.plain || error) {
            return body.child(
                marks.plain(
                    text(source.to_owned())
                        .font(self.message_style())
                        .color(if error { c.error } else { c.text })
                        .wrap_anywhere()
                        .selectable(true),
                    c.background.luminance() < 0.35,
                ),
            );
        }
        let copied = self.pending.code;
        let document = Markdown::new(source)
            .selectable(true)
            .wrap_code(self.options.now.wrap)
            .highlights(marks.markdown())
            .code_frame(move |card, frame| code_card(card, frame, c, copied))
            .code_frame_key((copied, format!("{:?}", (c.text, c.surface))))
            .on_link_tx(|s: &mut Self, url, tx| s.open_words(url, tx));
        body.child(document.render(&self.prose_style()))
    }

    fn prose_style(&self) -> MarkdownStyle {
        let c = self.data.colors;
        let body = self.message_style();
        // T3 Code's headings are 20, 18, 16 and 14 beside a body of 14.
        let heading = |size: f32| {
            TextStyle::new((body.size * size / 14.).round(), 600.)
                .lh((body.size * (size + 8.) / 14.).round())
        };
        MarkdownStyle::neutral(c.background.luminance() < 0.35)
            .text(c.text)
            .muted(c.muted)
            .link(c.signal)
            .body_font(body)
            .heading_font(1, heading(20.))
            .heading_font(2, heading(18.))
            .heading_font(3, heading(16.))
            .heading_font(4, heading(14.))
            .code_block_font(self.code_style())
            .code_block(c.surface, c.line)
            .inline_code_bg(c.surface)
            .inline_code_text(c.signal)
            .rule(c.line)
            .code_block_radius(10.)
    }

    /// A thread opens here, a web page in the browser, and the rest is copied.
    fn open_words(&mut self, url: &str, tx: &mut Tx) {
        if ThreadLink::parse(url).is_some() {
            self.open_link(url, tx);
        } else {
            let web = url.starts_with("https://") || url.starts_with("http://");
            if !web || tx.open_url(url).is_err() {
                tx.copy(url.to_owned());
                self.note = Some("Link copied".into());
            }
        }
    }
}

/// A code block under its language and a copy button.
fn code_card(card: El, frame: &CodeFrame<'_>, c: Colors, copied: Copied) -> El {
    let source = frame.source.to_owned();
    let mark = digest(&source);
    let done = copied == Some(mark);
    let (icon, ink, label) = if done {
        (Icon::Check, c.accent, "Copied")
    } else {
        (Icon::Copy, c.muted, "Copy code")
    };
    let copy = row()
        .key(format!("copy-code-{}", frame.index))
        .role("button")
        .label(label)
        .focusable(true)
        .help(label)
        .w(24.)
        .h(24.)
        .center()
        .radius(c.round(6.))
        .hover(c.text.alpha(0.08))
        .on_press(move |s: &mut Studio, tx: &mut Tx| {
            tx.copy(source.clone());
            s.pending.code = Some(mark);
        })
        .child(icon.draw(13., ink));
    let head = row()
        .center_y()
        .h(28.)
        .px(4.)
        .child(
            text(frame.language.unwrap_or("text").to_owned())
                .font(CAPTION)
                .color(c.muted),
        )
        .child(el().grow(1.))
        .child(copy);
    col()
        .key(format!("code-{}", frame.index))
        .w_full()
        .child(head)
        .child(card)
}
