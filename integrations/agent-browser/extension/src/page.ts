// Running script in a page and finding the element or point an action means.

import { send } from "./cdp.js";
import { CmdError, isRec, rec, str, type Target } from "./protocol.js";

export interface EvalOptions {
  readonly timeoutMs?: number;
  readonly contextId?: number;
  readonly byValue?: boolean;
  /** Runs as if the user acted (window.open, clipboard): needs the debugger. */
  readonly gesture?: boolean;
}

/** Why the silent path was refused, so the debugger runs the script instead. */
class NoSilent extends Error {}

/**
 * Runs in the page's main world through chrome.scripting, which shows no
 * debugging bar. The value comes back as JSON; a page whose policy forbids
 * eval refuses, and the caller falls back to the debugger.
 */
function pageEval(src: string): Promise<{ ok: boolean; value?: unknown; error?: string; csp?: boolean }> {
  const plain = (v: unknown): unknown => {
    if (v === undefined) return null;
    if (v instanceof Node) return { description: v.nodeName, type: "object" };
    try {
      const j: unknown = JSON.stringify(v);
      return typeof j === "string" ? JSON.parse(j) : null;
    } catch {
      return { description: Object.prototype.toString.call(v), type: typeof v };
    }
  };
  let run: unknown;
  try {
    // eslint-disable-next-line no-eval -- evaluate is the tool's purpose: it runs the agent's script in the page
    run = (0, eval)(src);
  } catch (e) {
    const msg = e instanceof Error ? `${e.name}: ${e.message}` : String(e);
    const csp = e instanceof EvalError || /unsafe-eval|Content Security Policy|TrustedScript|Trusted Type/i.test(msg);
    return Promise.resolve({ ok: false, error: e instanceof Error && e.stack !== undefined ? e.stack.slice(0, 4000) : msg, csp });
  }
  return Promise.resolve(run).then(
    (v) => ({ ok: true, value: plain(v) }),
    (e: unknown) => ({ ok: false, error: e instanceof Error && e.stack !== undefined ? e.stack.slice(0, 4000) : String(e) }),
  );
}

export async function silentEval(tabId: number, expression: string, timeoutMs: number): Promise<unknown> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise<never>((_, reject) => {
    timer = setTimeout(() => {
      reject(new CmdError(`the script gave no answer in ${timeoutMs} ms`));
    }, timeoutMs);
  });
  const run = chrome.scripting.executeScript({ target: { tabId }, world: "MAIN", func: pageEval, args: [expression] });
  let got: chrome.scripting.InjectionResult[];
  try {
    got = await Promise.race([run, late]);
  } catch (e) {
    if (e instanceof CmdError) throw e;
    throw new NoSilent(e instanceof Error ? e.message : String(e));
  } finally {
    clearTimeout(timer);
  }
  const r = rec(got[0]?.result);
  if (r["ok"] === true) return r["value"] ?? null;
  if (r["csp"] === true || r["ok"] === undefined) throw new NoSilent(str(r["error"]));
  throw new CmdError(str(r["error"], "the script threw"));
}

function exceptionText(details: unknown): string {
  const d = rec(details);
  const desc = rec(d["exception"])["description"];
  if (typeof desc === "string") return desc.slice(0, 4000);
  return str(d["text"], "the script threw");
}

/** Runs an expression in the page, awaiting a promise, and gives its value. */
export async function evaluate(tabId: number, expression: string, o: EvalOptions = {}): Promise<unknown> {
  const timeout = o.timeoutMs ?? 20_000;
  const silentOk = o.contextId === undefined && o.gesture !== true && o.byValue !== false;
  if (silentOk) {
    try {
      return await silentEval(tabId, expression, timeout);
    } catch (e) {
      if (!(e instanceof NoSilent)) throw e;
    }
  }
  return cdpEval(tabId, expression, o, timeout);
}

async function cdpEval(tabId: number, expression: string, o: EvalOptions, timeout: number): Promise<unknown> {
  const r = await send(tabId, "Runtime.evaluate", {
    expression,
    awaitPromise: true,
    returnByValue: o.byValue ?? true,
    userGesture: true,
    timeout,
    ...(o.contextId === undefined ? {} : { contextId: o.contextId }),
  }, timeout + 5000);
  if (r["exceptionDetails"] !== undefined) throw new CmdError(exceptionText(r["exceptionDetails"]));
  const res = rec(r["result"]);
  if ("value" in res) return res["value"];
  if (typeof res["unserializableValue"] === "string") return res["unserializableValue"];
  if (typeof res["description"] === "string") return { description: res["description"], type: res["type"] };
  return res["type"] === "undefined" ? null : { type: res["type"] };
}

function goneRef(e: unknown, backendNodeId: number): never {
  const msg = e instanceof Error ? e.message : String(e);
  if (msg.includes("No node") || msg.includes("Could not find node")) {
    throw new CmdError(`ref e${backendNodeId} is gone from the page: take a new snapshot`);
  }
  throw e;
}

async function objectFor(tabId: number, backendNodeId: number): Promise<string> {
  try {
    const r = await send(tabId, "DOM.resolveNode", { backendNodeId, objectGroup: "agent-browser" });
    const id = rec(r["object"])["objectId"];
    if (typeof id !== "string") throw new CmdError(`ref e${backendNodeId} has no object`);
    return id;
  } catch (e) {
    return goneRef(e, backendNodeId);
  }
}

