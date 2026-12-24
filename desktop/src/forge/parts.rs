//! Small pieces the pages share: 24 point buttons, chips, meta lines, menus.
use super::{Input, Open, act, marks::draw};
use crate::{
    Studio,
    controls::{CAPTION, CODE, Icon, LABEL, TITLE, button},
    theme::Colors,
};
use omarchycode::github::forge::{Label, elapsed};
use rune::{Color, El, TextEdit, TextStyle, col, row, text, text_input};

pub const TINY: TextStyle = TextStyle::new(11., 400.);
pub const STRONG: TextStyle = TextStyle::new(12., 500.);
pub const MONO: TextStyle = TextStyle::new(12., 400.).mono();
pub const DIGITS: TextStyle = TextStyle::new(11., 400.).mono();
pub const PROSE: TextStyle = TextStyle::new(13., 400.).lh(20.);

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|age| i64::try_from(age.as_secs()).ok())
        .unwrap_or_default()
}

pub fn ago(then: i64) -> String {
    elapsed(now(), then)
}

pub fn quiet(words: impl Into<String>, c: Colors) -> El {
    text(words.into()).font(CAPTION).color(c.muted)
}

/// T3 Code's ghost `xs` button with words.
pub fn ghost(key: impl Into<String>, label: impl Into<String>, c: Colors, input: Input) -> El {
    let label = label.into();
    button(key, label.clone(), c, act(input))
        .h(24.)
        .px(8.)
        .gap(5.)
        .child(text(label).font(STRONG).color(c.text))
}

pub fn outline(key: impl Into<String>, label: impl Into<String>, c: Colors, input: Input) -> El {
    ghost(key, label, c, input)
        .fill(c.text.alpha(0.03))
        .border(1., c.edge)
}

pub fn filled(key: impl Into<String>, label: impl Into<String>, c: Colors, input: Input) -> El {
    let label = label.into();
    button(key, label.clone(), c, act(input))
        .h(24.)
        .px(9.)
        .gap(5.)
        .fill(c.accent)
        .hover(c.accent.mix(c.text, 0.09))
        .press(c.accent.mix(c.background, 0.18))
        .child(text(label).font(STRONG).color(c.ink()))
}

pub fn danger(key: impl Into<String>, label: impl Into<String>, c: Colors, input: Input) -> El {
    let label = label.into();
    button(key, label.clone(), c, act(input))
        .h(24.)
        .px(9.)
        .fill(c.error.alpha(0.12))
        .border(1., c.error.alpha(0.4))
        .child(text(label).font(STRONG).color(c.error))
}

/// A 24 point square with one icon.
pub fn square(
    key: impl Into<String>,
    label: &'static str,
    mark: &'static rune::Icon,
    c: Colors,
    input: Input,
) -> El {
    button(key, label, c, act(input))
        .w(24.)
        .h(24.)
        .px(0.)
        .center()
        .help(label)
        .child(draw(mark, 14., c.muted))
}

/// T3 Code's segmented choice.
pub fn segments(key: &str, items: &[(&str, bool, Input)], c: Colors) -> El {
    let mut track = row()
        .padding(2.)
        .gap(2.)
        .radius(c.round(8.))
        .fill(c.text.alpha(0.06));
    for (at, (label, on, input)) in items.iter().enumerate() {
        let tone = if *on { c.text } else { c.muted };
        let mut item = button(format!("{key}-{at}"), *label, c, act(input.clone()))
            .h(24.)
            .px(10.)
            .radius(c.round(6.))
            .a11y_selected(*on)
            .child(text((*label).to_owned()).font(STRONG).color(tone));
        if *on {
            item = item.fill(if c.dark() {
                c.text.alpha(0.12)
            } else {
                c.background
            });
        }
        track = track.child(item);
    }
    track
}

/// A label in its own GitHub color, kept readable on this theme.
pub fn label(label: &Label, more: usize, c: Colors) -> El {
    let hue = label.color.map_or(c.muted, Color::srgb);
    let tint = label.color.is_some();
    let ink = if !tint {
        c.muted
    } else if c.dark() {
        hue.mix(Color::WHITE, 0.45)
    } else {
        hue.mix(Color::BLACK, 0.6)
    };
    let mut chip = row()
        .h(17.)
        .px(6.)
        .gap(4.)
        .center_y()
        .max_w(160.)
        .min_w(0.)
        .shrink()
        .radius(c.soft(9.))
        .fill(hue.alpha(if tint { 0.16 } else { 0.1 }))
        .border(1., hue.alpha(if tint { 0.34 } else { 0.2 }))
        .child(
            text(label.name.clone())
                .font(TINY)
                .color(ink)
                .shrink()
                .truncate(),
        );
    if more > 0 {
        chip = chip.child(text(format!("+{more}")).font(TINY).color(ink));
    }
    chip
}

pub fn changed(added: u64, removed: u64, c: Colors) -> El {
    use super::marks::Tone;
    row()
        .gap(5.)
        .child(
            text(format!("+{added}"))
                .font(DIGITS)
                .color(Tone::Good.color(c)),
        )
        .child(
            text(format!("-{removed}"))
                .font(DIGITS)
                .color(Tone::Bad.color(c)),
        )
}

