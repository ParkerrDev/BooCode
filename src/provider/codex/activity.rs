use crate::{
    Tool, ToolState,
    work::{answered, asked},
};
use serde_json::Value;

fn text<'a>(item: &'a Value, key: &str) -> Option<&'a str> {
    item.get(key)?.as_str().filter(|v| !v.is_empty())
}

fn symbol<'a>(item: &'a Value, key: &str) -> Option<&'a str> {
    text(item, key).filter(|value| {
        value.len() <= 128
            && value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"_.-".contains(&byte))
    })
}

fn filename(item: &Value) -> Option<&str> {
    let path = text(item, "path")?;
    let leaf = path.rsplit(['/', '\\']).next()?;
    (!leaf.is_empty() && leaf.len() <= 160 && !leaf.contains(['?', '#'])).then_some(leaf)
}

fn state(item: &Value, kind: &str, completed: bool) -> ToolState {
    if !completed {
        return ToolState::Running;
    }
    match text(item, "status") {
        Some("declined") => return ToolState::Declined,
        Some("failed" | "error") => return ToolState::Failed,
        Some("interrupted" | "cancelled" | "canceled" | "inProgress") => {
            return ToolState::Interrupted;
        }
        Some("completed") => (),
        _ if matches!(
            kind,
            "commandExecution"
                | "fileChange"
                | "mcpToolCall"
                | "collabAgentToolCall"
                | "dynamicToolCall"
        ) =>
        {
            return ToolState::Interrupted;
        }
        _ => (),
    }
    if kind == "commandExecution" && item.get("exitCode").and_then(Value::as_i64) != Some(0)
        || item.get("success").and_then(Value::as_bool) == Some(false)
        || item.get("error").is_some_and(|v| !v.is_null())
    {
        return ToolState::Failed;
    }
    ToolState::Completed
}

fn command(item: &Value, status: ToolState) -> Tool {
    let action = item.pointer("/commandActions/0");
    let kind = action.and_then(|a| text(a, "type"));
    let name = match kind {
        Some("read") => "Read",
        Some("listFiles") => "List files",
        Some("search") => "Search",
        _ => "Shell",
    };
    let mut detail = action.and_then(filename).unwrap_or_default().to_owned();
    if let Some(exit) = item.get("exitCode").and_then(Value::as_i64)
        && (exit != 0 || kind.is_none_or(|a| a == "unknown"))
    {
        if !detail.is_empty() {
            detail.push_str(" · ");
        }
        detail = format!("{detail}Exit {exit}");
    }
    Tool::new(name, status).describe(&detail)
}

fn files(item: &Value, status: ToolState) -> Tool {
    let changes = item.get("changes").and_then(Value::as_array);
    let total = changes.map_or(0, Vec::len);
    if total == 1
        && let Some(change) = changes.and_then(|c| c.first())
    {
        let name = match change.pointer("/kind/type").and_then(Value::as_str) {
            Some("add") => "Create file",
            Some("delete") => "Delete file",
            _ => "Edit file",
        };
        return Tool::new(name, status).describe(filename(change).unwrap_or_default());
    }
    let mut tool = Tool::new("File changes", status);
    if total > 0 {
        tool.detail = format!("{total} files");
    }
    tool
}

/// The whole list of steps, sent again whenever one changes.
pub(super) fn plan(data: &Value, emit: &mut impl FnMut(crate::Output<'_>)) {
    let steps = data.get("params").map_or_default(asked);
    if steps.starts_with(['✓', '◉', '○']) {
        let tool = Tool::new("Update plan", ToolState::Completed).carry(&steps, "");
        emit(crate::Output::Tool(&tool));
    }
}

/// What the item was asked and answered, for this computer's screen.
fn body(tool: Tool, item: &Value, kind: &str) -> Tool {
    let output = |key| text(item, key).unwrap_or_default();
    match kind {
        "commandExecution" => tool.carry(output("command"), output("aggregatedOutput")),
        "fileChange" => {
            let changes = item.get("changes").and_then(Value::as_array);
            let part = |key: &str| {
                changes
                    .into_iter()
                    .flatten()
                    .take(256)
                    .filter_map(|change| text(change, key))
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            tool.carry(&part("path"), "").changed(&part("diff"))
        }
        "mcpToolCall" | "dynamicToolCall" => {
            let result = item
                .pointer("/result/content")
                .or_else(|| item.get("contentItems"));
            let answer = result.map_or_default(answered);
            let failure = item.pointer("/error/message").and_then(Value::as_str);
            let input = item.get("arguments").map_or_default(asked);
            tool.carry(&input, failure.unwrap_or(&answer))
        }
        "webSearch" => tool.carry(output("query"), ""),
        "imageView" => tool.carry(output("path"), ""),
        "collabAgentToolCall" => tool.carry(output("prompt"), ""),
        _ => tool,
    }
}

pub(super) fn from_item(item: &Value, completed: bool) -> Option<Tool> {
    let kind = text(item, "type")?;
    let id = text(item, "id")?;
    let status = state(item, kind, completed);
    let mut tool = match kind {
        "commandExecution" => command(item, status),
        "fileChange" => files(item, status),
        "mcpToolCall" => Tool::new(symbol(item, "tool").unwrap_or("MCP tool"), status)
            .describe(symbol(item, "server").unwrap_or("MCP")),
        "dynamicToolCall" => Tool::new(symbol(item, "tool").unwrap_or("Tool"), status)
            .describe(symbol(item, "namespace").unwrap_or_default()),
        "collabAgentToolCall" => {
            Tool::new("Subagent", status).describe(symbol(item, "tool").unwrap_or_default())
        }
        "webSearch" => Tool::new("Web search", status),
        "imageView" => Tool::new("View image", status).describe(filename(item).unwrap_or_default()),
        "imageGeneration" => Tool::new("Generate image", status),
        _ => return None,
    };
    if completed {
        tool.elapsed_ms = item
            .get("durationMs")
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok());
    }
    Some(body(tool, item, kind).identify(id))
}
