// The commands the native host may send, by name. Each module adds its own.
import { CmdError, optInt } from "./protocol.js";
const commands = new Map();
export function def(name, tabScoped, run) {
    commands.set(name, { tabScoped, run });
}
export function lookup(name) {
    const c = commands.get(name);
    if (c === undefined)
        throw new CmdError(`unknown command: ${name}`);
    return c;
}
export function names() {
    return [...commands.keys()].sort();
}
export function tabParam(p) {
    return optInt(p, "tab", 0, Number.MAX_SAFE_INTEGER);
}
export async function sleep(ms) {
    await new Promise((resolve) => setTimeout(resolve, ms));
}
