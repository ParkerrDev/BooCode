// Looking inside: script, console, network, headers, emulation, raw CDP.

import { send, setHold, state, watch } from "./cdp.js";
import { DEVICES, deviceNames, type Device } from "./devices.js";
import { evaluate } from "./page.js";
import { clip, CmdError, isRec, optBool, optInt, optNum, optStr, rec, reqStr, type Rec } from "./protocol.js";
import { def } from "./registry.js";
import { info } from "./tabs.js";

async function frameContext(tabId: number, frame: string): Promise<number> {
  const st = state(tabId);
  const known = st.contexts.get(frame);
  if (known !== undefined) return known;
  // A frame the main world of which was never reported: an isolated world,
  // which sees the DOM but not the page's own script variables.
  const r = await send(tabId, "Page.createIsolatedWorld", { frameId: frame, worldName: "agent-browser", grantUniveralAccess: false });
  const id = r["executionContextId"];
  if (typeof id !== "number") throw new CmdError(`no context for frame ${frame}`);
  return id;
}

def("evaluate", true, async (p, ctx) => {
  const expression = reqStr(p, "expression");
  const frame = optStr(p, "frame");
  const timeoutMs = optInt(p, "timeout_ms", 1, 300_000) ?? 20_000;
  const contextId = frame === undefined ? undefined : await frameContext(ctx.tabId, frame);
  const gesture = optBool(p, "gesture") ?? false;
  const value = await evaluate(ctx.tabId, expression, { timeoutMs, gesture, ...(contextId === undefined ? {} : { contextId }) });
  const text = value === undefined ? "undefined" : JSON.stringify(value);
  const max = optInt(p, "max_chars", 100, 2_000_000) ?? 100_000;
  return { value: text.length > max ? clip(text, max) : value, tab: await info(ctx.tabId) };
});

def("mark", true, (_p, ctx) => {
  const st = state(ctx.tabId);
  return { console: st.console.mark(), network: st.net.mark() };
});

/** Logs fill only while attached: reading them keeps the tab watched a while. */
async function watched(p: Rec, tabId: number): Promise<ReturnType<typeof state>> {
  const seconds = optInt(p, "watch", 0, 600) ?? 60;
  return seconds > 0 ? watch(tabId, seconds * 1000) : state(tabId);
}

def("console", true, async (p, ctx) => {
  const st = await watched(p, ctx.tabId);
  const since = optInt(p, "since", 0, Number.MAX_SAFE_INTEGER) ?? 0;
  const limit = optInt(p, "limit", 1, 2000) ?? 200;
  const level = optStr(p, "level");
  return { entries: st.console.since(since, limit, level), mark: st.console.mark(), attached: st.attached };
});

def("network", true, async (p, ctx) => {
  const st = await watched(p, ctx.tabId);
  const headers = optBool(p, "headers") ?? false;
  const filter = optStr(p, "filter");
  const list = st.net.query({
    since: optInt(p, "since", 0, Number.MAX_SAFE_INTEGER) ?? 0,
    limit: optInt(p, "limit", 1, 1500) ?? 200,
    failedOnly: optBool(p, "failed") ?? false,
    ...(filter === undefined ? {} : { filter }),
  });
  const entries = list.map((e) => {
    const { requestHeaders, responseHeaders, ...rest } = e;
    return headers ? { ...rest, requestHeaders, responseHeaders } : rest;
  });
  return { entries, mark: st.net.mark(), in_flight: st.net.inFlight() };
});

def("network_body", true, async (p, ctx) => {
  const requestId = reqStr(p, "request_id");
  const max = optInt(p, "max_chars", 100, 5_000_000) ?? 100_000;
  const r = await send(ctx.tabId, "Network.getResponseBody", { requestId });
  const body = typeof r["body"] === "string" ? r["body"] : "";
  if (r["base64Encoded"] === true) {
    const wantB64 = optBool(p, "base64") ?? false;
    return { base64: true, bytes: Math.floor((body.length * 3) / 4), ...(wantB64 ? { body: clip(body, max) } : {}) };
  }
  return { base64: false, body: clip(body, max) };
});

