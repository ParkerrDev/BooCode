// Key names to the fields CDP's Input.dispatchKeyEvent wants. Pure.
//
// A combination is names joined by "+": "Control+Shift+K", "Alt+ArrowLeft",
// "Enter". A sequence is combinations separated by spaces: "Control+a Delete".

import { CmdError } from "./protocol.js";

export const MOD_ALT = 1;
export const MOD_CTRL = 2;
export const MOD_META = 4;
export const MOD_SHIFT = 8;

export interface KeyDef {
  readonly key: string;
  readonly code: string;
  readonly keyCode: number;
  readonly text?: string;
}

export interface Combo {
  readonly modifiers: number;
  readonly mods: readonly KeyDef[];
  readonly main: KeyDef;
}

const NAMED: Readonly<Record<string, KeyDef>> = {
  Enter: { key: "Enter", code: "Enter", keyCode: 13, text: "\r" },
  Tab: { key: "Tab", code: "Tab", keyCode: 9 },
  Backspace: { key: "Backspace", code: "Backspace", keyCode: 8 },
  Delete: { key: "Delete", code: "Delete", keyCode: 46 },
  Escape: { key: "Escape", code: "Escape", keyCode: 27 },
  Space: { key: " ", code: "Space", keyCode: 32, text: " " },
  ArrowUp: { key: "ArrowUp", code: "ArrowUp", keyCode: 38 },
  ArrowDown: { key: "ArrowDown", code: "ArrowDown", keyCode: 40 },
  ArrowLeft: { key: "ArrowLeft", code: "ArrowLeft", keyCode: 37 },
  ArrowRight: { key: "ArrowRight", code: "ArrowRight", keyCode: 39 },
  Home: { key: "Home", code: "Home", keyCode: 36 },
  End: { key: "End", code: "End", keyCode: 35 },
  PageUp: { key: "PageUp", code: "PageUp", keyCode: 33 },
  PageDown: { key: "PageDown", code: "PageDown", keyCode: 34 },
  Insert: { key: "Insert", code: "Insert", keyCode: 45 },
  Shift: { key: "Shift", code: "ShiftLeft", keyCode: 16 },
  Control: { key: "Control", code: "ControlLeft", keyCode: 17 },
  Alt: { key: "Alt", code: "AltLeft", keyCode: 18 },
  Meta: { key: "Meta", code: "MetaLeft", keyCode: 91 },
  ContextMenu: { key: "ContextMenu", code: "ContextMenu", keyCode: 93 },
};

const ALIASES: Readonly<Record<string, string>> = {
  ctrl: "Control", control: "Control", cmd: "Meta", command: "Meta", super: "Meta",
  meta: "Meta", win: "Meta", option: "Alt", alt: "Alt", shift: "Shift",
  esc: "Escape", escape: "Escape", return: "Enter", enter: "Enter", del: "Delete",
  delete: "Delete", up: "ArrowUp", down: "ArrowDown", left: "ArrowLeft",
  right: "ArrowRight", space: "Space", tab: "Tab", backspace: "Backspace",
  home: "Home", end: "End", pageup: "PageUp", pagedown: "PageDown", insert: "Insert",
  arrowup: "ArrowUp", arrowdown: "ArrowDown", arrowleft: "ArrowLeft", arrowright: "ArrowRight",
};

const PUNCT: Readonly<Record<string, readonly [string, number]>> = {
  "-": ["Minus", 189], "=": ["Equal", 187], "[": ["BracketLeft", 219],
  "]": ["BracketRight", 221], "\\": ["Backslash", 220], ";": ["Semicolon", 186],
  "'": ["Quote", 222], ",": ["Comma", 188], ".": ["Period", 190], "/": ["Slash", 191],
  "`": ["Backquote", 192],
};

const MOD_BITS: Readonly<Record<string, number>> = {
  Alt: MOD_ALT, Control: MOD_CTRL, Meta: MOD_META, Shift: MOD_SHIFT,
};

function fKey(name: string): KeyDef | undefined {
  const m = /^F(\d{1,2})$/.exec(name);
  const n = Number(m?.[1] ?? "0");
  if (n < 1 || n > 12) return undefined;
  return { key: name, code: name, keyCode: 111 + n };
}