/** Calls a function with the element as `this`, giving its value. */
export async function callOn(tabId: number, backendNodeId: number, fn: string, args: readonly unknown[] = []): Promise<unknown> {
  const objectId = await objectFor(tabId, backendNodeId);
  try {
    const r = await send(tabId, "Runtime.callFunctionOn", {
      objectId,
      functionDeclaration: fn,
      arguments: args.map((value) => ({ value })),
      returnByValue: true,
      awaitPromise: true,
      userGesture: true,
    });
    if (r["exceptionDetails"] !== undefined) throw new CmdError(exceptionText(r["exceptionDetails"]));
    return rec(r["result"])["value"];
  } finally {
    await send(tabId, "Runtime.releaseObjectGroup", { objectGroup: "agent-browser" }).catch(() => undefined);
  }
}

/** The backend id of the first element a selector matches. */
export async function querySelector(tabId: number, selector: string): Promise<number> {
  const r = await send(tabId, "Runtime.evaluate", {
    expression: `document.querySelector(${JSON.stringify(selector)})`,
    objectGroup: "agent-browser",
  });
  if (r["exceptionDetails"] !== undefined) throw new CmdError(`bad selector ${selector}: ${exceptionText(r["exceptionDetails"])}`);
  const obj = rec(r["result"]);
  const objectId = obj["objectId"];
  if (typeof objectId !== "string") throw new CmdError(`nothing matches ${selector}`);
  try {
    const d = await send(tabId, "DOM.describeNode", { objectId });
    const id = rec(d["node"])["backendNodeId"];
    if (typeof id !== "number") throw new CmdError(`nothing matches ${selector}`);
    return id;
  } finally {
    await send(tabId, "Runtime.releaseObjectGroup", { objectGroup: "agent-browser" }).catch(() => undefined);
  }
}

export async function nodeOf(tabId: number, t: Target): Promise<number | undefined> {
  if (t.kind === "ref") return t.backendNodeId;
  if (t.kind === "selector") return querySelector(tabId, t.selector);
  return undefined;
}

export interface Point {
  readonly x: number;
  readonly y: number;
  readonly node?: number;
}

function center(quad: unknown): Point | undefined {
  if (!Array.isArray(quad)) return undefined;
  const n = quad.slice(0, 8).filter((v): v is number => typeof v === "number");
  if (n.length < 8) return undefined;
  let x = 0;
  let y = 0;
  n.forEach((v, i) => {
    if (i % 2 === 0) x += v / 4;
    else y += v / 4;
  });
  return { x, y };
}

/** The element's box, scrolled into view: the center of its first quad. */
export async function nodePoint(tabId: number, backendNodeId: number): Promise<Point> {
  try {
    await send(tabId, "DOM.scrollIntoViewIfNeeded", { backendNodeId });
    const r = await send(tabId, "DOM.getContentQuads", { backendNodeId });
    const quads = r["quads"];
    const c = Array.isArray(quads) ? center(quads[0]) : undefined;
    if (c === undefined) throw new CmdError(`ref e${backendNodeId} is not visible: it has no box on the page`);
    return { ...c, node: backendNodeId };
  } catch (e) {
    if (e instanceof CmdError && !e.message.includes("No node")) throw e;
    return goneRef(e, backendNodeId);
  }
}

export async function pointOf(tabId: number, t: Target): Promise<Point> {
  if (t.kind === "point") return { x: t.x, y: t.y };
  const node = await nodeOf(tabId, t);
  if (node === undefined) throw new CmdError("no element");
  return nodePoint(tabId, node);
}

/** The element's border box in page CSS pixels, for an element screenshot. */
export async function nodeBox(tabId: number, backendNodeId: number): Promise<{ x: number; y: number; width: number; height: number }> {
  await send(tabId, "DOM.scrollIntoViewIfNeeded", { backendNodeId }).catch(() => undefined);
  const r = await send(tabId, "DOM.getBoxModel", { backendNodeId });
  const border = rec(r["model"])["border"];
  if (!Array.isArray(border)) throw new CmdError(`ref e${backendNodeId} has no box`);
  const xs = border.filter((_, i) => i % 2 === 0).filter((v): v is number => typeof v === "number");
  const ys = border.filter((_, i) => i % 2 === 1).filter((v): v is number => typeof v === "number");
  const x = Math.min(...xs);
  const y = Math.min(...ys);
  const m = await send(tabId, "Page.getLayoutMetrics");
  const vp = rec(m["cssVisualViewport"]);
  const sx = typeof vp["pageX"] === "number" ? vp["pageX"] : 0;
  const sy = typeof vp["pageY"] === "number" ? vp["pageY"] : 0;
  return { x: x + sx, y: y + sy, width: Math.max(...xs) - x, height: Math.max(...ys) - y };
}

/** Whether the element is a password field, so typed text is kept out of the log. */
export async function isSecret(tabId: number, node: number | undefined): Promise<boolean> {
  const fn = "function(){const e=this;return !!e&&(e.type==='password'||/password|one-time-code/i.test(e.autocomplete||''));}";
  if (node !== undefined) return (await callOn(tabId, node, fn).catch(() => true)) === true;
  const v = await evaluate(tabId, `(${fn}).call(document.activeElement)`).catch(() => true);
  return v === true;
}

export function frameIds(tree: unknown): { id: string; parent?: string; url: string; name: string }[] {
  const out: { id: string; parent?: string; url: string; name: string }[] = [];
  const stack: unknown[] = [tree];
  for (let i = 0; i < 1000 && stack.length > 0; i += 1) {
    const node = stack.pop();
    if (!isRec(node)) continue;
    const f = rec(node["frame"]);
    const parent = f["parentId"];
    out.push({
      id: str(f["id"]),
      ...(typeof parent === "string" ? { parent } : {}),
      url: str(f["url"]),
      name: str(f["name"]),
    });
    const kids = node["childFrames"];
    if (Array.isArray(kids)) for (const k of kids) stack.push(k);
  }
  return out;
}
