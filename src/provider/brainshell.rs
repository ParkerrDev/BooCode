use crate::{Output, Tool, ToolState};

#[derive(Default)]
pub(super) struct Decoder {
    pending: String,
    answer: String,
    newlines: usize,
    plain: bool,
}

impl Decoder {
    pub fn push(&mut self, chunk: &str, emit: &mut impl FnMut(Output<'_>)) {
        for fragment in chunk.split_inclusive('\n') {
            let line = fragment.strip_suffix('\n');
            let text = line.unwrap_or(fragment);
            if self.pending.is_empty() && !text.is_empty() && !text.starts_with('\x1b') {
                self.plain = true;
            }
            if self.plain {
                self.text(text, emit);
            } else {
                self.pending.push_str(text);
            }
            if line.is_some() {
                self.end_line(emit);
            }
        }
    }

    fn text(&mut self, text: &str, emit: &mut impl FnMut(Output<'_>)) {
        if text.is_empty() {
            return;
        }
        let start = self.answer.len();
        if start != 0 {
            self.answer.extend(std::iter::repeat_n('\n', self.newlines));
        }
        self.newlines = 0;
        self.answer.push_str(text);
        if let Some(delta) = self.answer.get(start..) {
            emit(Output::Text(delta));
        }
    }

    fn end_line(&mut self, emit: &mut impl FnMut(Output<'_>)) {
        let line = std::mem::take(&mut self.pending);
        self.plain = false;
        if let Some(tool) = tool(&line) {
            emit(Output::Tool(&tool));
        } else if !summary(&line) {
            self.text(&line, emit);
            self.newlines = self.newlines.saturating_add(1);
        }
    }

    pub fn finish(mut self, emit: &mut impl FnMut(Output<'_>)) -> String {
        if !self.pending.is_empty() {
            self.end_line(emit);
        }
        self.answer
    }
}

fn tool(line: &str) -> Option<Tool> {
    let (name, rest) = line.strip_prefix("\x1b[36m▸ ")?.split_once("\x1b[0m ")?;
    let result = rest.strip_suffix(" lines\x1b[0m")?;
    let failed = result.contains("\x1b[31m✗ ");
    if !failed && !result.contains("\x1b[2m✓ ") {
        return None;
    }
    if name.is_empty()
        || name.len() > 96
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_./:-".contains(&c))
    {
        return None;
    }
    Some(Tool::new(
        name,
        if failed {
            ToolState::Failed
        } else {
            ToolState::Completed
        },
    ))
}

fn summary(line: &str) -> bool {
    let Some(stats) = line
        .strip_prefix("\x1b[2m")
        .and_then(|s| s.strip_suffix("\x1b[0m"))
    else {
        return false;
    };
    if let Some((calls, rest)) = stats.split_once(" calls · read ") {
        return calls.parse::<u32>().is_ok()
            && rest.contains(" cached · wrote ")
            && rest.contains(" · window ");
    }
    let duration = match stats.split_once(" steps · ") {
        Some((steps, time)) if steps.parse::<u32>().is_ok() => time,
        _ => stats,
    };
    duration
        .strip_suffix('s')
        .and_then(|s| s.split_once('.'))
        .is_some_and(|(seconds, decimal)| {
            seconds.parse::<u64>().is_ok() && decimal.len() == 1 && decimal.parse::<u8>().is_ok()
        })
}

#[cfg(test)]
mod tests {
    use super::{Decoder, Output};

    #[test]
    fn separated_activity_and_final_text_agree_at_every_chunk_boundary() {
        let content = concat!(
            "\n\x1b[36m▸ read\x1b[0m sample.txt \x1b[2m✓ 1 lines\x1b[0m\n",
            "An answer.\n\nUnformatted 2 steps · 0.7s",
            "\n\x1b[36m▸ sh\x1b[0m private argument \x1b[31m✗ 2 lines\x1b[0m\n",
            "More text\n\x1b[2m2 steps · 0.7s\x1b[0m\n",
        );
        for (offset, _) in content.char_indices() {
            let (first, last) = content.split_at(offset);
            let mut decoder = Decoder::default();
            let mut tools = Vec::new();
            let mut visible = String::new();
            let mut emit = |event: Output<'_>| match event {
                Output::Text(text) => visible.push_str(text),
                Output::Permission(_)
                | Output::Progress(_)
                | Output::Preview(_)
                | Output::Context(_)
                | Output::Plan(_)
                | Output::Usage(_)
                | Output::Meter(_)
                | Output::Confirmed(_) => (),
                Output::Tool(t) => tools.push((t.name.clone(), t.state.problem())),
            };
            decoder.push(first, &mut emit);
            decoder.push(last, &mut emit);
            let saved = decoder.finish(&mut emit);
            assert_eq!(visible, saved);
            assert_eq!(saved, "An answer.\n\nUnformatted 2 steps · 0.7s\nMore text");
            assert_eq!(tools, [("read".into(), false), ("sh".into(), true)]);
        }
    }

    #[test]
    fn timing_and_usage_footers_do_not_swallow_ordinary_text() {
        let body = "2 steps · 1.2s\n7.0s\nThe call count is 2";
        for footer in [
            "1.2s",
            "2 steps · 1.2s",
            "2 calls · read 5 new + 10 cached · wrote 4 · 1.2s · window 10/1024",
        ] {
            let mut decoder = Decoder::default();
            for c in format!("{body}\n\x1b[2m{footer}\x1b[0m").chars() {
                decoder.push(&c.to_string(), &mut |_| {});
            }
            assert_eq!(decoder.finish(&mut |_| {}), body);
        }
    }
}
