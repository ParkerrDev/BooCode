// Going places in a tab, and waiting for a page to be ready.

import { send, state } from "./cdp.js";
import { evaluate } from "./page.js";
import { CmdError, optBool, optInt, optStr, rec, urlMatches, type Rec } from "./protocol.js";
import { def, sleep } from "./registry.js";
import { info, navUrl } from "./tabs.js";

const POLL_MS = 250;

async function readyState(tabId: number): Promise<string> {
  const v = await evaluate(tabId, "document.readyState", { timeoutMs: 3000 }).catch(() => "loading");
  return typeof v === "string" ? v : "loading";
}

/** Waits for the document to finish loading, up to the time given. */
export async function waitLoad(tabId: number, timeoutMs: number): Promise<boolean> {
  const tries = Math.ceil(timeoutMs / POLL_MS);
  for (let i = 0; i < tries; i += 1) {
    if ((await readyState(tabId)) === "complete") return true;
    await sleep(POLL_MS);
  }
  return false;
}

const SELECTOR_STATE = `(sel) => {
  const e = document.querySelector(sel);
  if (!e) return "detached";
  const r = e.getBoundingClientRect();
  const s = getComputedStyle(e);
  const seen = r.width > 0 && r.height > 0 && s.visibility !== "hidden" && s.display !== "none";
  return seen ? "visible" : "hidden";
}`;

interface WaitSpec {
  readonly load: boolean;
  readonly url: string | undefined;
  readonly selector: string | undefined;
  readonly want: string;
  readonly text: string | undefined;
  readonly idleMs: number | undefined;
}

function waitSpec(p: Rec): WaitSpec {
  const want = optStr(p, "state") ?? "visible";
  if (!["visible", "hidden", "attached", "detached"].includes(want)) {
    throw new CmdError("state is visible, hidden, attached or detached");
  }
  const w = {
    url: optStr(p, "url"),
    selector: optStr(p, "selector"),
    text: optStr(p, "text"),
    idleMs: optInt(p, "idle_ms", 0, 60_000),
    want,
  };
  const nothingElse = [w.url, w.selector, w.text, w.idleMs].every((v) => v === undefined);
  return { ...w, load: optBool(p, "load") ?? nothingElse };
}

async function selectorMet(tabId: number, selector: string, want: string): Promise<boolean> {
  const got = await evaluate(tabId, `(${SELECTOR_STATE})(${JSON.stringify(selector)})`, { timeoutMs: 3000 }).catch(() => "detached");
  if (want === "attached") return got !== "detached";
  return got === want;
}

async function urlMet(tabId: number, pattern: string): Promise<boolean> {
  const t = await chrome.tabs.get(tabId);
  return urlMatches(t.url ?? t.pendingUrl ?? "", pattern);
}

async function textMet(tabId: number, text: string): Promise<boolean> {
  const expr = `document.body ? document.body.innerText.includes(${JSON.stringify(text)}) : false`;
  return (await evaluate(tabId, expr, { timeoutMs: 3000 }).catch(() => false)) === true;
}

async function met(tabId: number, w: WaitSpec): Promise<boolean> {
  if (w.load && (await readyState(tabId)) !== "complete") return false;
  if (w.url !== undefined && !(await urlMet(tabId, w.url))) return false;
  if (w.selector !== undefined && !(await selectorMet(tabId, w.selector, w.want))) return false;
  return w.text === undefined || textMet(tabId, w.text);
}

def("wait_for", true, async (p, ctx) => {
  const w = waitSpec(p);
  const timeout = optInt(p, "timeout_ms", 0, 300_000) ?? 15_000;
  const started = Date.now();
  let quietSince = started;
  const tries = Math.max(1, Math.ceil(timeout / POLL_MS));
  for (let i = 0; i < tries; i += 1) {
    const now = Date.now();
    if (state(ctx.tabId).net.inFlight() > 0) quietSince = now;
    const idle = w.idleMs === undefined || now - quietSince >= w.idleMs;
    if (idle && (await met(ctx.tabId, w))) return { met: true, waited_ms: Date.now() - started, tab: await info(ctx.tabId) };
    await sleep(POLL_MS);
  }
  throw new CmdError(`not met in ${timeout} ms`);
});

def("navigate", true, async (p, ctx) => {
  const url = navUrl(p);
  const r = await send(ctx.tabId, "Page.navigate", { url });
  if (typeof r["errorText"] === "string" && r["errorText"] !== "") {
    throw new CmdError(`could not load ${url}: ${r["errorText"]}`);
  }
  const wait = optBool(p, "wait") ?? true;
  const loaded = wait ? await waitLoad(ctx.tabId, optInt(p, "timeout_ms", 0, 300_000) ?? 30_000) : false;
  return { loaded, tab: await info(ctx.tabId) };
});

async function history(tabId: number, step: number): Promise<unknown> {
  const h = await send(tabId, "Page.getNavigationHistory");
  const idx = h["currentIndex"];
  const entries = h["entries"];
  if (typeof idx !== "number" || !Array.isArray(entries)) throw new CmdError("no history");
  const target = rec(entries[idx + step]);
  const id = target["id"];
  if (typeof id !== "number") throw new CmdError(step < 0 ? "nothing to go back to" : "nothing to go forward to");
  await send(tabId, "Page.navigateToHistoryEntry", { entryId: id });
  await sleep(100);
  const loaded = await waitLoad(tabId, 15_000);
  return { loaded, tab: await info(tabId) };
}

def("back", true, async (_p, ctx) => history(ctx.tabId, -1));
def("forward", true, async (_p, ctx) => history(ctx.tabId, 1));

def("reload", true, async (p, ctx) => {
  await send(ctx.tabId, "Page.reload", { ignoreCache: optBool(p, "hard") ?? false });
  await sleep(100);
  const loaded = await waitLoad(ctx.tabId, optInt(p, "timeout_ms", 0, 300_000) ?? 30_000);
  return { loaded, tab: await info(ctx.tabId) };
});
