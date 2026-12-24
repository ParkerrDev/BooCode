// Showing the person which tab the agent works in: a glowing frame and an
// "agent" label on the page, a badge on this extension's toolbar button for
// that tab, and an "agent" tab group for the tabs the agent opened. The page
// marks go a few seconds after the agent's last command there.

const SHOW_MS = 8_000;
const GROUP_TITLE = "agent";
const badgeTimers = new Map<number, ReturnType<typeof setTimeout>>();

/** Draws the frame in the page, or keeps it a while longer. Runs in the page. */
function drawFrame(showMs: number, label: string): void {
  const id = "agent-browser-frame";
  const w = window as unknown as { agentBrowserFrameTimer?: number };
  let host = document.getElementById(id);
  if (host === null) {
    host = document.createElement("div");
    host.id = id;
    host.setAttribute("aria-hidden", "true");
    host.style.cssText = "all:initial;position:fixed;inset:0;pointer-events:none;z-index:2147483647;";
    const root = host.attachShadow({ mode: "closed" });
    const style = document.createElement("style");
    style.textContent = [
      ".f{position:fixed;inset:0;border:3px solid #e8a33d;box-shadow:inset 0 0 14px rgba(232,163,61,.55);pointer-events:none;}",
      ".l{position:fixed;top:6px;right:10px;font:600 12px/1.6 system-ui,sans-serif;color:#1b1206;background:#e8a33d;",
      "padding:0 8px;border-radius:9px;pointer-events:none;opacity:.92;}",
    ].join("");
    const frame = document.createElement("div");
    frame.className = "f";
    const tag = document.createElement("div");
    tag.className = "l";
    tag.textContent = label;
    root.append(style, frame, tag);
    document.documentElement.append(host);
  }
  window.clearTimeout(w.agentBrowserFrameTimer);
  w.agentBrowserFrameTimer = window.setTimeout(() => {
    document.getElementById(id)?.remove();
  }, showMs);
}

/** Takes the frame off the page at once. Runs in the page. */
function eraseFrame(): void {
  document.getElementById("agent-browser-frame")?.remove();
}

async function badge(tabId: number, on: boolean): Promise<void> {
  await chrome.action.setBadgeText({ tabId, text: on ? "AI" : "" });
  if (on) await chrome.action.setBadgeBackgroundColor({ tabId, color: "#e8a33d" });
  await chrome.action.setTitle({ tabId, title: on ? "agent-browser: an agent is working in this tab" : "agent-browser" });
}

/**
 * Marks the tab as the one the agent works in, for a few seconds. Callers do
 * not wait for it: a page held by an alert runs no script until it closes.
 */
export async function mark(tabId: number): Promise<void> {
  clearTimeout(badgeTimers.get(tabId));
  badgeTimers.set(tabId, setTimeout(() => {
    badgeTimers.delete(tabId);
    void badge(tabId, false).catch(() => undefined);
  }, SHOW_MS));
  await badge(tabId, true).catch(() => undefined);
  await chrome.scripting.executeScript({ target: { tabId }, func: drawFrame, args: [SHOW_MS, "agent"] }).catch(() => undefined);
}

/**
 * Takes the page marks off, before a screenshot or a PDF. A page held by an
 * alert or confirm runs no script, so this waits half a second at most.
 */
export async function unmark(tabId: number): Promise<void> {
  const erase = chrome.scripting.executeScript({ target: { tabId }, func: eraseFrame }).catch(() => undefined);
  await Promise.race([erase, new Promise<void>((resolve) => setTimeout(resolve, 500))]);
}

/** Puts a tab the agent opened in the window's "agent" tab group. */
export async function group(tabId: number): Promise<void> {
  try {
    const tab = await chrome.tabs.get(tabId);
    const win = await chrome.windows.get(tab.windowId);
    if (win.type !== "normal") return;
    const groups = await chrome.tabGroups.query({ windowId: tab.windowId, title: GROUP_TITLE });
    const existing = groups[0];
    if (existing !== undefined) {
      await chrome.tabs.group({ groupId: existing.id, tabIds: [tabId] });
      return;
    }
    const groupId = await chrome.tabs.group({ tabIds: [tabId], createProperties: { windowId: tab.windowId } });
    await chrome.tabGroups.update(groupId, { title: GROUP_TITLE, color: "orange" });
  } catch {
    // A tab that closed or a window that cannot hold groups keeps no group.
  }
}
