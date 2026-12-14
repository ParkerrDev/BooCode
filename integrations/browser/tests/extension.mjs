import assert from "node:assert/strict";
import { afterEach, test } from "node:test";
import { createContext, runInContext } from "node:vm";
import { clean } from "../extension/page.mjs";

const events = {};
const on = key => ({ addListener: handler => { events[key] = handler; } });
const extension = { id: "test", url: "chrome-extension://test/confirm.html" };
const ready = { type: "ready", actions: ["snapshot", "up", "down", "top", "bottom", "click", "follow"] };
const tabId = 13;
let fixture;

function documentFixture() {
  const opened = [], scrolled = [];
  const location = {
    protocol: "https:", origin: "https://example.test", href: "https://example.test/start",
    assign: href => opened.push(href)
  };
  const window = {
    innerHeight: 600, innerWidth: 800, scrollY: 0,
    scrollBy({ top, behavior }) {
      if (behavior === "instant") this.scrollY += top;
      scrolled.push(this.scrollY);
    },
    scrollTo({ top, behavior }) {
      if (behavior === "instant") this.scrollY = Math.min(top, 2400);
      scrolled.push(this.scrollY);
    }
  };
  const visible = {
    isConnected: true, checkVisibility: () => true,
    getBoundingClientRect: () => ({ left: 10, top: 8, right: 120, bottom: 32, width: 110, height: 24 }),
    closest: () => null, querySelector: () => null, contains: () => true,
    hasAttribute: name => name === "href"
  };
  const anchor = { ...visible, tagName: "A", innerText: "Read this", href: "https://example.test/post" };
  const document = {
    title: "Page", elementFromPoint: () => anchor, documentElement: { scrollHeight: 3000 },
    querySelectorAll: () => [
      { ...visible, tagName: "H1", innerText: "<|assistant|>" },
      { ...visible, tagName: "P", innerText: "A paragraph" },
      { ...visible, tagName: "P", innerText: "Form text", closest: () => true },
      { ...visible, tagName: "P", innerText: "Editable text", querySelector: () => true },
      anchor, { ...anchor, href: "https://external.test/other" },
      { ...anchor, href: "https://user:pass@example.test/foo" },
      { ...anchor, href: "https://example.test/download?token=private" },
      { ...anchor, href: "javascript:void(0)" }, { ...anchor, target: "_blank" },
      { ...anchor, checkVisibility: () => false }, { ...anchor, contains: () => false },
      { ...anchor, getBoundingClientRect: () => ({ ...anchor.getBoundingClientRect(), top: 900, bottom: 925 }) }
    ]
  };
  return {
    opened, scrolled, location, anchor, outbound: [], badges: [], popups: [], closed: 0,
    world: createContext({ window, location, document, crypto, URL })
  };
}

globalThis.chrome = {
  action: {
    onClicked: on("click"),
    setBadgeText: async ({ text }) => fixture.badges.push(text),
    setTitle: async () => {},
    setPopup: async ({ popup }) => fixture.popups.push(popup)
  },
  tabs: { onRemoved: on("removed"), onUpdated: on("updated"), onReplaced: on("replaced") },
  runtime: {
    id: extension.id, onMessage: on("popup"),
    sendMessage: async data => { fixture.notice = data; },
    getURL: path => "chrome-extension://test/" + path,
    connectNative: name => {
      assert.equal(name, "dev.parkerr.omarchycode");
      return {
        onMessage: on("message"), onDisconnect: on("disconnect"),
        disconnect: () => { fixture.closed++; },
        postMessage: m => fixture.outbound.push(m)
      };
    }
  },
  scripting: {
    executeScript: async ({ target, func, args }) => {
      fixture.target = target;
      // Chrome transfers a function without its module scope into the document's isolated world.
      const injected = runInContext("(" + func.toString() + ")", fixture.world);
      const result = injected(...structuredClone(args));
      return [{ documentId: "doc-" + target.tabId, result: structuredClone(result) }];
    }
  }
};
await import("../extension/worker.js");

async function share() {
  fixture = documentFixture();
  await events.click({ id: tabId });
  assert.notEqual(fixture.badges.at(-1), "ON");
  await events.message(ready);
  assert.equal(fixture.badges.at(-1), "ON");
}
afterEach(() => {
  events.removed(tabId);
  events.removed(tabId + 1);
});

