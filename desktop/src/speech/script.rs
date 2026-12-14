use anyhow::{Result, ensure};
use pulldown_cmark::{Event, Parser, Tag, TagEnd};
use std::ops::Range;

const MAX_BODY: usize = 512 * 1024;
const MAX_PARTS: usize = 512;

#[derive(Debug)]
pub(super) struct Part {
    pub text: String,
    pub span: Range<usize>,
}

#[derive(Default)]
struct Script {
    parts: Vec<Part>,
    text: String,
    span: Range<usize>,
    separated: bool,
}

impl Script {
    fn finish(&mut self) -> Result<()> {
        if !self.text.is_empty() {
            ensure!(
                self.parts.len() < MAX_PARTS,
                "Select a shorter passage to read"
            );
            self.parts.push(Part {
                text: std::mem::take(&mut self.text),
                span: self.span.clone(),
            });
        }
        self.separated = false;
        Ok(())
    }

    fn add(&mut self, word: &str, range: Range<usize>) -> Result<()> {
        for (offset, ch) in word.char_indices().take(MAX_BODY) {
            if ch.is_whitespace() || ch.is_control() {
                self.separated = true;
                if self.text.len() >= 240
                    || (self.text.len() >= 110 && self.text.ends_with(['.', '!', '?']))
                {
                    self.finish()?;
                }
                continue;
            }
            if self.text.len() >= 480 {
                self.finish()?;
            }
            let at = range
                .start
                .saturating_add(offset)
                .min(range.end.saturating_sub(1));
            if self.text.is_empty() {
                self.span.start = at;
            } else if self.separated {
                self.text.push(' ');
            }
            self.separated = false;
            self.span.end = at.saturating_add(ch.len_utf8()).min(range.end);
            // Neither Apple speech directives nor phonetic substitution tags should execute.
            self.text.push(match ch {
                '[' => '(',
                ']' => ')',
                _ => ch,
            });
        }
        Ok(())
    }

    fn append(
        &mut self,
        body: &str,
        source: Range<usize>,
        content: &str,
        from: usize,
    ) -> Result<()> {
        if source.end <= from {
            return Ok(());
        }
        let raw = body.get(source.clone()).unwrap_or_default();
        let base = source
            .start
            .saturating_add(raw.find(content).unwrap_or_default());
        let skip = from.saturating_sub(base).min(content.len());
        let skip = content.ceil_char_boundary(skip);
        if let Some(text) = content.get(skip..) {
            self.add(text, base.saturating_add(skip)..source.end)?;
        }
        Ok(())
    }
}

pub(super) fn script(body: &str, from: usize, skip_code: bool) -> Result<Vec<Part>> {
    ensure!(
        body.len() <= MAX_BODY && body.is_char_boundary(from),
        "This reply is too large or the selection changed"
    );
    let mut out = Script::default();
    let mut code = false;
    for (event, range) in Parser::new(body).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(_)) => {
                code = true;
                out.finish()?;
            }
            Event::End(TagEnd::CodeBlock) => {
                code = false;
                out.finish()?;
            }
            Event::Text(value) | Event::Code(value) if !(code && skip_code) => {
                out.append(body, range, &value, from)?;
            }
            Event::End(TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::Item)
            | Event::Rule
            | Event::HardBreak => out.finish()?,
            Event::SoftBreak => out.separated = true,
            _ => (),
        }
    }
    out.finish()?;
    ensure!(
        !out.parts.is_empty(),
        "No readable text here. Check Skip code blocks in Voice settings."
    );
    Ok(out.parts)
}
