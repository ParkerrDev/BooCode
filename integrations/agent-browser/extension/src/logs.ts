// The console and network logs kept for each tab the agent has attached to.
// Both are bounded: the oldest entries go first. Every entry has a sequence
// number, and an agent asks for what came after the number it last saw (its
// mark). Pure: fed by the CDP events, read by the commands.

import { isRec } from "./protocol.js";

export interface ConsoleEntry {
  readonly seq: number;
  readonly time: number;
  readonly level: string;
  readonly source: string;
  readonly text: string;
  readonly url?: string;
  readonly line?: number;
}

export class ConsoleLog {
  private readonly items: ConsoleEntry[] = [];
  private nextSeq = 1;

  constructor(private readonly cap: number) {}

  push(entry: Omit<ConsoleEntry, "seq">): void {
    this.items.push({ ...entry, seq: this.nextSeq });
    this.nextSeq += 1;
    if (this.items.length > this.cap) this.items.splice(0, this.items.length - this.cap);
  }

  /** The newest sequence number handed out so far: a mark. */
  mark(): number {
    return this.nextSeq - 1;
  }

  since(seq: number, limit: number, level?: string): ConsoleEntry[] {
    const out: ConsoleEntry[] = [];
    for (const e of this.items) {
      if (out.length >= limit) break;
      if (e.seq <= seq) continue;
      if (level !== undefined && e.level !== level) continue;
      out.push(e);
    }
    return out;
  }
}

export interface NetEntry {
  seq: number;
  readonly requestId: string;
  url: string;
  method: string;
  type: string;
  status?: number;
  statusText?: string;
  mimeType?: string;
  readonly start: number;
  duration?: number;
  size?: number;
  fromCache?: boolean;
  failed?: string;
  done: boolean;
  requestHeaders?: Record<string, string>;
  responseHeaders?: Record<string, string>;
}

export interface NetQuery {
  readonly since: number;
  readonly limit: number;
  readonly filter?: string;
  readonly failedOnly?: boolean;
}

/** Network requests by id, oldest dropped first, with an in-flight count. */
export class NetLog {
  private readonly byId = new Map<string, NetEntry>();
  private nextSeq = 1;

  constructor(private readonly cap: number) {}

  started(e: Omit<NetEntry, "seq" | "done">): void {
    // A redirect reuses the request id: the old hop is closed and a new
    // entry, with a new number, starts.
    const old = this.byId.get(e.requestId);
    if (old !== undefined) this.byId.delete(e.requestId);
    this.byId.set(e.requestId, { ...e, seq: this.nextSeq, done: false });
    this.nextSeq += 1;
    if (this.byId.size > this.cap) {
      const first = this.byId.keys().next();
      if (first.done !== true) this.byId.delete(first.value);
    }
  }

  get(id: string): NetEntry | undefined {
    return this.byId.get(id);
  }

  finished(id: string, time: number, size: number | undefined, failed: string | undefined): void {
    const e = this.byId.get(id);
    if (e === undefined) return;
    e.done = true;
    e.duration = Math.max(0, Math.round(time - e.start));
    if (size !== undefined) e.size = size;
    if (failed !== undefined) e.failed = failed;
  }

  mark(): number {
    return this.nextSeq - 1;
  }

  inFlight(): number {
    let n = 0;
    for (const e of this.byId.values()) if (!e.done) n += 1;
    return n;
  }

  query(q: NetQuery): NetEntry[] {
    const out: NetEntry[] = [];
    for (const e of this.byId.values()) {
      if (out.length >= q.limit) break;
      if (e.seq <= q.since) continue;
      if (q.filter !== undefined && !e.url.includes(q.filter)) continue;
      if (q.failedOnly === true && e.failed === undefined && (e.status ?? 0) < 400) continue;
      out.push(e);
    }
    return out;
  }
}

/** One console argument as text, from a CDP RemoteObject. */
export function remoteText(arg: unknown): string {
  if (!isRec(arg)) return String(arg);
  const o = arg;
  const value = o["value"];
  if (typeof value === "string") return value;
  if (value !== undefined) return JSON.stringify(value);
  const un = o["unserializableValue"];
  if (typeof un === "string") return un;
  const desc = o["description"];
  if (typeof desc === "string") return desc;
  const type = o["type"];
  return typeof type === "string" ? type : "?";
}

/** Headers as a plain string map, values cut to keep the log small. */
export function headerMap(h: unknown, maxValue: number): Record<string, string> {
  const out: Record<string, string> = {};
  if (typeof h !== "object" || h === null) return out;
  let n = 0;
  for (const [k, v] of Object.entries(h)) {
    if (n >= 200) break;
    n += 1;
    out[k] = typeof v === "string" ? v.slice(0, maxValue) : String(v);
  }
  return out;
}
