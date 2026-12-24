import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const elements = {
  label: {}, url: {}, status: {}, time: {}, heading: {}, deny: { focus() { this.focused = true; } },
  footer: { hidden: true, addEventListener(event, callback) { this[event] = callback; } }
};
const sent = [];
globalThis.document = {
  getElementById: name => elements[name],
  querySelector: name => elements[name]
};
let receive;
globalThis.chrome = { runtime: { id: "test", onMessage: { addListener(fn) { receive = fn; } }, sendMessage: async request => {
  sent.push(request);
  if (request.action === "preview") return {
    id: "nonce", label: "<img>", url: "https://example.test/link", status: "pending",
    until: Date.now() + 45000
  };
  return { status: "changed" };
} } };
await import("../extension/confirm.js");
assert.equal(elements.label.textContent, "<img>");
assert.equal(elements.url.textContent, "https://example.test/link");
assert.equal(elements.deny.focused, true);
assert.equal(elements.time.textContent, "45s left");
assert.equal(elements.footer.hidden, false);
const target = { tagName: "BUTTON", id: "approve" };
await elements.footer.click({ target, isTrusted: false });
assert.deepEqual(sent, [{ action: "preview" }]);
await elements.footer.click({ target, isTrusted: true });
assert.deepEqual(sent.at(-1), { action: "approve", id: "nonce" });
assert.equal(elements.footer.hidden, true);
assert.match(elements.status.textContent, /changed/);
const popup = readFileSync(new URL("../extension/confirm.js", import.meta.url));
await import("data:text/javascript;base64," + popup.toString("base64"));
receive({ withdrawn: "other" }, { id: "test" });
assert.equal(elements.footer.hidden, false);
receive({ withdrawn: "nonce" }, { id: "test" });
assert.equal(elements.footer.hidden, true);
assert.match(elements.status.textContent, /withdrew/);
await elements.footer.click({ target, isTrusted: true });
assert.equal(sent.length, 3);
