//! What a tool call did, in the words of T3 Code's work log.
use crate::controls::Icon;
use omarchycode::{Tool, ToolState};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sort {
    Run,
    Read,
    List,
    Search,
    Web,
    Open,
    Edit,
    Create,
    Delete,
    Agent,
    Plan,
    Note,
    Other,
}

impl Sort {
    pub fn of(name: &str) -> Self {
        match name {
            "Shell" | "shell" | "sh" | "Bash" | "bash" => Self::Run,
            "Read" | "read" | "View image" => Self::Read,
            "List files" | "ls" | "LS" | "list" => Self::List,
            "Search" | "Glob" | "glob" | "Grep" | "grep" | "search" => Self::Search,
            "Web search" | "WebSearch" | "websearch" => Self::Web,
            "WebFetch" | "webfetch" => Self::Open,
            "Edit file" | "File changes" | "Edit" | "MultiEdit" | "NotebookEdit" | "edit"
            | "apply_patch" | "patch" => Self::Edit,
            "Create file" | "Write" | "write" => Self::Create,
            "Delete file" => Self::Delete,
            "Subagent" | "subagent" | "Agent" | "Task" | "task" => Self::Agent,
            "TodoWrite" | "todowrite" | "Update plan" => Self::Plan,
            omarchycode::NOTE => Self::Note,
            _ => Self::Other,
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Self::Run => Icon::Terminal,
            Self::Read => Icon::Prompt,
            Self::List => Icon::Folder,
            Self::Search | Self::Web => Icon::Search,
            Self::Open => Icon::Link,
            Self::Edit | Self::Create => Icon::Edit,
            Self::Delete => Icon::Trash,
            Self::Agent => Icon::People,
            Self::Plan => Icon::Organize,
            Self::Note => Icon::Sparkle,
            Self::Other => Icon::Sliders,
        }
    }

    pub fn groups(self) -> bool {
        !matches!(self, Self::Agent | Self::Plan | Self::Note | Self::Other)
    }

    fn verb(self, running: bool) -> &'static str {
        match (self, running) {
            (Self::Run, false) => "Ran",
            (Self::Run, true) => "Running",
            (Self::Read, false) => "Read",
            (Self::Read, true) => "Reading",
            (Self::List, false) => "Listed files",
            (Self::List, true) => "Listing files",
            (Self::Search, false) => "Searched",
            (Self::Search, true) => "Searching",
            (Self::Web, false) => "Searched the web",
            (Self::Web, true) => "Searching the web",
            (Self::Open, false) => "Opened",
            (Self::Open, true) => "Opening",
            (Self::Edit, false) => "Edited",
            (Self::Edit, true) => "Editing",
            (Self::Create, false) => "Wrote",
            (Self::Create, true) => "Writing",
            (Self::Delete, false) => "Deleted",
            (Self::Delete, true) => "Deleting",
            (Self::Agent, _) => "Subagent",
            (Self::Plan, _) => "Updated the plan",
            (Self::Note, _) => "Said",
            (Self::Other, _) => "Used",
        }
    }

    /// The verb and what it was about. A call that failed still names what it tried.
    pub fn words(self, tool: &Tool) -> (String, String) {
        let done = tool.state == ToolState::Completed;
        let verb = if done || tool.state == ToolState::Running {
            self.verb(!done).to_owned()
        } else {
            self.attempt().to_owned()
        };
        let asked = tool.body.input.lines().next().unwrap_or_default().trim();
        // Exit codes have their own place in the row.
        let detail = tool
            .detail
            .split(" · ")
            .find(|part| !part.starts_with("Exit "))
            .unwrap_or_default();
        let object = match self {
            Self::Run if asked.is_empty() => "a command".to_owned(),
            Self::Run | Self::Search | Self::Web | Self::Open => asked.to_owned(),
            Self::Agent if !asked.is_empty() => asked.to_owned(),
            Self::Plan => steps(&tool.body.input),
            Self::Other if detail.is_empty() => tool.name.clone(),
            Self::Other => format!("{} · {detail}", tool.name),
            _ if detail.is_empty() => asked.rsplit('/').next().unwrap_or_default().to_owned(),
            _ => detail.to_owned(),
        };
        (verb, object)
    }

    fn attempt(self) -> &'static str {
        match self {
            Self::Run => "Command",
            Self::Read => "Read",
            Self::List => "List files",
            Self::Search => "Search",
            Self::Web => "Web search",
            Self::Open => "Open",
            Self::Edit => "Edit",
            Self::Create => "Write",
            Self::Delete => "Delete",
            Self::Agent => "Subagent",
            Self::Plan => "Plan",
            Self::Note => "Said",
            Self::Other => "Tool",
        }
    }
}

/// "2 of 5 done" for a list of steps.
fn steps(plan: &str) -> String {
    let total = plan.lines().count();
    let done = plan.lines().filter(|line| line.starts_with('✓')).count();
    if total == 0 {
        String::new()
    } else {
        format!("{done} of {total} done")
    }
}

/// One line for a run of calls of the same kind.
pub(super) fn many(sort: Sort, n: usize) -> String {
    match sort {
        Sort::Run => format!("Ran {n} commands"),
        Sort::Read => format!("Read {n} files"),
        Sort::List => format!("Listed files {n} times"),
        Sort::Search => format!("Searched {n} times"),
        Sort::Web => format!("Searched the web {n} times"),
        Sort::Open => format!("Opened {n} pages"),
        Sort::Edit => format!("Made {n} edits"),
        Sort::Create => format!("Wrote {n} files"),
        Sort::Delete => format!("Deleted {n} files"),
        Sort::Agent | Sort::Plan | Sort::Note | Sort::Other => format!("Used {n} tools"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_say_what_happened() {
        let words = |name: &str, state, detail: &str, input: &str| {
            let tool = Tool::new(name, state).describe(detail).carry(input, "");
            Sort::of(name).words(&tool)
        };
        let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        assert_eq!(
            words("Bash", ToolState::Completed, "", "cargo test\n--all"),
            pair("Ran", "cargo test")
        );
        assert_eq!(
            words("Shell", ToolState::Failed, "Exit 1", ""),
            pair("Command", "a command")
        );
        assert_eq!(
            words("Read", ToolState::Running, "", "/a/b.rs"),
            pair("Reading", "b.rs")
        );
        assert_eq!(
            words("TodoWrite", ToolState::Completed, "", "✓ a\n◉ b"),
            pair("Updated the plan", "1 of 2 done")
        );
        assert_eq!(
            words("deploy", ToolState::Completed, "netlify", ""),
            pair("Used", "deploy · netlify")
        );
    }
}
