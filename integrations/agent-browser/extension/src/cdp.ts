// chrome.debugger: attaching to a tab, sending CDP commands with a time
// limit, and feeding the tab's events into its console and network logs.

import { ConsoleLog, NetLog, headerMap, remoteText } from "./logs.js";
import { CmdError, isRec, rec, str, type Rec } from "./protocol.js";

export interface Dialog {
  readonly type: string;
  readonly message: string;
  readonly url: string;
  readonly defaultPrompt: string;
}

export class TabState {
  attached = false;
  /** Commands now running through the debugger on this tab. */
  busy = 0;
  /** Kept attached until this time (ms), for console and network logs. */
  watchUntil = 0;
  /** Kept attached while an emulation or header override is on. */
  hold = false;
  fileChooser: number | null = null;
  readonly console = new ConsoleLog(2000);
  readonly net = new NetLog(1500);
  private open: Dialog | null = null;
  readonly dialogWaiters = new Set<(d: Dialog) => void>();
  /** Each frame's main-world execution context, by frame id. */
  readonly contexts = new Map<string, number>();

  get dialog(): Dialog | null {
    return this.open;
  }

  opened(d: Dialog): void {
    this.open = d;
    for (const w of this.dialogWaiters) w(d);
    this.dialogWaiters.clear();
  }

  closed(): void {
    this.open = null;
  }

  chooserOpened(node: number | null): void {
    this.fileChooser = node;
  }

  detached(): void {
    this.attached = false;
    this.fileChooser = null;
  }
}

const states = new Map<number, TabState>();
const attaching = new Map<number, Promise<TabState>>();
const MAX_TABS = 200;

export const DEFAULT_TIMEOUT_MS = 30_000;
/**
 * The debugger leaves a tab this long after its last command. While any tab
 * is attached the browser shows "started debugging this browser" on every
 * window, so it stays only as long as the agent is acting.
 */
export const IDLE_DETACH_MS = 8_000;
const MAX_WATCH_MS = 600_000;
const idleTimers = new Map<number, ReturnType<typeof setTimeout>>();

function stopClock(tabId: number): void {
  clearTimeout(idleTimers.get(tabId));
  idleTimers.delete(tabId);
}

type AttachListener = (tabId: number, attached: boolean) => void;
const attachListeners: AttachListener[] = [];

/** Called with each tab the debugger attaches to or leaves. */
export function onAttachChange(l: AttachListener): void {
  if (attachListeners.length < 8) attachListeners.push(l);
}

function tell(tabId: number, attached: boolean): void {
  for (const l of attachListeners) {
    try {
      l(tabId, attached);
    } catch {
      // A listener's trouble is not the command's.
    }
  }
}

function keepFor(st: TabState): number {
  if (st.hold || st.dialog !== null || st.fileChooser !== null) return IDLE_DETACH_MS;
  return Math.max(IDLE_DETACH_MS, st.watchUntil - Date.now());
}

/** Starts the tab's idle clock again: it detaches when the clock runs out. */
function schedule(tabId: number, st: TabState): void {
  stopClock(tabId);
  idleTimers.set(tabId, setTimeout(() => {
    idleTimers.delete(tabId);
    if (!st.attached) return;
    if (st.busy > 0 || st.hold || st.dialog !== null || st.fileChooser !== null || st.watchUntil > Date.now()) {
      schedule(tabId, st);
      return;
    }
    void detach(tabId);
  }, keepFor(st)));
}

/** Leaves the tab now, if attached. */
export async function detach(tabId: number): Promise<void> {
  const st = states.get(tabId);
  if (st?.attached !== true) return;
  stopClock(tabId);
  st.detached();
  st.contexts.clear();
  await chrome.debugger.detach({ tabId }).catch(() => undefined);
  tell(tabId, false);
}

/** Keeps the tab attached for `ms` more, so its console and network logs fill. */
export async function watch(tabId: number, ms: number): Promise<TabState> {
  const st = await attach(tabId);
  st.watchUntil = Date.now() + Math.min(Math.max(ms, 0), MAX_WATCH_MS);
  schedule(tabId, st);
  return st;
}

/** Holds the tab attached (an override is on) or lets it go idle. */
export function setHold(tabId: number, on: boolean): void {
  const st = states.get(tabId);
  if (st === undefined) return;
  st.hold = on;
  schedule(tabId, st);
}

function newState(): TabState {
  return new TabState();
}

export function isAttached(tabId: number): boolean {
  return states.get(tabId)?.attached === true;
}

