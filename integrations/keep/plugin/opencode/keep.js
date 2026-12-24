// keep's hooks for OpenCode: the same three rules Claude Code gets from
// install.sh, through the same `keep hook` commands. install.sh links this
// file into ~/.config/opencode/plugins.
import { spawn } from "node:child_process";
import { homedir } from "node:os";
import { join } from "node:path";

const KEEP = join(homedir(), ".local/bin/keep");

// Run one hook on a payload. A hook that cannot run says nothing, so a
// broken keep does not stop every tool.
function hook(name, payload) {
  return new Promise((resolve) => {
    const child = spawn(KEEP, ["hook", name], { stdio: ["pipe", "pipe", "ignore"], timeout: 15000 });
    let out = "";
    child.stdout.on("data", (part) => (out += part));
    child.stdin.on("error", () => {});
    child.on("error", () => resolve(undefined));
    child.on("close", () => {
      try {
        resolve(JSON.parse(out).hookSpecificOutput);
      } catch {
        resolve(undefined);
      }
    });
    child.stdin.end(JSON.stringify(payload));
  });
}

export default {
  id: "keep",
  async setup(ctx) {
    await ctx.tool.hook("execute.before", async (event) => {
      const input = event.input ?? {};
      const said = await hook("pre-tool-use", {
        tool_name: event.tool,
        tool_input: { ...input, file_path: input.filePath ?? input.file_path },
      });
      if (said?.permissionDecision === "deny") throw new Error(said.permissionDecisionReason);
    });
    await ctx.tool.hook("execute.after", async (event) => {
      const field = event.status === "completed" ? "result" : "error";
      const held = field === "error" ? { message: event.error?.message } : event.result;
      const said = await hook("post-tool-use", { tool_name: event.tool, tool_response: held });
      if (said?.updatedToolOutput === undefined) return;
      if (field === "error") event.error.message = said.updatedToolOutput.message;
      else event.result = said.updatedToolOutput;
    });
  },
};
