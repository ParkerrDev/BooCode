// Adapted from TheSethRose/browser-control, src/safety.ts. See ../LICENSE.
const CONTROL_CHAR = /[\x00-\x08\x0b\x0c\x0e-\x1f\x7f-\x9f]/g;
const LONE_SURROGATE = /[\uD800-\uDBFF](?![\uDC00-\uDFFF])|(?<![\uD800-\uDBFF])[\uDC00-\uDFFF]/g;
const ZERO_WIDTH = /[\u200B-\u200F\u202A-\u202E\u2060-\u206F\uFEFF]/g;

/** Escape C0/C1/DEL control chars as \u00NN (keeping \n and \t) and drop lone UTF-16 surrogates. */
function escapeControls(text) {
  return text
    .replace(LONE_SURROGATE, "")
    .replace(CONTROL_CHAR, (ch) => `\\u${ch.charCodeAt(0).toString(16).padStart(4, "0")}`);
}

/** Luhn checksum for 13-19 digit payment card numbers. */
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

/** Mask Luhn-valid card numbers in untrusted text without disturbing shorter IDs or timestamps. */
function maskCardNumbers(text) {
  return text.replace(/(?<!\d)\d(?:[ -]?\d){12,18}(?!\d)/g, (match) => {
    const digits = match.replace(/[ -]/g, "");
    return isLuhnValid(digits) ? "••••" : match;
  });
}

const FAKE_BOUNDARY = /(?:<{2,3}|«{1,3})\s*(?:END_)?UNTRUSTED_PAGE_CONTENT\b[^\n>]*(?:>{2,3}|»{1,3})?/gi;
const CHAT_TEMPLATE_TOKEN = /<\|[^|\n]{1,40}\|>|\[\/?INST\]|<<\/?SYS>>|<\/?(?:start_of_turn|end_of_turn|im_start|im_end)>/gi;

/** Neutralize fake boundary markers and LLM chat template tokens inside untrusted page data. */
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
export function review(action, target) {
  const excluded = "form,input,textarea,select,button,[contenteditable],[role=textbox],[autocomplete],[hidden],[inert],[aria-hidden=true]";
  const visible = el => {
    if (el.closest(excluded) || el.querySelector(excluded) ||
        !el.checkVisibility({ visibilityProperty: true, opacityProperty: true })) return false;
    const rect = el.getBoundingClientRect();
    const x = (Math.max(0, rect.left) + Math.min(window.innerWidth, rect.right)) / 2;
    const y = (Math.max(0, rect.top) + Math.min(window.innerHeight, rect.bottom)) / 2;
    return rect.width > 0 && rect.height > 0 && el.contains(document.elementFromPoint(x, y));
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
  if (action === "activate") {
    const record = globalThis.omarchyCodeLinks?.get(target.id);
    globalThis.omarchyCodeLinks?.clear();
    if (!record || record.label !== target.label || record.href !== target.href ||
        !record.el.isConnected || !visible(record.el) || destination(record.el) !== record.href ||
        record.el.innerText.trim() !== record.label) return false;
    // Navigate directly so a page's click handler cannot replace the approved destination.
    location.assign(record.href);
    return true;
  }
  if (action === "up" || action === "down") {
    window.scrollBy(0, Math.round(window.innerHeight * (action === "up" ? -0.8 : 0.8)));
  } else if (action === "top" || action === "bottom") {
    window.scrollTo(0, action === "top" ? 0 : document.documentElement.scrollHeight);
  } else if (action !== "snapshot") {
    throw new Error("Unknown action");
  }
  const headings = [], text = [], links = [];
  const records = new Map();
  globalThis.omarchyCodeLinks = records;
  const nodes = document.querySelectorAll("h1,h2,h3,h4,h5,h6,p,li,pre,blockquote,a[href]");
  for (let i = 0; i < Math.min(600, nodes.length); i++) {
    const el = nodes[i];
    if (!visible(el)) continue;
    const label = el.innerText.trim();
    if (!label) continue;
    if (el.tagName === "A") {
      const href = destination(el);
      if (!href || label.length > 180 || links.length >= 20) continue;
      const bytes = crypto.getRandomValues(new Uint8Array(16));
      const id = Array.from(bytes, x => x.toString(16).padStart(2, "0")).join("");
      records.set(id, { el, href, label });
      links.push({ id, href, label });
    } else {
      const group = el.tagName.startsWith("H") ? headings : text;
      if (group.length < 24) group.push(label.slice(0, 180));
    }
  }
  return { title: document.title.slice(0, 180), headings, text, links };
}