async function withTimeout<T>(p: Promise<T>, ms: number, what: string): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise<never>((_, reject) => {
    timer = setTimeout(() => {
      reject(new CmdError(`${what}: no answer in ${ms} ms`));
    }, ms);
  });
  try {
    return await Promise.race([p, late]);
  } finally {
    clearTimeout(timer);
  }
}

async function enableDomains(tabId: number): Promise<void> {
  const t = { tabId };
  await chrome.debugger.sendCommand(t, "Runtime.enable");
  await chrome.debugger.sendCommand(t, "Page.enable");
  await chrome.debugger.sendCommand(t, "Network.enable", { maxPostDataSize: 65536 });
  await chrome.debugger.sendCommand(t, "Log.enable");
  await chrome.debugger.sendCommand(t, "DOM.enable");
}

async function doAttach(tabId: number): Promise<TabState> {
  const st = states.get(tabId) ?? newState();
  try {
    await chrome.debugger.attach({ tabId }, "1.3");
  } catch (e) {
    const msg = e instanceof Error ? e.message : String(e);
    // Already attached by us, after the service worker woke again.
    if (!msg.includes("Another debugger is already attached")) {
      throw new CmdError(`cannot attach to tab ${tabId}: ${msg}`);
    }
  }
  st.attached = true;
  if (states.size >= MAX_TABS && !states.has(tabId)) {
    const first = states.keys().next();
    if (first.done !== true) states.delete(first.value);
  }
  states.set(tabId, st);
  await enableDomains(tabId);
  schedule(tabId, st);
  tell(tabId, true);
  return st;
}

/** The tab's state, attaching the debugger first if it is not yet. */
export async function attach(tabId: number): Promise<TabState> {
  const st = states.get(tabId);
  if (st?.attached === true) return st;
  const pending = attaching.get(tabId);
  if (pending !== undefined) return pending;
  const p = doAttach(tabId).finally(() => attaching.delete(tabId));
  attaching.set(tabId, p);
  return p;
}

export async function send(tabId: number, method: string, params?: Rec, timeoutMs?: number): Promise<Rec> {
  const st = await attach(tabId);
  st.busy += 1;
  try {
    return await sendAttached(tabId, method, params, timeoutMs);
  } finally {
    st.busy = Math.max(0, st.busy - 1);
    schedule(tabId, st);
  }
}

async function sendAttached(tabId: number, method: string, params?: Rec, timeoutMs?: number): Promise<Rec> {
  if (method.startsWith("Input.") || method === "DOM.focus") {
    const tab = await chrome.tabs.get(tabId);
    if (!tab.active) throw new CmdError("the target tab is inactive: input was not sent; use an active tab in a separate agent window");
  }
  const call = chrome.debugger.sendCommand({ tabId }, method, params === undefined ? undefined : { ...params });
  try {
    const out = await withTimeout(call, timeoutMs ?? DEFAULT_TIMEOUT_MS, method);
    return rec(out);
  } catch (e) {
    if (e instanceof CmdError) throw e;
    throw new CmdError(`${method}: ${e instanceof Error ? e.message : String(e)}`);
  }
}

export function state(tabId: number): TabState {
  const st = states.get(tabId);
  if (st !== undefined) return st;
  const fresh = newState();
  states.set(tabId, fresh);
  return fresh;
}

/** Resolves with the next JS dialog on the tab, or never. */
export function nextDialog(tabId: number): { promise: Promise<Dialog>; cancel: () => void } {
  const st = state(tabId);
  let waiter: ((d: Dialog) => void) | undefined;
  const promise = new Promise<Dialog>((resolve) => {
    waiter = resolve;
    st.dialogWaiters.add(resolve);
  });
  return {
    promise,
    cancel: () => {
      if (waiter !== undefined) st.dialogWaiters.delete(waiter);
    },
  };
}

function onConsole(st: TabState, p: Rec): void {
  const args = Array.isArray(p["args"]) ? p["args"] : [];
  const text = args.slice(0, 20).map(remoteText).join(" ").slice(0, 4000);
  const frames = rec(p["stackTrace"])["callFrames"];
  const top = Array.isArray(frames) ? rec(frames[0]) : {};
  const url = top["url"];
  const line = top["lineNumber"];
  st.console.push({
    time: Date.now(),
    level: typeof p["type"] === "string" ? p["type"] : "log",
    source: "console",
    text,
    ...(typeof url === "string" && url !== "" ? { url } : {}),
    ...(typeof line === "number" ? { line: line + 1 } : {}),
  });
}

function onException(st: TabState, p: Rec): void {
  const d = rec(p["exceptionDetails"]);
  const ex = rec(d["exception"]);
  const desc = ex["description"];
  const text = typeof desc === "string" ? desc : str(d["text"], "exception");
  const url = d["url"];
  const line = d["lineNumber"];
  st.console.push({
    time: Date.now(),
    level: "error",
    source: "exception",
    text: text.slice(0, 4000),
    ...(typeof url === "string" && url !== "" ? { url } : {}),
    ...(typeof line === "number" ? { line: line + 1 } : {}),
  });
}

