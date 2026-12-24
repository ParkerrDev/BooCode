// The service worker: one port to the native host, kept open. An open native
// port keeps an MV3 worker awake; an alarm every 30 seconds reconnects it if
// the worker slept anyway or the host went away. Each message from the host
// is a command; each answer carries the tab it worked on, for the audit log.
import "./tabs.js";
import { workspace } from "./workspace.js";
import "./nav.js";
import "./read.js";
import "./act.js";
import "./inspect.js";
import "./media.js";
import { listen } from "./cdp.js";
import { group, mark, unmark } from "./mark.js";
import { CmdError, isRec, optBool, rec } from "./protocol.js";
import { def, lookup, names } from "./registry.js";
import { info, resolveTab } from "./tabs.js";
const HOST = "dev.agent_browser.host";
const MAX_PENDING = 64;
/** Commands that capture the page: the agent's marks come off first. */
const QUIET = new Set(["screenshot", "pdf"]);
/** The tab a tab_open or window_open made, if this was one. */
function openedTab(cmd, result) {
    if (cmd !== "tab_open" && cmd !== "window_open")
        return undefined;
    const id = rec(rec(result)["tab"])["id"];
    return typeof id === "number" ? id : undefined;
}
let port;
let backoff = 1000;
let pending = 0;
async function instanceId() {
    const got = await chrome.storage.local.get("instance");
    const v = got["instance"];
    if (typeof v === "string" && v.length > 0)
        return v;
    const id = crypto.randomUUID();
    await chrome.storage.local.set({ instance: id });
    return id;
}
/** Runs a command with the tab it works on marked for the person to see. */
async function marked(cmd, p, tabId, run) {
    const quiet = QUIET.has(cmd);
    if (tabId !== undefined) {
        if (quiet)
            await unmark(tabId);
        else
            void mark(tabId);
    }
    const result = await run();
    if (tabId !== undefined && quiet)
        void mark(tabId);
    const opened = openedTab(cmd, result);
    if (opened !== undefined) {
        void mark(opened);
        if (optBool(p, "group") ?? true)
            await group(opened);
    }
    return result;
}
async function runCommand(cmd, params) {
    if (cmd.startsWith("workspace."))
        return workspace(cmd.slice(10), rec(params));
    const def = lookup(cmd);
    const p = rec(params);
    const seen = { secret: false };
    const tabId = def.tabScoped ? await resolveTab(p) : -1;
    const ctx = {
        tabId,
        secret: () => {
            seen.secret = true;
        },
    };
    const result = await marked(cmd, p, def.tabScoped ? tabId : undefined, () => def.run(p, ctx));
    const tab = def.tabScoped ? await info(tabId).catch(() => ({ id: tabId })) : undefined;
    return { ok: true, result, ...(tab === undefined ? {} : { tab }), ...(seen.secret ? { sensitive: true } : {}) };
}
async function handle(p, msg) {
    if (!isRec(msg))
        return;
    const id = msg["id"];
    const cmd = msg["cmd"];
    if (typeof id !== "number" || typeof cmd !== "string")
        return;
    let reply;
    if (pending >= MAX_PENDING) {
        reply = { ok: false, error: "the extension is busy: too many commands at once" };
    }
    else {
        pending += 1;
        try {
            reply = await runCommand(cmd, msg["params"]);
        }
        catch (e) {
            const bug = !(e instanceof CmdError);
            reply = { ok: false, error: e instanceof Error ? e.message : String(e), ...(bug ? { internal: true } : {}) };
        }
        finally {
            pending -= 1;
        }
    }
    try {
        p.postMessage({ id, ...reply });
    }
    catch {
        // The host went away while the command ran; the alarm reconnects.
    }
}
async function connect() {
    if (port !== undefined)
        return;
    let p;
    try {
        p = chrome.runtime.connectNative(HOST);
    }
    catch {
        return;
    }
    port = p;
    p.onMessage.addListener((msg) => {
        void handle(p, msg);
    });
    p.onDisconnect.addListener(() => {
        // Reading lastError keeps the browser from logging it as unchecked.
        if (chrome.runtime.lastError !== undefined)
            backoff = Math.max(backoff, 1000);
        if (port === p)
            port = undefined;
        setTimeout(() => void connect(), backoff);
        backoff = Math.min(backoff * 2, 30_000);
    });
    const manifest = chrome.runtime.getManifest();
    p.postMessage({
        type: "hello",
        version: manifest.version,
        instance: await instanceId(),
        user_agent: navigator.userAgent,
        commands: names(),
    });
    backoff = 1000;
}
def("extension_reload", false, () => {
    // After the answer goes out: the worker and its port restart with the new files.
    setTimeout(() => {
        chrome.runtime.reload();
    }, 300);
    return { reloading: true, version: chrome.runtime.getManifest().version };
});
listen();
chrome.alarms.create("keepalive", { periodInMinutes: 0.5 }).catch(() => undefined);
chrome.alarms.onAlarm.addListener((a) => {
    if (a.name === "keepalive")
        void connect();
});
chrome.runtime.onStartup.addListener(() => void connect());
chrome.runtime.onInstalled.addListener(() => void connect());
void connect();
