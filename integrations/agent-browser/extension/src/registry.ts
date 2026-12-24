// The commands the native host may send, by name. Each module adds its own.

import { CmdError, optInt, type Rec } from "./protocol.js";

export interface Ctx {
  /** The tab a tab-scoped command works on, chosen before it runs. */
  readonly tabId: number;
  /** Says the command typed into a password field, so the log keeps the text out. */
  secret(): void;
}

/** A command: its result, or a promise of it. */
export type Run = (p: Rec, ctx: Ctx) => unknown;

export interface CmdDef {
  readonly tabScoped: boolean;
  readonly run: Run;
}

const commands = new Map<string, CmdDef>();

export function def(name: string, tabScoped: boolean, run: Run): void {
  commands.set(name, { tabScoped, run });
}

export function lookup(name: string): CmdDef {
  const c = commands.get(name);
  if (c === undefined) throw new CmdError(`unknown command: ${name}`);
  return c;
}

export function names(): string[] {
  return [...commands.keys()].sort();
}

export function tabParam(p: Rec): number | undefined {
  return optInt(p, "tab", 0, Number.MAX_SAFE_INTEGER);
}

export async function sleep(ms: number): Promise<void> {
  await new Promise<void>((resolve) => setTimeout(resolve, ms));
}
