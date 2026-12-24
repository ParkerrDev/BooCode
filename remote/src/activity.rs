use crate::live::{Activity, PREVIEW_BYTES, Review};
use omarchycode::{Output, ToolState};

impl Activity {
    // Keep the newest contiguous UTF-8 suffix, even for one very large chunk.
    fn append(&mut self, part: &str) {
        let excess = self
            .preview
            .len()
            .saturating_add(part.len())
            .saturating_sub(PREVIEW_BYTES);
        if excess > 0 {
            self.clipped = true;
            if excess >= self.preview.len() {
                let skip = part.ceil_char_boundary(excess.saturating_sub(self.preview.len()));
                self.preview.clear();
                self.preview.push_str(part.get(skip..).unwrap_or_default());
                return;
            }
            self.preview
                .drain(..self.preview.ceil_char_boundary(excess));
        }
        self.preview.push_str(part);
    }

    pub fn observe(&mut self, event: Output<'_>, review_tools: bool) {
        match event {
            Output::Preview(text) | Output::Text(text) => self.append(text),
            Output::Tool(tool) => {
                self.tools = self.tools.max(tool.number);
                self.last_tool.clone_from(&tool.name);
                if tool.state == ToolState::Completed {
                    self.completed = self.completed.saturating_add(1);
                } else if tool.state.problem() {
                    self.problems = self.problems.saturating_add(1);
                }
            }
            Output::Permission(request) => {
                self.waiting = request.is_some();
                self.review = request.filter(|_| review_tools).map(|p| Review {
                    ticket: p.ticket.clone(),
                    what: p.what.clone(),
                });
            }
            // Progress can contain diagnostics. The final answer belongs to history.
            Output::Progress(_)
            | Output::Confirmed(_)
            | Output::Context(_)
            | Output::Plan(_)
            | Output::Usage(_)
            | Output::Meter(_) => {}
        }
    }
}