def("set_headers", true, async (p, ctx) => {
  const h = p["headers"];
  if (!isRec(h)) throw new CmdError("headers is an object of name to value");
  const headers: Record<string, string> = {};
  for (const [k, v] of Object.entries(h).slice(0, 100)) {
    if (typeof v !== "string") throw new CmdError(`header ${k} must be a string`);
    headers[k] = v;
  }
  await send(ctx.tabId, "Network.setExtraHTTPHeaders", { headers });
  setHold(ctx.tabId, Object.keys(headers).length > 0);
  return { headers: Object.keys(headers) };
});

async function resetEmulation(tabId: number): Promise<void> {
  await send(tabId, "Emulation.clearDeviceMetricsOverride");
  await send(tabId, "Emulation.setTouchEmulationEnabled", { enabled: false });
  await send(tabId, "Emulation.setEmulatedMedia", { media: "", features: [] });
  // An empty override is no override: the browser's own user agent again.
  await send(tabId, "Emulation.setUserAgentOverride", { userAgent: "" }).catch(() => undefined);
}

interface Metrics {
  readonly width: number;
  readonly height: number;
  readonly dpr: number;
  readonly mobile: boolean;
  readonly ua: string;
}

function deviceFor(name: string | undefined): Device | undefined {
  if (name === undefined) return undefined;
  const dev = DEVICES[name];
  if (dev === undefined) throw new CmdError(`no device ${name}: one of ${deviceNames().join(", ")}`);
  return dev;
}

function metrics(p: Rec): Metrics | undefined {
  const base = deviceFor(optStr(p, "device")) ?? { width: 0, height: 0, dpr: 1, mobile: false, userAgent: "" };
  const width = optInt(p, "width", 100, 10_000) ?? base.width;
  const height = optInt(p, "height", 100, 10_000) ?? base.height;
  if (width === 0 || height === 0) return undefined;
  return {
    width,
    height,
    dpr: optNum(p, "dpr") ?? base.dpr,
    mobile: optBool(p, "mobile") ?? base.mobile,
    ua: optStr(p, "user_agent") ?? base.userAgent,
  };
}

async function applyMetrics(tabId: number, m: Metrics, touch: boolean | undefined): Promise<void> {
  await send(tabId, "Emulation.setDeviceMetricsOverride", { width: m.width, height: m.height, deviceScaleFactor: m.dpr, mobile: m.mobile, screenWidth: m.width, screenHeight: m.height });
  await send(tabId, "Emulation.setTouchEmulationEnabled", { enabled: touch ?? m.mobile });
}

def("emulate", true, async (p, ctx) => {
  if (optBool(p, "reset") === true) {
    await resetEmulation(ctx.tabId);
    setHold(ctx.tabId, false);
    return { reset: true };
  }
  const m = metrics(p);
  if (m !== undefined) await applyMetrics(ctx.tabId, m, optBool(p, "touch"));
  const ua = m === undefined ? optStr(p, "user_agent") : m.ua;
  if (ua !== undefined && ua !== "") await send(ctx.tabId, "Emulation.setUserAgentOverride", { userAgent: ua });
  const scheme = optStr(p, "color_scheme");
  if (scheme !== undefined) {
    await send(ctx.tabId, "Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: scheme }] });
  }
  setHold(ctx.tabId, true);
  return { emulating: m ?? null, color_scheme: scheme ?? null };
});

def("watch", true, async (p, ctx) => {
  const seconds = optInt(p, "seconds", 0, 600) ?? 120;
  await watch(ctx.tabId, seconds * 1000);
  return { watching_seconds: seconds, note: "the console and network logs fill while the debugger stays attached; the debugging bar shows meanwhile" };
});

def("cdp", true, async (p, ctx) => {
  const method = reqStr(p, "method");
  if (!/^[A-Z][A-Za-z]+\.[a-zA-Z]+$/.test(method)) throw new CmdError(`not a CDP method: ${method}`);
  const params = p["params"];
  const timeout = optInt(p, "timeout_ms", 1, 300_000) ?? 30_000;
  const r = await send(ctx.tabId, method, isRec(params) ? params : undefined, timeout);
  return { result: rec(r) };
});
