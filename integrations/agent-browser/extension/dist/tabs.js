// Tabs and windows, and which tab a command works on when it names none:
// the one the agent last opened or used, else the active tab.
import { attach, isAttached } from "./cdp.js";
import { CmdError, optBool, optInt, optStr, reqStr } from "./protocol.js";
import { def, tabParam } from "./registry.js";
let current;
async function loadCurrent() {
    if (current !== undefined)
        return current;
    const got = await chrome.storage.session.get("current");
    const v = got["current"];
    current = typeof v === "number" ? v : undefined;
    return current;
}
export async function setCurrent(tabId) {
    current = tabId;
    await chrome.storage.session.set({ current: tabId });
}
async function exists(tabId) {
    try {
        return await chrome.tabs.get(tabId);
    }
    catch {
        return undefined;
    }
}
/** The tab a command means: the one it names, the current one, the active one. */
export async function resolveTab(p) {
    const named = tabParam(p);
    if (named !== undefined) {
        if ((await exists(named)) === undefined)
            throw new CmdError(`no tab ${named}`);
        await setCurrent(named);
        return named;
    }
    const cur = await loadCurrent();
    if (cur !== undefined && (await exists(cur)) !== undefined)
        return cur;
    const [active] = await chrome.tabs.query({ active: true, lastFocusedWindow: true });
    if (active?.id === undefined)
        throw new CmdError("no tab is open");
    return active.id;
}
function flags(t) {
    const out = {};
    if (t.audible === true)
        out["audible"] = true;
    if (t.pinned)
        out["pinned"] = true;
    if (t.id !== undefined && isAttached(t.id))
        out["debugging"] = true;
    if (t.id !== undefined && t.id === current)
        out["current"] = true;
    if (t.groupId >= 0)
        out["grouped"] = true;
    return out;
}
export function tabInfo(t) {
    return {
        id: t.id,
        window: t.windowId,
        index: t.index,
        active: t.active,
        title: t.title ?? "",
        url: t.url ?? t.pendingUrl ?? "",
        status: t.status ?? "unknown",
        ...flags(t),
    };
}
export async function info(tabId) {
    const t = await exists(tabId);
    return t === undefined ? { id: tabId, closed: true } : tabInfo(t);
}
async function focus(t) {
    if (t.id !== undefined)
        await chrome.tabs.update(t.id, { active: true });
    await chrome.windows.update(t.windowId, { focused: true });
}
def("tabs", false, async (p) => {
    const win = optInt(p, "window", 0, Number.MAX_SAFE_INTEGER);
    await loadCurrent();
    const all = await chrome.tabs.query(win === undefined ? {} : { windowId: win });
    return { tabs: all.slice(0, 500).map(tabInfo) };
});
def("tab_open", false, async (p) => {
    const url = optStr(p, "url") ?? "about:blank";
    const win = optInt(p, "window", 0, Number.MAX_SAFE_INTEGER);
    const background = optBool(p, "background") ?? false;
    // First-load capture is opt-in because attachment affects every window.
    const t = await chrome.tabs.create({ url: "about:blank", active: !background, ...(win === undefined ? {} : { windowId: win }) });
    if (t.id === undefined)
        throw new CmdError("the browser gave the new tab no id");
    await setCurrent(t.id);
    if (optBool(p, "capture") === true)
        await attach(t.id);
    if (url !== "about:blank")
        await chrome.tabs.update(t.id, { url });
    return { tab: tabInfo(await chrome.tabs.get(t.id)) };
});
def("tab_close", false, async (p) => {
    const id = tabParam(p) ?? (await resolveTab(p));
    await chrome.tabs.remove(id);
    if (current === id)
        current = undefined;
    return { closed: id };
});
def("tab_activate", false, async (p) => {
    const id = await resolveTab(p);
    const t = await chrome.tabs.get(id);
    await focus(t);
    return { tab: tabInfo(await chrome.tabs.get(id)) };
});
def("tab_move", false, async (p) => {
    const id = await resolveTab(p);
    const index = optInt(p, "index", -1, 10_000) ?? -1;
    const win = optInt(p, "window", 0, Number.MAX_SAFE_INTEGER);
    await chrome.tabs.move(id, { index, ...(win === undefined ? {} : { windowId: win }) });
    return { tab: tabInfo(await chrome.tabs.get(id)) };
});
def("windows", false, async () => {
    const all = await chrome.windows.getAll({ populate: true });
    return {
        windows: all.slice(0, 200).map((w) => ({
            id: w.id,
            focused: w.focused,
            state: w.state,
            type: w.type,
            incognito: w.incognito,
            bounds: { left: w.left, top: w.top, width: w.width, height: w.height },
            tabs: w.tabs?.length ?? 0,
            active_tab: w.tabs?.find((t) => t.active)?.id,
        })),
    };
});
function windowSpec(p) {
    const width = optInt(p, "width", 100, 10_000);
    const height = optInt(p, "height", 100, 10_000);
    return {
        url: optStr(p, "url") ?? "about:blank",
        type: (optBool(p, "popup") ?? false) ? "popup" : "normal",
        focused: optBool(p, "focused") ?? true,
        ...(width === undefined ? {} : { width }),
        ...(height === undefined ? {} : { height }),
    };
}
def("window_open", false, async (p) => {
    const w = await chrome.windows.create(windowSpec(p));
    const tab = w?.tabs?.[0];
    if (tab?.id !== undefined)
        await setCurrent(tab.id);
    return { window: w?.id, tab: tab === undefined ? null : tabInfo(tab) };
});
def("window_close", false, async (p) => {
    const id = optInt(p, "window", 0, Number.MAX_SAFE_INTEGER);
    if (id === undefined)
        throw new CmdError("window is required");
    await chrome.windows.remove(id);
    return { closed: id };
});
def("tab_info", true, async (_p, ctx) => ({ tab: await info(ctx.tabId) }));
/** A URL to go to: anything but javascript:, which is for evaluate. */
export function navUrl(p) {
    const url = reqStr(p, "url").trim();
    if (/^javascript:/i.test(url))
        throw new CmdError("javascript: URLs are not navigated to: use evaluate");
    return url;
}