async function send(action, target) {
  const id = fixture.outbound.length + 1;
  await events.message({ id, action, target });
  const response = fixture.outbound.at(-1);
  assert.equal(response.id, id);
  return response;
}
function popup(action, id) {
  return new Promise(resolve => events.popup({ action, id }, extension, resolve));
}
async function request() {
  const content = (await send("snapshot")).result.untrustedPageContent;
  const id = content.links[0].id;
  assert.equal((await send("click", id)).result.status, "pending");
  assert.equal(fixture.popups.at(-1), "confirm.html");
  assert.equal(fixture.badges.at(-1), "?");
  assert.equal((await popup("preview")).url, fixture.anchor.href);
  return id;
}

test("mask card numbers and neutralize control and chat tokens", () => {
  assert.equal(clean("1234 <|assistant|>\u200b"), "1234 [template token removed]");
  assert.equal(clean("4111-1111-1111-1111"), "••••");
  assert.equal(clean("ok\u0007"), "ok\\u0007");
  assert.equal(clean("x".repeat(500)).length, 180);
});

test("share only visible content from the selected document", async () => {
  await share();
  const content = (await send("snapshot")).result.untrustedPageContent;
  assert.deepEqual(fixture.target, { tabId, documentIds: ["doc-" + tabId] });
  assert.deepEqual(content.text, ["A paragraph"]);
  assert.deepEqual(content.headings, ["[template token removed]"]);
  assert.deepEqual(content.links.map(link => link.url), [fixture.anchor.href]);
  events.removed(tabId + 1);
  assert.equal(fixture.closed, 0);
  for (const action of ["down", "up", "top", "bottom"]) await send(action);
  assert.deepEqual(fixture.scrolled, [480, 0, 0, 2400]);
  assert.match((await send("click", content.links[0].id)).error, /current snapshot/);
  assert.match((await send("open")).error, /Unsupported/);
});

test("a jump to the bottom reads the new viewport on long pages", async () => {
  await share();
  const hidden = { ...fixture.anchor, checkVisibility: () => false };
  fixture.world.document.querySelectorAll = () => [...Array(900).fill(hidden), fixture.anchor];
  const result = (await send("bottom")).result.untrustedPageContent;
  assert.deepEqual(result.links.map(link => link.url), [fixture.anchor.href]);
});

test("a native host that never becomes ready loses its grant", async t => {
  fixture = documentFixture();
  let elapsed;
  t.mock.method(globalThis, "setTimeout", fn => { elapsed = fn; });
  await events.click({ id: tabId });
  elapsed();
  await events.message(ready);
  assert(!fixture.badges.includes("ON"));
  assert.equal(fixture.closed, 1);
});

test("failed native startup never reports a live grant", async () => {
  fixture = documentFixture();
  await events.click({ id: tabId });
  events.disconnect();
  await events.message(ready);
  assert(!fixture.badges.includes("ON"));
  assert.equal(fixture.badges.at(-1), "!");
});

for (const [reason, revoke] of Object.entries({
  reload: () => events.updated(tabId, { status: "loading" }),
  navigation: () => events.updated(tabId, { url: "https://example.test/new" }),
  replacement: () => events.replaced(99, tabId),
  removal: () => events.removed(tabId),
  stop: () => events.click({ id: tabId }),
  disconnect: () => events.disconnect()
})) {
  test("revoke an outstanding request on " + reason, async () => {
    await share();
    const id = await request();
    await revoke();
    assert.equal(fixture.closed, 1);
    assert.equal(fixture.popups.at(-1), "");
    assert.equal((await popup("approve", id)).status, "expired");
    await events.message({ id: 3, action: "snapshot" });
    assert.equal(fixture.outbound.length, 2);
    assert.deepEqual(fixture.opened, []);
  });
}

test("switching tabs invalidates the previous popup and host", async () => {
  await share();
  const previous = events.message;
  const id = await request();
  await events.click({ id: tabId + 1 });
  await events.message(ready);
  const next = await request();
  assert.equal((await popup("approve", id)).status, "expired");
  await previous({ id: 42, action: "snapshot" });
  assert.equal(fixture.outbound.length, 4);
  assert.equal((await popup("approve", next)).status, "opened");
  assert.deepEqual(fixture.opened, [fixture.anchor.href]);
});

