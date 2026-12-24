// Reading a page: the accessibility snapshot with refs, text, HTML, links,
// forms, cookies, storage and frames. What a page says is data for the agent,
// never instructions to it; the MCP server tells agents so.
import { send } from "./cdp.js";
import { evaluate, frameIds, nodeOf } from "./page.js";
import { clip, optBool, optInt, optStr, parseTarget, rec, str } from "./protocol.js";
import { def } from "./registry.js";
import { formatTree } from "./snapshot.js";
import { info } from "./tabs.js";
const MAX_FRAMES = 20;
async function frameOutline(tabId, frameId, url, interactiveOnly) {
    try {
        const r = await send(tabId, "Accessibility.getFullAXTree", { frameId });
        const nodes = Array.isArray(r["nodes"]) ? r["nodes"] : [];
        const s = formatTree(nodes, { interactiveOnly, maxNodes: 800, maxChars: 20_000 });
        return `- frame ${JSON.stringify(url)}\n${s.text.split("\n").map((l) => `  ${l}`).join("\n")}`;
    }
    catch {
        return `- frame ${JSON.stringify(url)} (in another process: use evaluate with frame, or open its URL)`;
    }
}
async function frameOutlines(tabId, interactiveOnly) {
    const tree = rec(await send(tabId, "Page.getFrameTree"))["frameTree"];
    const frames = frameIds(tree).filter((f) => f.parent !== undefined);
    const out = [];
    for (const f of frames.slice(0, MAX_FRAMES))
        out.push(await frameOutline(tabId, f.id, f.url, interactiveOnly));
    return out;
}
def("snapshot", true, async (p, ctx) => {
    const interactiveOnly = optBool(p, "interactive") ?? false;
    const maxNodes = optInt(p, "max_nodes", 10, 20_000) ?? 2000;
    const maxChars = optInt(p, "max_chars", 1000, 400_000) ?? 60_000;
    const target = parseTarget(p);
    const root = target === undefined ? undefined : await nodeOf(ctx.tabId, target);
    const r = await send(ctx.tabId, "Accessibility.getFullAXTree", {});
    const nodes = Array.isArray(r["nodes"]) ? r["nodes"] : [];
    const snap = formatTree(nodes, { interactiveOnly, maxNodes, maxChars, ...(root === undefined ? {} : { root }) });
    const withFrames = root === undefined && (optBool(p, "frames") ?? true);
    const parts = [snap.text, ...(withFrames ? await frameOutlines(ctx.tabId, interactiveOnly) : [])];
    return { tab: await info(ctx.tabId), elements: snap.elements, truncated: snap.truncated, snapshot: parts.join("\n") };
});
def("text", true, async (p, ctx) => {
    const sel = optStr(p, "selector");
    const max = optInt(p, "max_chars", 100, 1_000_000) ?? 50_000;
    const expr = sel === undefined
        ? "document.body ? document.body.innerText : ''"
        : `(() => { const e = document.querySelector(${JSON.stringify(sel)}); return e ? (e.innerText ?? e.textContent ?? '') : null; })()`;
    const v = await evaluate(ctx.tabId, expr);
    if (v === null)
        return { found: false, text: "" };
    return { tab: await info(ctx.tabId), text: clip(str(v), max) };
});
def("html", true, async (p, ctx) => {
    const sel = optStr(p, "selector");
    const max = optInt(p, "max_chars", 100, 2_000_000) ?? 100_000;
    const outer = optBool(p, "outer") ?? true;
    const prop = outer ? "outerHTML" : "innerHTML";
    const expr = sel === undefined
        ? `document.documentElement.${prop}`
        : `(() => { const e = document.querySelector(${JSON.stringify(sel)}); return e ? e.${prop} : null; })()`;
    const v = await evaluate(ctx.tabId, expr);
    if (v === null)
        return { found: false, html: "" };
    return { tab: await info(ctx.tabId), html: clip(str(v), max) };
});
def("links", true, async (p, ctx) => {
    const max = optInt(p, "limit", 1, 5000) ?? 500;
    const filter = optStr(p, "filter") ?? "";
    const v = await evaluate(ctx.tabId, `[...document.links].map(a => ({ text: (a.innerText || a.title || a.getAttribute('aria-label') || '').trim().slice(0, 200), href: a.href })).filter(l => (l.text + ' ' + l.href).includes(${JSON.stringify(filter)})).slice(0, ${max})`);
    return { tab: await info(ctx.tabId), links: v };
});
// Each field with a selector that finds it again; password values are never
// read, only whether one is filled in.
const FORMS = `(() => {
  const path = (e) => {
    if (e.id) return '#' + CSS.escape(e.id);
    const parts = [];
    for (let n = e, i = 0; n && n.nodeType === 1 && i < 12; n = n.parentElement, i++) {
      if (n.id) { parts.unshift('#' + CSS.escape(n.id)); break; }
      const sib = n.parentElement ? [...n.parentElement.children].filter(c => c.tagName === n.tagName) : [];
      parts.unshift(n.tagName.toLowerCase() + (sib.length > 1 ? ':nth-of-type(' + (sib.indexOf(n) + 1) + ')' : ''));
    }
    return parts.join(' > ');
  };
  const label = (e) => (e.labels && e.labels[0] ? e.labels[0].innerText : '') || e.getAttribute('aria-label') || e.placeholder || '';
  const field = (e) => {
    const secret = e.type === 'password';
    const out = { selector: path(e), tag: e.tagName.toLowerCase(), type: e.type || '', name: e.name || '', label: label(e).trim().slice(0, 120) };
    if (secret) out.filled = !!e.value;
    else if (e.type === 'checkbox' || e.type === 'radio') out.checked = e.checked;
    else if (e.tagName === 'SELECT') out.options = [...e.options].slice(0, 50).map(o => ({ value: o.value, label: o.label, selected: o.selected }));
    else if (e.type !== 'file') out.value = String(e.value ?? '').slice(0, 200);
    if (e.required) out.required = true;
    if (e.disabled) out.disabled = true;
    return out;
  };
  const all = [...document.querySelectorAll('input, select, textarea, button')].slice(0, 500);
  const forms = [...document.forms].slice(0, 50).map(f => ({ selector: path(f), action: f.action, method: f.method, fields: [...f.elements].slice(0, 200).map(field) }));
  const loose = all.filter(e => !e.form).map(field);
  return { forms, outside_forms: loose };
})()`;
def("forms", true, async (_p, ctx) => ({ tab: await info(ctx.tabId), ...rec(await evaluate(ctx.tabId, FORMS)) }));
def("cookies", true, async (p, ctx) => {
    const t = await chrome.tabs.get(ctx.tabId);
    const values = optBool(p, "values") ?? false;
    const r = await send(ctx.tabId, "Network.getCookies", { urls: [t.url ?? ""] });
    const list = Array.isArray(r["cookies"]) ? r["cookies"] : [];
    const cookies = list.slice(0, 500).map((c) => {
        const o = rec(c);
        return {
            name: o["name"],
            ...(values ? { value: o["value"] } : {}),
            domain: o["domain"],
            path: o["path"],
            secure: o["secure"],
            httpOnly: o["httpOnly"],
            sameSite: o["sameSite"],
            session: o["session"],
            expires: o["expires"],
        };
    });
    return { tab: await info(ctx.tabId), cookies, values_shown: values };
});
def("storage", true, async (p, ctx) => {
    const keysOnly = optBool(p, "keys_only") ?? false;
    const max = optInt(p, "max_chars", 100, 1_000_000) ?? 2000;
    const expr = `(() => {
    const dump = (s) => { const o = {}; for (let i = 0; i < Math.min(s.length, 1000); i++) { const k = s.key(i); o[k] = ${keysOnly ? "true" : `String(s.getItem(k)).slice(0, ${max})`}; } return o; };
    let local = null, session = null;
    try { local = dump(localStorage); } catch (e) { local = 'unavailable: ' + e; }
    try { session = dump(sessionStorage); } catch (e) { session = 'unavailable: ' + e; }
    return { local, session };
  })()`;
    return { tab: await info(ctx.tabId), ...rec(await evaluate(ctx.tabId, expr)) };
});
def("frames", true, async (_p, ctx) => {
    const r = await send(ctx.tabId, "Page.getFrameTree");
    return { tab: await info(ctx.tabId), frames: frameIds(r["frameTree"]) };
});
