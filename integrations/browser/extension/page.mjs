// Adapted from TheSethRose/browser-control, src/safety.ts. See ../LICENSE.
const CONTROL_CHAR = /[\x00-\x08\x0b\x0c\x0e-\x1f\x7f-\x9f]/g;
const LONE_SURROGATE = /[\uD800-\uDBFF](?![\uDC00-\uDFFF])|(?<![\uD800-\uDBFF])[\uDC00-\uDFFF]/g;
const ZERO_WIDTH = /[\u200B-\u200F\u202A-\u202E\u2060-\u206F\uFEFF]/g;

function escapeControls(text) {
  return text
    .replace(LONE_SURROGATE, "")
    .replace(CONTROL_CHAR, (ch) => `\\u${ch.charCodeAt(0).toString(16).padStart(4, "0")}`);
}

function isLuhnValid(digits) {
  if (!/^\d{13,19}$/.test(digits)) return false;
  let sum = 0;
  let alt = false;
  for (let i = digits.length - 1; i >= 0; i--) {
    let n = digits.charCodeAt(i) - 48;
    if (alt) {
      n *= 2;
      if (n > 9) n -= 9;
    }
    sum += n;
    alt = !alt;
  }
  return sum % 10 === 0;
}

function maskCardNumbers(text) {
  return text.replace(/(?<!\d)\d(?:[ -]?\d){12,18}(?!\d)/g, (match) => {
    const digits = match.replace(/[ -]/g, "");
    return isLuhnValid(digits) ? "••••" : match;
  });
}

const FAKE_BOUNDARY = /(?:<{2,3}|«{1,3})\s*(?:END_)?UNTRUSTED_PAGE_CONTENT\b[^\n>]*(?:>{2,3}|»{1,3})?/gi;
const CHAT_TEMPLATE_TOKEN = /<\|[^|\n]{1,40}\|>|\[\/?INST\]|<<\/?SYS>>|<\/?(?:start_of_turn|end_of_turn|im_start|im_end)>/gi;

function scrubPromptTokens(text) {
  const normalized = text.replace(ZERO_WIDTH, "");
  return normalized
    .replace(FAKE_BOUNDARY, "[boundary marker removed]")
    .replace(CHAT_TEMPLATE_TOKEN, "[template token removed]");
}

export function clean(text) {
  return escapeControls(maskCardNumbers(scrubPromptTokens(text.slice(0, 180)))).slice(0, 180);
}

// Chrome serializes this function. Its isolated world belongs to one document.
export function review(key, kind, payload) {
  if (kind === "start") {
    if (!["http:", "https:"].includes(location.protocol)) return false;
    globalThis.omarchyCodeTab = { key, url: location.href, links: new Map() };
    return true;
  }
  const tab = globalThis.omarchyCodeTab;
  if (kind === "end") {
    if (tab?.key === key) delete globalThis.omarchyCodeTab;
    return;
  }
  if (!tab || tab.key !== key || tab.url !== location.href) throw new Error("Sharing expired");
  const excluded = "form,input,textarea,select,button,[contenteditable],[role=textbox],[autocomplete],[hidden],[inert],[aria-hidden=true]";
  const visible = el => {
    if (!el.isConnected || el.closest(excluded) || el.querySelector(excluded) ||
        !el.checkVisibility({ visibilityProperty: true, opacityProperty: true })) return false;
    const rect = el.getBoundingClientRect();
    if (rect.left >= window.innerWidth || rect.top >= window.innerHeight ||
        rect.right <= 0 || rect.bottom <= 0 || !rect.width || !rect.height) return false;
    const x = (Math.max(0, rect.left) + Math.min(window.innerWidth, rect.right)) / 2;
    const y = (Math.max(0, rect.top) + Math.min(window.innerHeight, rect.bottom)) / 2;
    return el.contains(document.elementFromPoint(x, y));
  };
  const destination = el => {
    if (el.tagName !== "A" || !el.hasAttribute("href") || el.hasAttribute("download") ||
        (el.target && el.target !== "_self") || el.hasAttribute("ping")) return null;
    let url;
    try { url = new URL(el.href); } catch { return null; }
    if (!["https:", "http:"].includes(url.protocol) || url.origin !== location.origin ||
        url.username || url.password || url.search || url.hash || url.href.length > 500) return null;
    return url.href;
  };
  if (kind === "open") {
    const { link, until } = payload;
    const record = tab.links.get(link.id);
    delete globalThis.omarchyCodeTab;
    if (!record || record.label !== link.label || record.href !== link.href ||
        !visible(record.el) || destination(record.el) !== record.href ||
        record.el.innerText.trim() !== record.label || !(Date.now() < until)) return false;
    // Navigate directly so a page's click handler cannot replace the approved destination.
    location.assign(record.href);
    return true;
  }
  if (kind !== "read") throw new Error("Unknown operation");
  const action = payload;
  if (action === "up" || action === "down") {
    const top = Math.round(window.innerHeight * (action === "up" ? -0.8 : 0.8));
    window.scrollBy({ top, behavior: "instant" });
  } else if (action === "top" || action === "bottom") {
    const top = action === "top" ? 0 : document.documentElement.scrollHeight;
    window.scrollTo({ top, behavior: "instant" });
  } else if (action !== "snapshot") {
    throw new Error("Unknown action");
  }
  const headings = [], text = [], links = [];
  tab.links.clear();
  const nodes = document.querySelectorAll("h1,h2,h3,h4,h5,h6,p,li,pre,blockquote,a[href]");
  const height = Math.max(1, document.documentElement.scrollHeight - window.innerHeight);
  const fraction = Math.max(0, Math.min(1, window.scrollY / height));
  const limit = Math.min(600, nodes.length);
  const first = Math.round((nodes.length - limit) * fraction);
  for (let i = first; i < first + limit; i++) {
    const el = nodes[i];
    if (!visible(el)) continue;
    const label = el.innerText.trim();
    if (!label) continue;
    if (el.tagName === "A") {
      const href = destination(el);
      if (!href || label.length > 180 || links.length >= 20) continue;
      const bytes = crypto.getRandomValues(new Uint8Array(16));
      const id = Array.from(bytes, x => x.toString(16).padStart(2, "0")).join("");
      tab.links.set(id, { el, href, label });
      links.push({ id, href, label });
    } else {
      const group = el.tagName.startsWith("H") ? headings : text;
      if (group.length < 24) group.push(label.slice(0, 180));
    }
  }
  return { title: document.title.slice(0, 180), headings, text, links };
}
