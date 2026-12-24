// Acting on a page through CDP Input.*, so the page sees trusted events:
// click, hover, drag, type, fill, select, check, keys, scroll, files, dialogs.

import { nextDialog, send, state, type Dialog } from "./cdp.js";
import { charEvents, comboEvents, keyDef, type KeyEvent, MOD_ALT, MOD_CTRL, MOD_META, MOD_SHIFT, parseSequence } from "./keys.js";
import { callOn, evaluate, isSecret, nodeOf, nodePoint, pointOf, type Point } from "./page.js";
import { CmdError, needTarget, optBool, optInt, optNum, optStr, optStrList, parseTarget, rec, reqStr, type Rec, type Target } from "./protocol.js";
import { def, sleep } from "./registry.js";
import { info } from "./tabs.js";

type Button = "left" | "right" | "middle" | "none";

const BUTTON_BITS: Readonly<Record<Button, number>> = { none: 0, left: 1, right: 2, middle: 4 };

function button(p: Rec): Button {
  const b = optStr(p, "button") ?? "left";
  if (b !== "left" && b !== "right" && b !== "middle") throw new CmdError("button is left, right or middle");
  return b;
}

function modifiers(p: Rec): number {
  const list = optStrList(p, "modifiers", 4) ?? [];
  let bits = 0;
  for (const name of list) {
    const k = keyDef(name).key;
    const bit = ({ Alt: MOD_ALT, Control: MOD_CTRL, Meta: MOD_META, Shift: MOD_SHIFT } as Readonly<Record<string, number>>)[k];
    if (bit === undefined) throw new CmdError(`${name} is not a modifier`);
    bits |= bit;
  }
  return bits;
}

interface MouseOpts {
  readonly button?: Button;
  readonly clickCount?: number;
  readonly modifiers?: number;
  readonly held?: Button;
}

async function mouse(tabId: number, type: string, at: Point, o: MouseOpts = {}): Promise<void> {
  const b = o.button ?? "none";
  const held = o.held ?? (type === "mousePressed" ? b : "none");
  await send(tabId, "Input.dispatchMouseEvent", {
    type,
    x: at.x,
    y: at.y,
    button: b,
    buttons: BUTTON_BITS[held],
    clickCount: o.clickCount ?? 0,
    modifiers: o.modifiers ?? 0,
  });
}

function noDialogOpen(tabId: number): void {
  const d = state(tabId).dialog;
  if (d !== null) throw new CmdError(`a ${d.type} dialog is open (${JSON.stringify(d.message)}): answer it with the dialog tool`);
}

/** Runs input work, returning early if it opens a JS dialog, which blocks it. */
async function watchingDialogs(tabId: number, work: () => Promise<void>): Promise<{ dialog?: Dialog }> {
  noDialogOpen(tabId);
  state(tabId).fileChooser = null;
  await send(tabId, "Page.setInterceptFileChooserDialog", { enabled: true });
  const d = nextDialog(tabId);
  try {
    const done = work().then(() => null);
    const won = await Promise.race([done, d.promise]);
    if (won === null) return {};
    done.catch(() => undefined);
    return { dialog: won };
  } finally {
    d.cancel();
    if (state(tabId).dialog === null) await send(tabId, "Page.setInterceptFileChooserDialog", { enabled: false });
  }
}

async function click(tabId: number, at: Point, b: Button, count: number, mods: number): Promise<void> {
  await mouse(tabId, "mouseMoved", at, { modifiers: mods });
  for (let i = 1; i <= count; i += 1) {
    await mouse(tabId, "mousePressed", at, { button: b, clickCount: i, modifiers: mods });
    await mouse(tabId, "mouseReleased", at, { button: b, clickCount: i, modifiers: mods });
  }
}

def("click", true, async (p, ctx) => {
  const at = await pointOf(ctx.tabId, needTarget(p));
  const count = optInt(p, "count", 1, 3) ?? ((optBool(p, "double") ?? false) ? 2 : 1);
  const r = await watchingDialogs(ctx.tabId, () => click(ctx.tabId, at, button(p), count, modifiers(p)));
  await sleep(50);
  return { clicked: { x: Math.round(at.x), y: Math.round(at.y) }, ...r, fileChooser: state(ctx.tabId).fileChooser !== null, tab: await info(ctx.tabId) };
});

def("hover", true, async (p, ctx) => {
  const at = await pointOf(ctx.tabId, needTarget(p));
  await mouse(ctx.tabId, "mouseMoved", at);
  return { hovered: { x: Math.round(at.x), y: Math.round(at.y) } };
});

