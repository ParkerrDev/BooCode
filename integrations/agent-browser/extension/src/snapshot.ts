// The accessibility tree CDP gives (Accessibility.getFullAXTree) as an
// indented outline an agent can read, with a ref on each element. A ref is
// "e" and the DOM node's backend id, which stays the same for as long as the
// node lives, so a ref from one snapshot still works after the page changes
// around it. Pure.

import { isRec, type Rec } from "./protocol.js";

export interface SnapshotOptions {
  readonly interactiveOnly: boolean;
  readonly maxNodes: number;
  readonly maxChars: number;
  /** Outline only below the element with this backend id. */
  readonly root?: number;
}

export interface Snapshot {
  readonly text: string;
  readonly elements: number;
  readonly truncated: boolean;
}

interface AXNode {
  readonly id: string;
  readonly ignored: boolean;
  readonly role: string;
  readonly name: string;
  readonly value: string;
  readonly props: readonly string[];
  readonly children: readonly string[];
  readonly backend?: number;
  readonly parent?: string;
}

const INTERACTIVE = new Set([
  "button", "link", "textbox", "searchbox", "combobox", "checkbox", "radio", "switch",
  "slider", "spinbutton", "menuitem", "menuitemcheckbox", "menuitemradio", "tab", "option",
  "listbox", "treeitem", "textfield", "TextField", "PopUpButton", "ComboBoxGrouping",
]);
const QUIET = new Set(["generic", "none", "presentation", "LineBreak", "RootWebArea", "WebArea", "paragraph", "group", "Section"]);
const SKIP = new Set(["InlineTextBox", "ListMarker"]);
const PROPS = new Set(["checked", "disabled", "expanded", "selected", "focused", "required", "pressed", "level", "readonly", "invalid", "modal", "multiselectable", "url"]);

function axText(v: unknown): string {
  if (!isRec(v)) return "";
  const inner = v["value"];
  if (typeof inner === "string") return inner;
  if (typeof inner === "number" || typeof inner === "boolean") return String(inner);
  return "";
}

function props(list: unknown): string[] {
  if (!Array.isArray(list)) return [];
  const out: string[] = [];
  for (const p of list) {
    if (!isRec(p)) continue;
    const name = p["name"];
    if (typeof name !== "string" || !PROPS.has(name)) continue;
    const val = axText(p["value"]);
    if (val === "false" || val === "") continue;
    out.push(val === "true" ? name : `${name}=${JSON.stringify(val.slice(0, 200))}`);
  }
  return out;
}

function toNode(n: Rec): AXNode | undefined {
  const id = n["nodeId"];
  if (typeof id !== "string") return undefined;
  const kids = Array.isArray(n["childIds"]) ? n["childIds"].filter((c): c is string => typeof c === "string") : [];
  const backend = n["backendDOMNodeId"];
  const parent = n["parentId"];
  return {
    id,
    ignored: n["ignored"] === true,
    role: axText(n["role"]),
    name: axText(n["name"]).trim(),
    value: axText(n["value"]),
    props: props(n["properties"]),
    children: kids,
    ...(typeof backend === "number" ? { backend } : {}),
    ...(typeof parent === "string" ? { parent } : {}),
  };
}

function index(raw: readonly unknown[], rootBackend?: number): { byId: Map<string, AXNode>; root?: AXNode } {
  const byId = new Map<string, AXNode>();
  let root: AXNode | undefined;
  for (const r of raw) {
    if (!isRec(r)) continue;
    const n = toNode(r);
    if (n === undefined) continue;
    byId.set(n.id, n);
    if (rootBackend === undefined ? root === undefined && n.parent === undefined : n.backend === rootBackend) root = n;
  }
  return root === undefined ? { byId } : { byId, root };
}

function shown(n: AXNode, parentName: string, opts: SnapshotOptions): boolean {
  if (n.ignored) return false;
  if (opts.interactiveOnly) return INTERACTIVE.has(n.role);
  if (n.role === "StaticText") return n.name.length > 0 && !parentName.includes(n.name);
  if (QUIET.has(n.role)) return n.name.length > 0 && n.role !== "RootWebArea";
  return true;
}

export function line(n: AXNode, depth: number): string {
  const role = n.role === "StaticText" ? "text" : n.role;
  let s = `${"  ".repeat(Math.min(depth, 40))}- ${role}`;
  if (n.name.length > 0) s += ` ${JSON.stringify(n.name.slice(0, 200))}`;
  if (n.backend !== undefined && n.role !== "StaticText") s += ` [ref=e${n.backend}]`;
  if (n.value.length > 0 && n.value !== n.name) s += ` value=${JSON.stringify(n.value.slice(0, 200))}`;
  for (const p of n.props) s += ` ${p}`;
  return s;
}

interface Frame {
  readonly id: string;
  readonly depth: number;
  readonly parentName: string;
}

/** Walks the tree depth first with an explicit stack and a hard node bound. */
class Walker {
  readonly lines: string[] = [];
  truncated = false;
  private chars = 0;
  private readonly seen = new Set<string>();
  private readonly stack: Frame[];

  constructor(
    private readonly byId: ReadonlyMap<string, AXNode>,
    root: AXNode,
    private readonly opts: SnapshotOptions,
  ) {
    this.stack = [{ id: root.id, depth: 0, parentName: "" }];
  }

  run(): void {
    const limit = Math.min(this.byId.size * 2 + 1, 200_000);
    for (let step = 0; step < limit && this.stack.length > 0 && !this.truncated; step += 1) {
      const f = this.stack.pop();
      if (f !== undefined) this.visit(f);
    }
  }

  private visit(f: Frame): void {
    const n = this.byId.get(f.id);
    if (n === undefined || this.seen.has(n.id) || SKIP.has(n.role)) return;
    this.seen.add(n.id);
    const show = shown(n, f.parentName, this.opts);
    if (show && !this.emit(n, f.depth)) return;
    const depth = show ? f.depth + 1 : f.depth;
    const parentName = n.name.length > 0 ? n.name : f.parentName;
    for (let i = n.children.length - 1; i >= 0; i -= 1) {
      const c = n.children[i];
      if (c !== undefined) this.stack.push({ id: c, depth, parentName });
    }
  }

  private emit(n: AXNode, depth: number): boolean {
    if (this.lines.length >= this.opts.maxNodes || this.chars > this.opts.maxChars) {
      this.truncated = true;
      return false;
    }
    const l = line(n, depth);
    this.lines.push(l);
    this.chars += l.length + 1;
    return true;
  }
}

/** The outline of the tree, or of the part below opts.root. */
export function formatTree(raw: readonly unknown[], opts: SnapshotOptions): Snapshot {
  const { byId, root } = index(raw, opts.root);
  if (root === undefined) {
    const text = opts.root === undefined ? "(empty page)" : "(that element is not in the accessibility tree)";
    return { text, elements: 0, truncated: false };
  }
  const w = new Walker(byId, root, opts);
  w.run();
  const lines = [...w.lines];
  if (w.truncated) lines.push(`[cut at ${lines.length} lines: ask for a smaller part with selector, or interactive=true]`);
  return { text: lines.join("\n"), elements: w.lines.length, truncated: w.truncated };
}
