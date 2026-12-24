//! Only the text after the last new tool request can be the final answer.
use crate::{MAX_REPLY_BYTES, Output, Result, ToolState, check, rpc::invalid};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Reply {
    text: String,
    total: usize,
    tools: HashMap<blake3::Hash, ToolState>,
    requested: bool,
}

impl Reply {
    pub(super) fn push(&mut self, part: &str, emit: &mut impl FnMut(Output<'_>)) -> Result<()> {
        self.total = self
            .total
            .checked_add(part.len())
            .filter(|n| *n <= MAX_REPLY_BYTES)
            .ok_or_else(|| invalid("Grok response exceeds 2 MiB"))?;
        self.text
            .try_reserve(part.len())
            .map_err(|_| invalid("Grok reply allocation failed"))?;
        self.text.push_str(part);
        emit(Output::Preview(part));
        Ok(())
    }

    pub(super) fn boundary(&mut self, emit: &mut impl FnMut(Output<'_>)) {
        self.requested = true;
        if !self.text.is_empty() {
            self.text.clear();
            emit(Output::Preview("\n\n"));
        }
    }

    pub(super) fn tool(
        &mut self,
        id: &str,
        state: ToolState,
        emit: &mut impl FnMut(Output<'_>),
    ) -> Result<()> {
        let key = blake3::hash(id.as_bytes());
        // Metadata and completion can arrive after text for the next message.
        if let Some(previous) = self.tools.get_mut(&key) {
            if *previous == ToolState::Running {
                *previous = state;
            }
        } else {
            check(self.tools.len() < 262_144, "Grok exceeded the tool limit")?;
            self.tools
                .try_reserve(1)
                .map_err(|_| invalid("Grok tool allocation failed"))?;
            self.tools.insert(key, state);
            self.boundary(emit);
        }
        Ok(())
    }

    pub(super) fn finish(self, reason: &str) -> Result<String> {
        if reason != "end_turn" {
            let label: String = reason
                .chars()
                .filter(|ch| !ch.is_control())
                .take(80)
                .collect();
            return Err(invalid(&format!("Grok stopped early ({label})")));
        }
        check(
            !self
                .tools
                .values()
                .any(|state| *state == ToolState::Running),
            "Grok stopped with an unfinished tool. Check the work before retrying.",
        )?;
        if !self.text.trim().is_empty() {
            return Ok(self.text);
        }
        let message = if self.tools.values().any(|state| state.problem()) {
            "Grok stopped after a failed tool without a final reply. Check the work before retrying."
        } else if self.requested {
            "Grok stopped after a tool request without a final reply. Check the work before retrying."
        } else {
            "Grok ended without a reply"
        };
        Err(invalid(message))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_counts_toward_the_total_limit() -> Result<()> {
        let mut reply = Reply::default();
        reply.push(&"x".repeat(MAX_REPLY_BYTES), &mut |_| {})?;
        reply.boundary(&mut |_| {});
        assert!(reply.push("x", &mut |_| {}).is_err());
        Ok(())
    }

    #[test]
    fn parallel_tools_can_finish_out_of_order() -> Result<()> {
        let mut reply = Reply::default();
        let mut discard = |_: Output<'_>| {};
        reply.push("checking", &mut discard)?;
        reply.tool("a", ToolState::Running, &mut discard)?;
        reply.tool("b", ToolState::Running, &mut discard)?;
        reply.tool("b", ToolState::Failed, &mut discard)?;
        reply.push("one read failed", &mut discard)?;
        reply.tool("a", ToolState::Completed, &mut discard)?;
        assert_eq!(reply.finish("end_turn")?, "one read failed");
        Ok(())
    }
}