/// The words of a menu line, with what is drawn before them.
pub struct Words(Option<El>, String);

impl From<&str> for Words {
    fn from(words: &str) -> Self {
        Self(None, words.to_owned())
    }
}

impl From<String> for Words {
    fn from(words: String) -> Self {
        Self(None, words)
    }
}

impl<T: Into<String>> From<(El, T)> for Words {
    fn from((mark, words): (El, T)) -> Self {
        Self(Some(mark), words.into())
    }
}

/// One line of a menu: an icon, words and what is chosen.
pub fn choice(
    key: impl Into<String>,
    words: impl Into<Words>,
    on: bool,
    c: Colors,
    input: Input,
) -> El {
    let Words(mark, label) = words.into();
    let mut line = button(key, label.clone(), c, act(input))
        .h(30.)
        .px(8.)
        .gap(8.)
        .w_full()
        .children(mark)
        .child(
            text(label)
                .font(LABEL)
                .color(c.text)
                .min_w(0.)
                .grow(1.)
                .shrink()
                .truncate(),
        );
    if on {
        line = line.child(Icon::Check.draw(14., c.text));
    }
    line
}

pub fn heading(label: &str, c: Colors) -> El {
    text(label.to_owned())
        .font(STRONG)
        .color(c.muted)
        .padding(8.)
        .pb(4.)
}

pub fn divide(c: Colors) -> El {
    rune::el().h(1.).my(4.).fill(c.text.alpha(0.08))
}

/// What a list or panel says when it has nothing to show.
pub fn blank(title: &str, detail: &str, tools: Option<El>, c: Colors) -> El {
    col()
        .grow(1.)
        .w_full()
        .center()
        .gap(6.)
        .padding(24.)
        .child(text(title.to_owned()).font(TITLE).color(c.text))
        .child(
            text(detail.to_owned())
                .font(LABEL)
                .color(c.muted)
                .max_w(380.)
                .wrap(),
        )
        .children(tools.map(|tools| tools.mt(8.)))
}

/// Text inside HTML comments is for the author's editor, not the reader.
pub fn clean(body: &str) -> String {
    let mut rest = body;
    let mut kept = String::with_capacity(body.len());
    for _ in 0..200 {
        let Some((before, after)) = rest.split_once("<!--") else {
            break;
        };
        kept.push_str(before);
        rest = after.split_once("-->").map_or("", |(_, tail)| tail);
    }
    kept.push_str(rest);
    kept.replace("\r\n", "\n").trim().to_owned()
}

/// Where a text field of the open item keeps its words.
type Held = fn(&mut Open) -> &mut TextEdit;

/// A field of the open item, `lines` tall until its words need more.
pub struct Area<'a> {
    pub key: &'a str,
    pub edit: &'a TextEdit,
    pub hint: &'a str,
    pub lines: usize,
    pub held: Held,
}

impl Studio {
    /// What someone wrote on GitHub, as Markdown. Its links open where they
    /// lead.
    pub fn writing(&self, source: &str) -> El {
        use rune_kit_core::{Markdown, MarkdownStyle};
        let c = self.data.colors;
        let style = MarkdownStyle::neutral(c.dark())
            .text(c.text)
            .muted(c.muted)
            .link(c.signal)
            .body_font(PROSE)
            .code_block_font(CODE)
            .code_block(c.surface, c.line)
            .inline_code_bg(c.surface)
            .inline_code_text(c.signal)
            .rule(c.line)
            .code_block_radius(8.);
        let document =
            Markdown::new(clean(source))
                .selectable(true)
                .on_link_tx(|s: &mut Self, url, tx| {
                    s.act(act(Input::Browse(url.to_owned())), tx);
                });
        col().w_full().min_w(0.).child(document.render(&style))
    }

    /// A field of the open item that grows with its words. Ctrl Enter sends.
    pub fn area(
        &self,
        Area {
            key,
            edit,
            hint,
            lines,
            held,
        }: Area,
        send: Input,
    ) -> El {
        let c = self.data.colors;
        let field = text_input(edit, PROSE)
            .key(key.to_owned())
            .label(hint)
            .placeholder(hint, c.muted)
            .color(c.text)
            .w_full()
            .wrap_anywhere()
            .on_edit_opt(move |s: &mut Self| s.desk_mut().open.as_mut().map(held))
            .on_input_key(move |s: &mut Self, ev, tx| {
                let enter = ev.key == rune::Key::Enter && (ev.mods.ctrl || ev.mods.cmd);
                if enter {
                    s.act(act(send.clone()), tx);
                }
                enter
            });
        col()
            .w_full()
            .px(10.)
            .py(8.)
            .radius(c.round(8.))
            .fill(c.text.alpha(0.03))
            .border(
                1.,
                if edit.focused {
                    c.signal.alpha(0.6)
                } else {
                    c.edge
                },
            )
            .child(rune::auto_grow(field, lines, 12))
    }
}

#[cfg(test)]
mod tests {
    use super::clean;

    #[test]
    fn hidden_comments_are_not_shown() {
        assert_eq!(clean("a<!-- one -->b\r\n<!-- two\n -->c"), "ab\nc");
        assert_eq!(clean("a<!-- never closed"), "a");
        assert_eq!(clean("plain"), "plain");
    }
}