function onLogEntry(st: TabState, p: Rec): void {
  const e = rec(p["entry"]);
  const url = e["url"];
  st.console.push({
    time: Date.now(),
    level: typeof e["level"] === "string" ? e["level"] : "info",
    source: typeof e["source"] === "string" ? e["source"] : "browser",
    text: str(e["text"]).slice(0, 4000),
    ...(typeof url === "string" && url !== "" ? { url } : {}),
  });
}

function onRequest(st: TabState, p: Rec): void {
  const r = rec(p["request"]);
  const id = p["requestId"];
  if (typeof id !== "string") return;
  st.net.started({
    requestId: id,
    url: str(r["url"]).slice(0, 2000),
    method: str(r["method"], "GET"),
    type: str(p["type"], "Other"),
    start: Date.now(),
    requestHeaders: headerMap(r["headers"], 500),
  });
}

function onResponse(st: TabState, p: Rec): void {
  const id = p["requestId"];
  const e = typeof id === "string" ? st.net.get(id) : undefined;
  if (e === undefined) return;
  const r = rec(p["response"]);
  if (typeof r["status"] === "number") e.status = r["status"];
  if (typeof r["statusText"] === "string") e.statusText = r["statusText"];
  if (typeof r["mimeType"] === "string") e.mimeType = r["mimeType"];
  e.fromCache = r["fromDiskCache"] === true || r["fromServiceWorker"] === true;
  e.responseHeaders = headerMap(r["headers"], 500);
}

function onDialog(st: TabState, p: Rec): void {
  st.opened({
    type: str(p["type"], "alert"),
    message: str(p["message"]).slice(0, 4000),
    url: str(p["url"]),
    defaultPrompt: str(p["defaultPrompt"]),
  });
}

type Handler = (st: TabState, p: Rec) => void;

const HANDLERS: Readonly<Record<string, Handler>> = {
  "Runtime.consoleAPICalled": onConsole,
  "Runtime.exceptionThrown": onException,
  "Log.entryAdded": onLogEntry,
  "Network.requestWillBeSent": onRequest,
  "Network.responseReceived": onResponse,
  "Network.loadingFinished": (st, p) => {
    const size = p["encodedDataLength"];
    st.net.finished(str(p["requestId"]), Date.now(), typeof size === "number" ? size : undefined, undefined);
  },
  "Network.loadingFailed": (st, p) => {
    st.net.finished(str(p["requestId"]), Date.now(), undefined, str(p["errorText"], "failed"));
  },
  "Page.javascriptDialogOpening": onDialog,
  "Page.fileChooserOpened": (st, p) => {
    st.chooserOpened(typeof p["backendNodeId"] === "number" ? p["backendNodeId"] : null);
  },
  "Runtime.executionContextCreated": (st, p) => {
    const c = rec(p["context"]);
    const aux = rec(c["auxData"]);
    const frame = aux["frameId"];
    if (aux["isDefault"] === true && typeof frame === "string" && typeof c["id"] === "number" && st.contexts.size < 500) {
      st.contexts.set(frame, c["id"]);
    }
  },
  "Runtime.executionContextsCleared": (st) => {
    st.contexts.clear();
  },
  "Page.javascriptDialogClosed": (st) => {
    st.closed();
  },
};

/** Leaves every tab a worker before this one left attached. */
async function detachLeftovers(): Promise<void> {
  const targets = await chrome.debugger.getTargets().catch(() => []);
  for (const t of targets.slice(0, 500)) {
    if (t.attached && t.tabId !== undefined && !isAttached(t.tabId)) {
      await chrome.debugger.detach({ tabId: t.tabId }).catch(() => undefined);
    }
  }
}

export function listen(): void {
  void detachLeftovers();
  chrome.debugger.onEvent.addListener((source, method, params) => {
    if (source.tabId === undefined || source.sessionId !== undefined) return;
    const h = HANDLERS[method];
    if (h === undefined) return;
    h(state(source.tabId), isRec(params) ? params : {});
  });
  chrome.debugger.onDetach.addListener((source) => {
    if (source.tabId === undefined) return;
    const st = states.get(source.tabId);
    if (st === undefined) return;
    stopClock(source.tabId);
    st.detached();
    st.contexts.clear();
    tell(source.tabId, false);
  });
  chrome.tabs.onRemoved.addListener((tabId) => {
    stopClock(tabId);
    states.delete(tabId);
  });
}
