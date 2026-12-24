// What goes between the extension and its native host, and the small checks
// every command makes on the parameters it is given. Pure: nothing here
// touches the chrome API, so the tests run it under node.

export type Rec = Readonly<Record<string, unknown>>;

/** A failure a command reports to the agent, as opposed to a bug. */
export class CmdError extends Error {
  override readonly name = "CmdError";
}

export function isRec(v: unknown): v is Rec {
  return typeof v === "object" && v !== null && !Array.isArray(v);
}

export function rec(v: unknown): Rec {
  return isRec(v) ? v : {};
}

export function optStr(p: Rec, key: string): string | undefined {
  const v = p[key];
  if (v === undefined || v === null) return undefined;
  if (typeof v !== "string") throw new CmdError(`${key} must be a string`);
  return v;
}

export function reqStr(p: Rec, key: string): string {
  const v = optStr(p, key);
  if (v === undefined) throw new CmdError(`${key} is required`);
  return v;
}

export function optNum(p: Rec, key: string): number | undefined {
  const v = p[key];
  if (v === undefined || v === null) return undefined;
  if (typeof v !== "number" || !Number.isFinite(v)) throw new CmdError(`${key} must be a number`);
  return v;
}

export function optInt(p: Rec, key: string, min: number, max: number): number | undefined {
  const v = optNum(p, key);
  if (v === undefined) return undefined;
  if (!Number.isInteger(v) || v < min || v > max) {
    throw new CmdError(`${key} must be a whole number from ${min} to ${max}`);
  }
  return v;
}

export function optBool(p: Rec, key: string): boolean | undefined {
  const v = p[key];
  if (v === undefined || v === null) return undefined;
  if (typeof v !== "boolean") throw new CmdError(`${key} must be true or false`);
  return v;
}

export function optStrList(p: Rec, key: string, max: number): string[] | undefined {
  const v = p[key];
  if (v === undefined || v === null) return undefined;
  if (!Array.isArray(v) || v.length > max) throw new CmdError(`${key} must be a list of at most ${max}`);
  const out: string[] = [];
  for (const item of v) {
    if (typeof item !== "string") throw new CmdError(`${key} must hold strings`);
    out.push(item);
  }
  return out;
}

/** A value from the browser as text: strings as they are, numbers and booleans spelled out. */
export function str(v: unknown, fallback = ""): string {
  if (typeof v === "string") return v;
  if (typeof v === "number" || typeof v === "boolean") return String(v);
  return fallback;
}

/** Cuts text to at most max characters, saying so when it did. */
export function clip(text: string, max: number): string {
  if (text.length <= max) return text;
  return `${text.slice(0, max)}\n[cut: ${text.length - max} more characters]`;
}

/** A ref is "e" and the node's backend id, as the snapshot prints it. */
export function parseRef(ref: string): number {
  const m = /^e(\d{1,12})$/.exec(ref.trim());
  const digits = m?.[1];
  if (digits === undefined) throw new CmdError(`not a ref from a snapshot: ${ref}`);
  const id = Number(digits);
  if (!Number.isSafeInteger(id) || id <= 0) throw new CmdError(`not a ref from a snapshot: ${ref}`);
  return id;
}

/** Where an action lands: a ref, a CSS selector, or a point in CSS pixels. */
export type Target =
  | { readonly kind: "ref"; readonly backendNodeId: number }
  | { readonly kind: "selector"; readonly selector: string }
  | { readonly kind: "point"; readonly x: number; readonly y: number };

export function parseTarget(p: Rec): Target | undefined {
  const ref = optStr(p, "ref");
  const selector = optStr(p, "selector");
  const x = optNum(p, "x");
  const y = optNum(p, "y");
  const given = [ref !== undefined, selector !== undefined, x !== undefined || y !== undefined];
  if (given.filter(Boolean).length > 1) throw new CmdError("give one of ref, selector, or x and y");
  if (ref !== undefined) return { kind: "ref", backendNodeId: parseRef(ref) };
  if (selector !== undefined) return { kind: "selector", selector };
  if (x !== undefined || y !== undefined) {
    if (x === undefined || y === undefined) throw new CmdError("x and y go together");
    return { kind: "point", x, y };
  }
  return undefined;
}

export function needTarget(p: Rec): Target {
  const t = parseTarget(p);
  if (t === undefined) throw new CmdError("say where: ref, selector, or x and y");
  return t;
}

/** Matches a URL: /regex/, a glob with *, or else a plain substring. */
export function urlMatches(url: string, pattern: string): boolean {
  if (pattern.length >= 2 && pattern.startsWith("/") && pattern.endsWith("/")) {
    let re: RegExp;
    try {
      re = new RegExp(pattern.slice(1, -1));
    } catch {
      throw new CmdError(`not a regular expression: ${pattern}`);
    }
    return re.test(url);
  }
  if (pattern.includes("*")) {
    const body = pattern.split("*").map(escapeRe).join(".*");
    return new RegExp(`^${body}$`).test(url);
  }
  return url.includes(pattern);
}

function escapeRe(s: string): string {
  return s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

/** The longest side of a screenshot, and the scale that brings it there. */
export function fitScale(width: number, height: number, dpr: number, maxSide: number): number {
  const side = Math.max(width, height) * Math.max(dpr, 0.1);
  if (side <= 0 || side <= maxSide) return 1;
  return maxSide / side;
}
