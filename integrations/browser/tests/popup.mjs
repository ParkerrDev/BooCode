import assert from "node:assert/strict";

const elements = {
  label: {}, url: {}, status: {}, deny: { focus() { this.focused = true; } },
  footer: { hidden: true, addEventListener(event, callback) { this[event] = callback; } }
};
const sent = [];
globalThis.document = {
  getElementById: name => elements[name],
  querySelector: name => elements[name]
};
globalThis.chrome = { runtime: { sendMessage: async request => {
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
assert.equal(elements.footer.hidden, false);
const target = { tagName: "BUTTON", id: "approve" };
await elements.footer.click({ target, isTrusted: false });
assert.deepEqual(sent, [{ action: "preview" }]);
await elements.footer.click({ target, isTrusted: true });
assert.deepEqual(sent.at(-1), { action: "approve", id: "nonce" });
assert.equal(elements.footer.hidden, true);
assert.match(elements.status.textContent, /changed/);
