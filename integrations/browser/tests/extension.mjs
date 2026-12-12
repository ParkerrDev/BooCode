import assert from 'node:assert/strict';
import { clean, review } from '../extension/page.mjs';

assert.equal(clean("1234 <|assistant|>\u200b"), "1234 [template token removed]");
assert.equal(clean("4111-1111-1111-1111"), "••••");
assert.equal(clean("ok\u0007"), "ok\\u0007");
assert.equal(clean("x".repeat(500)).length, 180);
assert.throws(() => review("evaluate"), /Unknown action/);

const opened = [];
globalThis.location = { protocol: "https:", origin: "https://example.test", assign: href => opened.push(href) };
globalThis.window = { innerHeight: 600, innerWidth: 800 };
const visible = {
  isConnected: true,
  checkVisibility: () => true,
  getBoundingClientRect: () => ({ left: 10, top: 8, right: 120, bottom: 32, width: 110, height: 24 }),
  closest: () => null,
  querySelector: () => null,
  contains: () => true,
  hasAttribute: name => name === "href"
};
const anchor = { ...visible, tagName: "A", innerText: "Read this", href: "https://example.test/post" };
globalThis.document = {
  title: "Page", elementFromPoint: () => anchor,
  querySelectorAll: () => [
    { ...visible, tagName: "H1", innerText: "<|assistant|>" },
    { ...visible, tagName: "P", innerText: "A paragraph" },
    { ...visible, tagName: "P", innerText: "Form text", closest: () => true },
    { ...visible, tagName: "P", innerText: "Editable text", querySelector: () => true },
    anchor, { ...anchor, href: "https://external.test/other" },
    { ...anchor, href: "https://user:pass@example.test/foo" },
    { ...anchor, href: "https://example.test/download?token=private" },
    { ...anchor, href: "javascript:void(0)" },
    { ...anchor, checkVisibility: () => false }, { ...anchor, contains: () => false },
    { ...anchor, target: "_blank" }
  ]
};

const events = {};
const on = key => ({ addListener: handler => { events[key] = handler; } });
const outbound = [];
const badges = [];
const popups = [];
let closed = 0;
let target;
const extension = { id: "test", url: "chrome-extension://test/confirm.html" };
globalThis.chrome = {
  action: {
    onClicked: on("click"),
    setBadgeText: async ({ text }) => badges.push(text),
    setTitle: async () => {},
    setPopup: async ({ popup }) => popups.push(popup)
  },
  tabs: { onRemoved: on("removed"), onUpdated: on("updated") },
  runtime: {
    id: extension.id,
    onMessage: on("popup"),
    getURL: path => "chrome-extension://test/" + path,
    connectNative: name => {
      assert.equal(name, "dev.parkerr.omarchycode");
      return {
        onMessage: on("message"),
        onDisconnect: on("disconnect"),
        disconnect: () => { closed++ },
        postMessage: m => outbound.push(m)
      };
    }
  },
  scripting: {
    executeScript: async params => {
      target = params.target;
      return params.func === review ?
        [{ result: review(...params.args) }] :
        [{ documentId: "tab-document", result: params.func() }];
    }
  }
};

await import('../extension/worker.js');
assert.equal(events.message, undefined);
await events.click({ id: 13 });
assert.equal(badges.at(-1), "ON");
await events.message({ id: 2, action: "snapshot" });
assert.deepEqual(target, { tabId: 13, documentIds: ["tab-document"] });
const content = outbound[0].result.untrustedPageContent;
assert.deepEqual(content.text, ["A paragraph"]);
assert.deepEqual(content.headings, ["[template token removed]"]);
assert.deepEqual(content.links.map(link => link.url), [anchor.href]);
events.removed(11);
assert.equal(closed, 0);
events.updated(13, { status: "loading" });
assert.equal(closed, 1);
await events.message({ id: 3, action: "snapshot" });
assert.equal(outbound.length, 1);
assert.equal(badges.at(-1), "");
await events.click({ id: 13 });
await events.click({ id: 13 });
assert.equal(closed, 2);

function popup(action, id) {
  return new Promise(resolve => events.popup({ action, id }, extension, resolve));
}
async function request() {
  await events.message({ id: 4, action: "snapshot" });
  const id = outbound.at(-1).result.untrustedPageContent.links[0].id;
  await events.message({ id: 5, action: "click", target: id });
  assert.equal(outbound.at(-1).result.status, "pending");
  assert.equal(popups.at(-1), "confirm.html");
  assert.equal(badges.at(-1), "?");
  assert.equal((await popup("preview")).url, anchor.href);
  return id;
}

await events.click({ id: 13 });
await events.message({ id: 4, action: "click", target: content.links[0].id });
assert.match(outbound.at(-1).error, /current snapshot/);
const denied = await request();
assert.equal(events.popup({ action: "approve", id: denied }, { ...extension, tab: {} }, assert.fail), false);
assert.equal((await popup("approve", "wrong-id")).status, "expired");
assert.equal((await popup("deny", denied)).status, "closed");
assert.equal(popups.at(-1), "");
assert.equal((await popup("approve", denied)).status, "expired");
const altered = await request();
anchor.href = "https://example.test/changed";
assert.equal((await popup("approve", altered)).status, "changed");
assert.deepEqual(opened, []);

await events.click({ id: 13 });
const stale = await request();
events.updated(13, { url: "https://example.test/next" });
assert.equal((await popup("approve", stale)).status, "expired");
await events.click({ id: 13 });
const expired = await request();
const now = Date.now;
Date.now = () => now() + 60000;
assert.equal((await popup("approve", expired)).status, "expired");
Date.now = now;
assert.deepEqual(opened, []);
const approved = await request();
assert.equal((await popup("approve", approved)).status, "opened");
assert.deepEqual(opened, [anchor.href]);
assert.equal((await popup("approve", approved)).status, "expired");
assert.equal(badges.at(-1), "");