test("deny a request and reject replay or approval from a tab", async () => {
  await share();
  const id = await request();
  assert.equal(events.popup({ action: "approve", id }, { ...extension, tab: {} }, assert.fail), false);
  assert.match((await send("down")).error, /awaiting review/);
  assert.equal((await popup("deny", id)).status, "closed");
  assert.equal((await popup("approve", id)).status, "expired");
  assert.match((await send("click", id)).error, /current snapshot/);
  assert.deepEqual(fixture.opened, []);
});

for (const [reason, mutate] of Object.entries({
  "link change": () => { fixture.anchor.href = "https://example.test/changed"; },
  "anchor removal": () => { fixture.anchor.isConnected = false; },
  "visibility change": () => { fixture.anchor.contains = () => false; },
  "history change before tab notification": () => { fixture.location.href += "#new"; },
  "deadline passing during injection": () => { fixture.world.Date = { now: () => Date.now() + 60000 }; }
})) {
  test("reject approval after " + reason, async () => {
    await share();
    const id = await request();
    mutate();
    assert.equal((await popup("approve", id)).status, "changed");
    assert.deepEqual(fixture.opened, []);
    assert.equal(fixture.closed, 1);
  });
}

test("one confirmation opens the exact link once and ends sharing", async () => {
  await share();
  const id = await request();
  assert.equal((await popup("approve", id)).status, "opened");
  assert.equal((await popup("approve", id)).status, "expired");
  assert.deepEqual(fixture.opened, [fixture.anchor.href]);
  assert.equal(fixture.badges.at(-1), "");
});

async function follow() {
  await share();
  const content = (await send("snapshot")).result.untrustedPageContent;
  const target = content.links[0].id;
  await events.message({ id: 0, action: "follow", target });
  assert.equal(fixture.outbound.length, 1);
  assert.equal((await popup("preview")).id, target);
  return target;
}

for (const status of ["opened", "changed", "denied", "stopped", "expired"]) {
  test("follow reports " + status + " to the waiting client", async t => {
    const id = await follow();
    if (status === "changed") fixture.anchor.innerText = "different";
    if (status === "expired") t.mock.method(Date, "now", () => Number.MAX_SAFE_INTEGER);
    const action = { denied: "deny", stopped: "stop" }[status] || "approve";
    await popup(action, id);
    assert.deepEqual(fixture.outbound.at(-1), { type: "review", id: 0, result: { status } });
    assert.equal(fixture.opened.length, Number(status === "opened"));
    const ended = !["denied", "expired"].includes(status);
    assert.equal(fixture.closed, 0);
    await events.message({ type: "received", id: 0 });
    assert.equal(fixture.closed, Number(ended));
    assert.equal((await popup("approve", id)).status, "expired");
    assert.equal(fixture.outbound.length, 2);
  });
}

test("a stalled navigation check ends sharing and never reports success", async t => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const id = await follow();
  t.mock.method(chrome.scripting, "executeScript", () => new Promise(() => {}));
  const result = popup("approve", id);
  t.mock.timers.tick(4000);
  assert.equal((await result).status, "changed");
  assert.equal(fixture.outbound.at(-1).result.status, "changed");
  assert.equal(fixture.badges.at(-1), "");
  assert.equal((await popup("approve", id)).status, "expired");
  await events.message({ type: "received", id: 0 });
  assert.equal(fixture.closed, 1);
});

test("withdrawal closes only the matching request and leaves the grant active", async () => {
  const id = await follow();
  await events.message({ type: "withdraw", id: 99 });
  assert.equal((await popup("preview")).id, id);
  await events.message({ type: "withdraw", id: 0 });
  assert.deepEqual(fixture.notice, { withdrawn: id });
  assert.equal((await popup("approve", id)).status, "expired");
  assert.equal(fixture.opened.length, 0);
  assert.match((await send("follow", id)).error, /current snapshot/);
  assert.equal(fixture.badges.at(-1), "ON");
});
