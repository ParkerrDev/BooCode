use crate::{
    Page, Query, State,
    live::{Activity, Decision, Review},
};

impl State {
    pub fn activity(&self) -> Option<&Activity> {
        let page = &self.transcript;
        if !self.ws.control || self.before != 0 || page.stopping || !page.running {
            return None;
        }
        page.turn.as_ref()?;
        page.activity.as_deref()
    }

    pub fn pending_review(&self) -> Option<&Review> {
        let activity = self.activity()?;
        activity.review.as_ref().filter(|_| activity.waiting)
    }

    pub fn review_source(&self) -> String {
        let thread = self.ws.threads.iter().find(|t| t.id == self.thread);
        let provider = thread.map_or("Agent", |t| t.provider.as_str());
        let prompt = self
            .transcript
            .messages
            .iter()
            .rev()
            .take(40)
            .find(|m| m.role == "user" && !m.body.trim().is_empty())
            .map_or_else(|| thread.map_or("", |t| &t.title), |m| &m.body);
        let excerpt: String = prompt.chars().take(160).collect();
        format!(
            "{provider} · Thread {}\n{}",
            self.thread,
            description(&excerpt)
        )
    }

    pub fn open_review(&mut self, ticket: &str) {
        if self.page == Page::Chat
            && !self.busy
            && self.held.is_none()
            && self.pending_review().is_some_and(|p| p.ticket == ticket)
        {
            // Freeze the displayed request. A poll in flight cannot replace it.
            self.page = Page::Review;
        }
    }

    pub fn answer(&mut self, ticket: &str, allow: bool) {
        if self.page != Page::Review
            || self.busy
            || self.gateway.is_none()
            || self.pending_review().is_none_or(|p| p.ticket != ticket)
        {
            return;
        }
        let Some(turn) = self.transcript.turn.clone() else {
            return;
        };
        self.page = Page::Chat;
        self.transcript.activity = None;
        self.refresh = None;
        self.request(Query::Decision(Decision {
            id: self.thread,
            turn,
            ticket: ticket.to_owned(),
            allow,
        }));
    }
}

impl Activity {
    pub fn summary(&self) -> String {
        if self.waiting && self.review.is_none() {
            return "Waiting for approval on the computer".into();
        }
        if self.tools == 0 {
            return if self.preview.is_empty() {
                "Working…".into()
            } else {
                "Live preview".into()
            };
        }
        let label = if self.tools == 1 { "tool" } else { "tools" };
        let done = self.completed.saturating_add(self.problems);
        let issue = if self.problems > 0 {
            format!(" · {} with issues", self.problems)
        } else {
            String::new()
        };
        format!(
            "{done}/{} {label} finished{issue} · {}",
            self.tools, self.last_tool
        )
    }
}

// Keep line breaks. Show invisible directional formatting literally for review.
pub fn description(value: &str) -> String {
    let mut result = String::new();
    for c in value.chars().take(8192) {
        match c {
            '\n' => result.push(c),
            '\u{061c}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}' => result.extend(c.escape_unicode()),
            c if c.is_control() => result.extend(c.escape_unicode()),
            c => result.push(c),
        }
    }
    result
}
