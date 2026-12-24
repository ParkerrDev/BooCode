//! Tool calls in the words of the screen.
use crate::model::{Step, StepKind};
use omarchycode::{NOTE, Tool, ToolState};

/// Bytes of a call's output that are kept to read.
const OUTPUT: usize = 64 * 1024;

fn kind(name: &str) -> StepKind {
    match name {
        "Shell" | "shell" | "sh" | "Bash" | "bash" => StepKind::Command,
        "Read" | "read" | "View image" => StepKind::Read,
        "List files" | "ls" | "LS" | "list" | "Search" | "Glob" | "glob" | "Grep" | "grep"
        | "search" | "Web search" | "WebSearch" | "websearch" | "WebFetch" | "webfetch" => {
            StepKind::Search
        }
        "Edit file" | "File changes" | "Edit" | "MultiEdit" | "NotebookEdit" | "edit"
        | "apply_patch" | "patch" | "Create file" | "Write" | "write" | "Delete file" => {
            StepKind::Change
        }
        "Subagent" | "subagent" | "Agent" | "Task" | "task" => StepKind::Agent,
        _ => StepKind::Other,
    }
}

/// What it was about: the command, the file or the question.
fn title(tool: &Tool, kind: StepKind) -> String {
    let asked = tool.body.input.lines().next().unwrap_or_default().trim();
    // How a command ended is said by its color.
    let mut parts = tool.detail.split(" · ");
    let detail = parts
        .find(|part| !part.starts_with("Exit "))
        .unwrap_or_default();
    let words = match kind {
        StepKind::Command | StepKind::Search | StepKind::Agent if !asked.is_empty() => asked,
        StepKind::Read | StepKind::Change if detail.is_empty() => asked,
        _ => detail,
    };
    match (tool.name.as_str(), words) {
        (NOTE, _) if !asked.is_empty() => asked.to_owned(),
        (name, "") => name.to_owned(),
        (name, words) if kind == StepKind::Other && name != NOTE => format!("{name}: {words}"),
        (_, words) => words.to_owned(),
    }
}

pub fn step(tool: &Tool) -> Step {
    let kind = kind(&tool.name);
    let mut output = tool.body.output.clone();
    if tool.body.input.lines().nth(1).is_some() {
        // A long command is read whole above what it said.
        output = format!("{}\n\n{output}", tool.body.input);
    }
    output.truncate(output.floor_char_boundary(OUTPUT));
    let count = |n: u32| usize::try_from(n).unwrap_or(usize::MAX);
    let (added, removed) = tool.body.lines.unwrap_or_default();
    Step {
        kind,
        title: title(tool, kind),
        output: output.trim_end().to_owned(),
        added: count(added),
        removed: count(removed),
        running: tool.state == ToolState::Running,
        failed: tool.state.problem(),
        ..Step::default()
    }
}

pub fn steps(tools: &[Tool]) -> Vec<Step> {
    tools.iter().map(step).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calls_say_what_they_were_about() {
        let tool = |name: &str, state, detail: &str| Tool::new(name, state).describe(detail);
        let mut run = tool("Bash", ToolState::Failed, "Exit 1");
        run.body.input = "cargo test\n--all".into();
        run.body.output = "1 failed\n".into();
        let run = step(&run);
        assert_eq!(
            (run.kind, run.title.as_str()),
            (StepKind::Command, "cargo test")
        );
        assert!(run.failed && !run.running);
        assert_eq!(run.output, "cargo test\n--all\n\n1 failed");
        let edit = step(&tool("Edit", ToolState::Running, "main.rs"));
        assert_eq!(
            (edit.kind, edit.title.as_str()),
            (StepKind::Change, "main.rs")
        );
        assert!(edit.running);
        let other = step(&tool("weather", ToolState::Completed, "Oslo"));
        assert_eq!(other.title, "weather: Oslo");
        assert_eq!(
            step(&tool("Shell", ToolState::Completed, "")).title,
            "Shell"
        );
    }
}