def("drag", true, async (p, ctx) => {
  const from = await pointOf(ctx.tabId, needTarget(rec(p["from"])));
  const to = await pointOf(ctx.tabId, needTarget(rec(p["to"])));
  const steps = optInt(p, "steps", 1, 100) ?? 12;
  await mouse(ctx.tabId, "mouseMoved", from);
  await mouse(ctx.tabId, "mousePressed", from, { button: "left", clickCount: 1 });
  for (let i = 1; i <= steps; i += 1) {
    const at = { x: from.x + ((to.x - from.x) * i) / steps, y: from.y + ((to.y - from.y) * i) / steps };
    await mouse(ctx.tabId, "mouseMoved", at, { held: "left" });
    await sleep(16);
  }
  await mouse(ctx.tabId, "mouseReleased", to, { button: "left", clickCount: 1 });
  return { from: { x: Math.round(from.x), y: Math.round(from.y) }, to: { x: Math.round(to.x), y: Math.round(to.y) } };
});

/** Puts the keyboard focus on the target: focus for an element, a click for a point. */
async function focusTarget(tabId: number, t: Target | undefined): Promise<number | undefined> {
  if (t === undefined) return undefined;
  if (t.kind === "point") {
    await click(tabId, t, "left", 1, 0);
    return undefined;
  }
  const node = await nodeOf(tabId, t);
  if (node === undefined) return undefined;
  await nodePoint(tabId, node);
  await send(tabId, "DOM.focus", { backendNodeId: node });
  return node;
}

async function key(tabId: number, e: KeyEvent): Promise<void> {
  await send(tabId, "Input.dispatchKeyEvent", { ...e });
}

async function pressOne(tabId: number, name: string): Promise<void> {
  for (const e of comboEvents({ modifiers: 0, mods: [], main: keyDef(name) })) await key(tabId, e);
}

def("type", true, async (p, ctx) => {
  const text = reqStr(p, "text");
  if (text.length > 20_000) throw new CmdError("at most 20000 characters at once");
  const node = await focusTarget(ctx.tabId, parseTarget(p));
  if (await isSecret(ctx.tabId, node)) ctx.secret();
  const delay = optInt(p, "delay_ms", 0, 1000) ?? 0;
  const r = await watchingDialogs(ctx.tabId, async () => {
    for (const ch of Array.from(text)) {
      for (const e of charEvents(ch)) await key(ctx.tabId, e);
      if (delay > 0) await sleep(delay);
    }
    if (optBool(p, "submit") === true) await pressOne(ctx.tabId, "Enter");
  });
  return { typed: Array.from(text).length, ...r };
});

const CLEAR = `function(value) {
  const e = this;
  const direct = ['date', 'time', 'datetime-local', 'month', 'week', 'color', 'range'];
  if (e.tagName === 'INPUT' && direct.includes(e.type)) {
    const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
    set.call(e, value);
    e.dispatchEvent(new Event('input', { bubbles: true }));
    e.dispatchEvent(new Event('change', { bubbles: true }));
    return 'set';
  }
  e.focus();
  if (typeof e.select === 'function') e.select();
  else if (e.isContentEditable) {
    const r = document.createRange(); r.selectNodeContents(e);
    const s = getSelection(); s.removeAllRanges(); s.addRange(r);
  }
  return 'selected';
}`;

def("fill", true, async (p, ctx) => {
  const value = optStr(p, "value") ?? optStr(p, "text") ?? "";
  if (value.length > 200_000) throw new CmdError("value is too long");
  const node = await focusTarget(ctx.tabId, needTarget(p));
  if (node === undefined) throw new CmdError("fill needs a ref or a selector");
  if (await isSecret(ctx.tabId, node)) ctx.secret();
  const how = await callOn(ctx.tabId, node, CLEAR, [value]);
  if (how !== "set") {
    if (value === "") await pressOne(ctx.tabId, "Delete");
    else await send(ctx.tabId, "Input.insertText", { text: value });
  }
  if (optBool(p, "submit") === true) await pressOne(ctx.tabId, "Enter");
  return { filled: true, length: value.length };
});

const SELECT = `function(values, labels) {
  const e = this;
  if (e.tagName !== 'SELECT') return { error: 'not a select element: ' + e.tagName.toLowerCase() };
  const want = (o) => values.includes(o.value) || labels.includes(o.label) || labels.includes(o.text.trim());
  let n = 0;
  for (const o of e.options) { const on = want(o) && (e.multiple || n === 0); o.selected = on; if (on) n++; }
  e.dispatchEvent(new Event('input', { bubbles: true }));
  e.dispatchEvent(new Event('change', { bubbles: true }));
  return { selected: [...e.selectedOptions].map(o => o.value) };
}`;

