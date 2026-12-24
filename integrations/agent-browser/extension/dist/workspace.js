// Shared-profile commands never resolve the user's current tab or use CDP.
import { mark, unmark } from "./mark.js";
import { silentEval } from "./page.js";
import { CmdError, optInt, rec, reqStr, urlMatches } from "./protocol.js";
import { sleep, tabParam } from "./registry.js";
import { tabInfo } from "./tabs.js";
import { interact, outline, motion, perform } from "./workspace-dom.js";
const key = (id) => "owned:" + String(id);
const controls = new Set(["click", "hover", "scroll", "type", "fill", "press", "select", "check"]);
const history = new Set(["navigate", "back", "forward", "reload"]);
async function owned() {
    const data = await chrome.storage.session.get(null);
    const ids = Object.keys(data).filter((k) => k.startsWith("owned:"));
    const tabs = await Promise.all(ids.map(async (k) => {
        const id = Number(k.slice(6));
        const t = await chrome.tabs.get(id).catch(() => undefined);
        if (t?.windowId !== data[k])
            return undefined;
        return t;
    }));
    return tabs.filter((t) => t !== undefined);
}
chrome.tabs.onRemoved.addListener((id) => {
    void chrome.storage.session.remove(key(id));
});
chrome.tabs.onDetached.addListener((id) => {
    void chrome.storage.session.remove(key(id));
});
async function create(p) {
    const w = await chrome.windows.create({
        type: "popup",
        focused: false,
        url: chrome.runtime.getURL("workspace.html"),
        width: optInt(p, "width", 100, 10000) ?? 1280,
        height: optInt(p, "height", 100, 10000) ?? 900,
    });
    const t = w?.tabs?.[0];
    if (t?.id === undefined || w?.id === undefined)
        throw new CmdError("No agent popup created");
    await chrome.storage.session.set({ [key(t.id)]: w.id });
    return { window: w.id, tab: tabInfo(t) };
}
async function target(p, tabs) {
    const id = tabParam(p) ?? (await chrome.storage.session.get("agentCurrent"))["agentCurrent"];
    const t = tabs.find((x) => x.id === id);
    if (t?.id === undefined || (p["window"] !== undefined && p["window"] !== t.windowId)) {
        throw new CmdError("Use tab_open and the ID of an agent-owned tab");
    }
    await chrome.storage.session.set({ agentCurrent: t.id });
    return t;
}
async function go(id, cmd, p) {
    await navigate(id, cmd, p);
    await waitLoad(id, cmd, p);
    const t = await chrome.tabs.get(id);
    return { window: t.windowId, tab: tabInfo(t), loaded: t.status === "complete" };
}
async function navigate(id, cmd, p) {
    if (cmd === "reload")
        await chrome.tabs.reload(id, { bypassCache: p["hard"] === true });
    if (cmd === "back")
        await chrome.tabs.goBack(id);
    if (cmd === "forward")
        await chrome.tabs.goForward(id);
    if (cmd === "open" || cmd === "navigate") {
        const url = reqStr(p, "url");
        if (!/^https?:\/\//iu.test(url) && url !== "about:blank")
            throw new CmdError("Expected an HTTP or HTTPS address");
        await chrome.tabs.update(id, { url });
    }
}
async function waitLoad(id, cmd, p) {
    if (cmd !== "open" && p["wait"] !== false) {
        const timeout = optInt(p, "timeout_ms", 0, 300000) ?? 30000;
        for (let i = 0; i < Math.ceil(timeout / 100); i++) {
            await sleep(100);
            if ((await chrome.tabs.get(id)).status === "complete")
                break;
        }
    }
}
async function shot(t, id, p) {
    if (!t.active || p["full"] === true || p["selector"] || p["ref"])
        throw new CmdError("Only viewport capture is available");
    await unmark(id);
    try {
        const w = await chrome.windows.get(t.windowId, { populate: true });
        if (w.type !== "popup" || w.tabs?.length !== 1 || w.tabs[0]?.id !== id)
            throw new CmdError("Window changed");
        const url = await Promise.race([
            chrome.tabs.captureVisibleTab(t.windowId, { format: "png" }),
            sleep(2500).then(() => {
                throw new CmdError("Brave has not painted this hidden window. Use snapshot.");
            }),
        ]);
        return { image: { data: url.split(",")[1], mime: "image/png" }, tab: tabInfo(t) };
    }
    finally {
        void mark(id);
    }
}
async function inject(id, cmd, p) {
    const target = { tabId: id };
    const func = ["scroll", "hover", "press"].includes(cmd) ? motion : controls.has(cmd) ? perform : interact;
    const [r] = cmd === "snapshot"
        ? await chrome.scripting.executeScript({ target, func: outline, args: [p] })
        : await chrome.scripting.executeScript({ target, func, args: [cmd, p] });
    if (r?.result === undefined)
        throw new CmdError("Page changed during command");
    return rec(r.result);
}
function ready(t, p) {
    return t.status === "complete" && (typeof p["url"] !== "string" || urlMatches(t.url ?? "", p["url"]));
}
async function contents(id, cmd, p) {
    const timeout = optInt(p, "timeout_ms", 0, 300000) ?? 15000;
    const start = Date.now();
    for (let i = 0; i <= Math.ceil(timeout / 150); i++) {
        const t = await chrome.tabs.get(id);
        if (cmd !== "wait_for" || ready(t, p)) {
            const result = await inject(id, cmd, p);
            if (typeof result["error"] === "string")
                throw new CmdError(result["error"]);
            if (cmd !== "wait_for" || result["met"] === true)
                return { ...result, tab: tabInfo(t) };
        }
        if (Date.now() - start >= timeout)
            break;
        await sleep(150);
    }
    throw new CmdError("Page condition timed out");
}
async function action(cmd, t, p) {
    const id = t.id;
    if (id === undefined)
        throw new CmdError("Missing tab");
    if (["tab_close", "window_close"].includes(cmd)) {
        await chrome.tabs.remove(id);
        return { closed: id };
    }
    if (cmd === "open" || history.has(cmd))
        return go(id, cmd, p);
    if (["tab_info", "tab_activate"].includes(cmd))
        return { tab: tabInfo(t) };
    if (cmd === "screenshot")
        return shot(t, id, p);
    if (cmd === "evaluate")
        return evaluate(t, id, p);
    return contents(id, cmd, p);
}
async function evaluate(t, id, p) {
    if (p["gesture"] || p["frame"])
        throw new CmdError("Frame and gesture evaluation need a debugger");
    return { value: await silentEval(id, reqStr(p, "expression"), optInt(p, "timeout_ms", 1, 300000) ?? 20000), tab: tabInfo(t) };
}
async function dispatch(cmd, p) {
    if (cmd === "ping")
        return { shared: true };
    if (cmd === "create")
        return create(p);
    const tabs = await owned();
    if (cmd === "tabs")
        return { tabs: tabs.filter((t) => p["window"] === undefined || t.windowId === p["window"]).map(tabInfo) };
    if (cmd === "windows")
        return { windows: tabs.map((t) => ({ id: t.windowId, type: "popup", active_tab: t.id, tabs: 1 })) };
    if (cmd === "window_close") {
        const tab = tabs.find((t) => t.windowId === p["window"]);
        if (!tab)
            throw new CmdError("Not an agent window");
        return action(cmd, tab, p);
    }
    const t = await target(p, tabs);
    if (t.id !== undefined && cmd !== "screenshot")
        void mark(t.id);
    return action(cmd, t, p);
}
export async function workspace(cmd, p) {
    if (!controls.has(cmd) &&
        !history.has(cmd) &&
        ![
            "ping",
            "create",
            "open",
            "tabs",
            "windows",
            "window_close",
            "tab_close",
            "tab_info",
            "tab_activate",
            "wait_for",
            "evaluate",
            "snapshot",
            "screenshot",
            "forms",
            "links",
            "text",
            "html",
        ].includes(cmd))
        throw new CmdError("Unavailable in the signed-in workspace. No debugger was attached.");
    const result = await dispatch(cmd, p);
    return { ok: true, result, tab: result["tab"], sensitive: controls.has(cmd) || cmd === "evaluate" };
}
