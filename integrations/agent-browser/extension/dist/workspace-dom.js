export function outline(p) {
    const world = window;
    const refs = new Map();
    function rootNode() {
        if (typeof p["ref"] === "string")
            return world.agentRefs?.get(p["ref"]);
        return typeof p["selector"] === "string" ? document.querySelector(p["selector"]) : document.body;
    }
    const root = rootNode();
    if (!root?.isConnected)
        return { error: "Snapshot root missing" };
    const items = "a,button,input,textarea,select,summary,[role],[contenteditable],[tabindex]";
    const selector = p["interactive"] ? items : items + ",h1,h2,h3,h4,h5,h6,p,li,td,th,article,img,label";
    const lines = [];
    let size = 0;
    let i = Math.floor(Math.random() * 1e11);
    const max = Math.min(Number(p["max_nodes"] ?? 2000), 20000);
    const chars = Math.min(Number(p["max_chars"] ?? 60000), 400000);
    function describe(el) {
        const role = el.getAttribute("role") ?? el.tagName.toLowerCase();
        const name = el.getAttribute("aria-label") ??
            el.getAttribute("alt") ??
            el.getAttribute("placeholder") ??
            (el instanceof HTMLElement ? el.innerText : el.textContent);
        const ref = "e" + String(++i);
        refs.set(ref, el);
        return role + " " + JSON.stringify(name.trim().slice(0, 240)) + " [ref=" + ref + "]";
    }
    function visible(node) {
        return !!node && node.checkVisibility() && !node.closest("[aria-hidden=true]");
    }
    function collect(nodes) {
        let truncated = false;
        for (let n = 0; n < nodes.length; n++) {
            if (n >= 50000 || size >= chars || lines.length >= max) {
                truncated = true;
                break;
            }
            const node = nodes[n];
            if (!visible(node))
                continue;
            const line = describe(node);
            lines.push(line);
            size += line.length + 1;
        }
        return truncated;
    }
    const truncated = collect(root.querySelectorAll(selector));
    world.agentRefs = refs;
    return { snapshot: lines.join("\n"), elements: lines.length, truncated };
}
export function interact(cmd, p) {
    const str = (x) => (typeof x === "string" ? x : "");
    const num = (x, d) => (typeof x === "number" ? x : d);
    function condition(node) {
        const visible = node?.checkVisibility({ visibilityProperty: true }) ?? false;
        const state = str(p["state"]) || "visible";
        const match = { visible, hidden: !visible, attached: !!node, detached: !node };
        return { met: match[state] && document.body.innerText.includes(str(p["text"])) };
    }
    function read() {
        const node = p["selector"] ? document.querySelector(str(p["selector"])) : document.body;
        if (cmd === "wait_for")
            return condition(node);
        if (!node)
            return { found: false };
        const max = Math.min(num(p["max_chars"], 50000), 1000000);
        if (cmd === "html")
            return { html: (p["outer"] === false ? node.innerHTML : node.outerHTML).slice(0, max) };
        return { text: (node instanceof HTMLElement ? node.innerText : node.textContent).slice(0, max) };
    }
    function links() {
        const list = Array.from(document.links).map((a) => ({ href: a.href, text: a.textContent.trim().slice(0, 200) }));
        return { links: list.filter((a) => (a.href + a.text).includes(str(p["filter"]))).slice(0, num(p["limit"], 500)) };
    }
    function forms() {
        const fields = Array.from(document.querySelectorAll("input,select,textarea,button")).slice(0, 500);
        const field = (e) => ({
            selector: e.id ? "#" + CSS.escape(e.id) : path(e),
            name: e.getAttribute("name"),
            type: e.getAttribute("type"),
            label: e.getAttribute("aria-label") ?? e.getAttribute("placeholder") ?? "",
            tag: e.tagName.toLowerCase(),
        });
        return {
            forms: Array.from(document.forms)
                .slice(0, 50)
                .map((f) => ({
                selector: path(f),
                action: f.action,
                method: f.method,
                fields: fields.filter((e) => e.closest("form") === f).map(field),
            })),
            outside_forms: fields.filter((e) => !e.closest("form")).map(field),
        };
    }
    function path(e) {
        const parts = [];
        let node = e;
        for (let i = 0; i < 40; i++) {
            const parent = node.parentElement;
            if (!parent)
                break;
            parts.unshift(node.tagName.toLowerCase() + ":nth-child(" + String(Array.from(parent.children).indexOf(node) + 1) + ")");
            node = parent;
        }
        return parts.join(">");
    }
    const handlers = { text: read, html: read, wait_for: read, links, forms };
    if (Object.hasOwn(handlers, cmd))
        return handlers[cmd]?.() ?? {};
    return { error: "Unsupported read" };
}
export function perform(cmd, p) {
    const value = (v) => (typeof v === "string" ? v : "");
    function resolve() {
        if (p["ref"])
            return window.agentRefs?.get(value(p["ref"])) ?? null;
        if (p["selector"])
            return document.querySelector(value(p["selector"]));
        if (typeof p["x"] === "number")
            return document.elementFromPoint(p["x"], Number(p["y"]));
        return document.activeElement;
    }
    const node = resolve();
    if (!(node instanceof HTMLElement) || !node.isConnected)
        return { error: "Target missing. Take another snapshot." };
    const el = node;
    function submit() {
        if (p["submit"])
            el.closest("form")?.requestSubmit();
    }
    function input() {
        const text = value(p["value"] ?? p["text"]);
        if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement) {
            const proto = el instanceof HTMLInputElement ? HTMLInputElement.prototype : HTMLTextAreaElement.prototype;
            Object.getOwnPropertyDescriptor(proto, "value")?.set?.call(el, cmd === "type" ? el.value + text : text);
        }
        else if (el.isContentEditable) {
            el.textContent = cmd === "type" ? el.textContent + text : text;
        }
        else
            return { error: "Expected a text field" };
        el.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertText", data: text }));
        el.dispatchEvent(new Event("change", { bubbles: true }));
        submit();
        return { filled: true, typed: text.length };
    }
    function select() {
        if (!(el instanceof HTMLSelectElement))
            return { error: "Expected a select field" };
        const list = (v) => (Array.isArray(v) ? v : []);
        const choices = Array.from(el.options).filter((o) => list(p["values"]).includes(o.value) || list(p["labels"]).includes(o.label));
        if (!choices.length)
            return { error: "No matching options" };
        for (const o of Array.from(el.options))
            o.selected = choices.includes(o);
        el.dispatchEvent(new Event("input", { bubbles: true }));
        el.dispatchEvent(new Event("change", { bubbles: true }));
        return { selected: choices.map((o) => o.value) };
    }
    function check() {
        const checked = () => (el instanceof HTMLInputElement ? el.checked : el.getAttribute("aria-checked") === "true");
        if (checked() !== (p["checked"] !== false))
            el.click();
        return { checked: checked() };
    }
    function click() {
        if (!p["ref"] && !p["selector"] && p["x"] === undefined)
            return { error: "Choose a click target" };
        const link = el.closest("a[href]");
        if (link instanceof HTMLAnchorElement && link.target === "_blank")
            return { error: "Open that link using tab_open" };
        el.click();
        return { clicked: true };
    }
    const actions = { click, check, select, type: input, fill: input };
    if (!Object.hasOwn(actions, cmd))
        return { error: "Unsupported action" };
    el.focus();
    return actions[cmd]?.() ?? {};
}
export function motion(cmd, p) {
    function resolve() {
        if (typeof p["ref"] === "string")
            return window.agentRefs?.get(p["ref"]);
        return typeof p["selector"] === "string" ? document.querySelector(p["selector"]) : document.activeElement;
    }
    const el = resolve();
    if (!(el instanceof HTMLElement) || !el.isConnected)
        return { error: "Target missing" };
    function scroll(node) {
        if (p["ref"] || p["selector"])
            node.scrollIntoView({ block: "center" });
        window.scrollBy(Number(p["dx"] ?? 0), Number(p["dy"] ?? (p["ref"] || p["selector"] ? 0 : 600)));
        return { scroll: { x: scrollX, y: scrollY, height: document.documentElement.scrollHeight, viewport: innerHeight } };
    }
    if (cmd === "scroll")
        return scroll(el);
    if (cmd === "hover") {
        el.dispatchEvent(new MouseEvent("mouseover", { bubbles: true }));
        return { hovered: true };
    }
    const key = typeof p["keys"] === "string" ? p["keys"] : "";
    el.focus();
    const allowed = el.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
    if (allowed && key === "Enter")
        el.closest("form")?.requestSubmit();
    el.dispatchEvent(new KeyboardEvent("keyup", { key, bubbles: true }));
    return { pressed: 1 };
}