/** One printable character as a key: letters, digits, punctuation, else bare. */
export function charKey(ch: string): KeyDef {
  if (/^[a-zA-Z]$/.test(ch)) {
    const up = ch.toUpperCase();
    return { key: ch, code: `Key${up}`, keyCode: up.charCodeAt(0), text: ch };
  }
  if (/^[0-9]$/.test(ch)) return { key: ch, code: `Digit${ch}`, keyCode: ch.charCodeAt(0), text: ch };
  if (ch === " ") return { key: " ", code: "Space", keyCode: 32, text: " " };
  if (ch === "\n" || ch === "\r") return { key: "Enter", code: "Enter", keyCode: 13, text: "\r" };
  if (ch === "\t") return { key: "Tab", code: "Tab", keyCode: 9 };
  const p = PUNCT[ch];
  if (p !== undefined) return { key: ch, code: p[0], keyCode: p[1], text: ch };
  return { key: ch, code: "", keyCode: 0, text: ch };
}

export function keyDef(name: string): KeyDef {
  if (name.length === 0) throw new CmdError("empty key name");
  const alias = ALIASES[name.toLowerCase()];
  const named = NAMED[alias ?? name];
  if (named !== undefined) return named;
  const f = fKey(name.toUpperCase());
  if (f !== undefined) return f;
  if (Array.from(name).length === 1) return charKey(name);
  throw new CmdError(`unknown key: ${name}`);
}

export function parseCombo(spec: string): Combo {
  const parts = spec === "+" ? ["+"] : spec.split("+").filter((s) => s.length > 0);
  if (parts.length === 0 || parts.length > 5) throw new CmdError(`not a key combination: ${spec}`);
  const defs = parts.map(keyDef);
  const main = defs[defs.length - 1];
  if (main === undefined) throw new CmdError(`not a key combination: ${spec}`);
  const mods = defs.slice(0, -1);
  let modifiers = 0;
  for (const m of mods) {
    const bit = MOD_BITS[m.key];
    if (bit === undefined) throw new CmdError(`${m.key} is not a modifier, in ${spec}`);
    modifiers |= bit;
  }
  return { modifiers, mods, main };
}

export function parseSequence(spec: string): Combo[] {
  const words = spec.trim().split(/\s+/).filter((s) => s.length > 0);
  if (words.length === 0) throw new CmdError("no keys given");
  if (words.length > 50) throw new CmdError("at most 50 key combinations at once");
  return words.map(parseCombo);
}

export interface KeyEvent {
  readonly type: "keyDown" | "rawKeyDown" | "keyUp";
  readonly key: string;
  readonly code: string;
  readonly windowsVirtualKeyCode: number;
  readonly modifiers: number;
  readonly text?: string;
}

function ev(type: KeyEvent["type"], k: KeyDef, modifiers: number, text?: string): KeyEvent {
  const base = { type, key: k.key, code: k.code, windowsVirtualKeyCode: k.keyCode, modifiers };
  return text === undefined ? base : { ...base, text };
}

/** The key events for one combination: modifiers down, key, then all up. */
export function comboEvents(c: Combo): KeyEvent[] {
  const out: KeyEvent[] = [];
  let held = 0;
  for (const m of c.mods) {
    held |= MOD_BITS[m.key] ?? 0;
    out.push(ev("rawKeyDown", m, held));
  }
  // Text only when no command modifier is held: Ctrl+A selects, it does not type.
  const typing = (c.modifiers & (MOD_CTRL | MOD_ALT | MOD_META)) === 0;
  const text = typing ? shifted(c.main, c.modifiers) : undefined;
  out.push(text === undefined ? ev("rawKeyDown", c.main, c.modifiers) : ev("keyDown", c.main, c.modifiers, text));
  out.push(ev("keyUp", c.main, c.modifiers));
  for (const m of [...c.mods].reverse()) {
    held &= ~(MOD_BITS[m.key] ?? 0);
    out.push(ev("keyUp", m, held));
  }
  return out;
}

function shifted(k: KeyDef, modifiers: number): string | undefined {
  if (k.text === undefined) return undefined;
  if ((modifiers & MOD_SHIFT) !== 0 && /^[a-z]$/.test(k.text)) return k.text.toUpperCase();
  return k.text;
}

/** The key events that type one character. */
export function charEvents(ch: string): KeyEvent[] {
  const k = charKey(ch);
  const mods = /^[A-Z]$/.test(ch) ? MOD_SHIFT : 0;
  if (k.text === undefined) return [ev("rawKeyDown", k, mods), ev("keyUp", k, mods)];
  return [ev("keyDown", k, mods, k.text), ev("keyUp", k, mods)];
}