def("select", true, async (p, ctx) => {
  const node = await nodeOf(ctx.tabId, needTarget(p));
  if (node === undefined) throw new CmdError("select needs a ref or a selector");
  const values = optStrList(p, "values", 200) ?? [];
  const labels = optStrList(p, "labels", 200) ?? [];
  if (values.length + labels.length === 0) throw new CmdError("give values or labels");
  const r = rec(await callOn(ctx.tabId, node, SELECT, [values, labels]));
  if (typeof r["error"] === "string") throw new CmdError(r["error"]);
  return r;
});

const CHECKED = "function(){ return this.checked === undefined ? this.getAttribute('aria-checked') === 'true' : this.checked; }";

def("check", true, async (p, ctx) => {
  const want = optBool(p, "checked") ?? true;
  const node = await nodeOf(ctx.tabId, needTarget(p));
  if (node === undefined) throw new CmdError("check needs a ref or a selector");
  if ((await callOn(ctx.tabId, node, CHECKED)) !== want) {
    const at = await nodePoint(ctx.tabId, node);
    await click(ctx.tabId, at, "left", 1, 0);
  }
  return { checked: (await callOn(ctx.tabId, node, CHECKED)) === true };
});

def("press", true, async (p, ctx) => {
  const combos = parseSequence(reqStr(p, "keys"));
  const repeat = optInt(p, "repeat", 1, 100) ?? 1;
  await focusTarget(ctx.tabId, parseTarget(p));
  const r = await watchingDialogs(ctx.tabId, async () => {
    for (let i = 0; i < repeat; i += 1) for (const c of combos) for (const e of comboEvents(c)) await key(ctx.tabId, e);
  });
  return { pressed: combos.length * repeat, ...r, fileChooser: state(ctx.tabId).fileChooser !== null, tab: await info(ctx.tabId) };
});

async function viewportCenter(tabId: number): Promise<Point> {
  const m = await send(tabId, "Page.getLayoutMetrics");
  const vp = rec(m["cssLayoutViewport"]);
  const w = typeof vp["clientWidth"] === "number" ? vp["clientWidth"] : 800;
  const h = typeof vp["clientHeight"] === "number" ? vp["clientHeight"] : 600;
  return { x: w / 2, y: h / 2 };
}

def("scroll", true, async (p, ctx) => {
  const t = parseTarget(p);
  const dx = optNum(p, "dx") ?? 0;
  const dy = optNum(p, "dy") ?? (t === undefined || t.kind === "point" ? 600 : 0);
  const at = t === undefined ? await viewportCenter(ctx.tabId) : await pointOf(ctx.tabId, t);
  if (dx !== 0 || dy !== 0) {
    await send(ctx.tabId, "Input.dispatchMouseEvent", { type: "mouseWheel", x: at.x, y: at.y, deltaX: dx, deltaY: dy });
    await sleep(150);
  }
  const pos = await evaluate(ctx.tabId, "({ x: scrollX, y: scrollY, height: document.documentElement.scrollHeight, viewport: innerHeight })");
  return { scroll: pos };
});

def("upload", true, async (p, ctx) => {
  const files = optStrList(p, "files", 100) ?? [];
  if (files.length === 0) throw new CmdError("files is required");
  const target = parseTarget(p);
  const node = target === undefined ? state(ctx.tabId).fileChooser ?? undefined : await nodeOf(ctx.tabId, target);
  if (node === undefined) throw new CmdError("upload needs a file chooser or a ref or selector for an input of type file");
  await send(ctx.tabId, "DOM.setFileInputFiles", { files, backendNodeId: node });
  state(ctx.tabId).fileChooser = null;
  return { uploaded: files.length };
});

def("dialog", true, async (p, ctx) => {
  const st = state(ctx.tabId);
  const action = optStr(p, "action") ?? "status";
  if (action === "status" || st.dialog === null) return { open: st.dialog };
  if (action !== "accept" && action !== "dismiss") throw new CmdError("action is accept, dismiss or status");
  const text = optStr(p, "text");
  const was = st.dialog;
  await send(ctx.tabId, "Page.handleJavaScriptDialog", { accept: action === "accept", ...(text === undefined ? {} : { promptText: text }) });
  await send(ctx.tabId, "Page.setInterceptFileChooserDialog", { enabled: false });
  st.closed();
  return { answered: was, action };
});
