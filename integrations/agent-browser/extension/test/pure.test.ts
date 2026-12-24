// The extension's pure logic, run under node: no browser needed.

import assert from "node:assert/strict";
import { test } from "node:test";

import { comboEvents, charEvents, MOD_CTRL, MOD_SHIFT, parseCombo, parseSequence } from "../src/keys.js";
import { ConsoleLog, NetLog, remoteText } from "../src/logs.js";
import { CmdError, clip, fitScale, parseRef, parseTarget, urlMatches } from "../src/protocol.js";
import { formatTree } from "../src/snapshot.js";

void test("refs parse, and junk does not", () => {
  assert.equal(parseRef("e42"), 42);
  assert.equal(parseRef(" e7 "), 7);
  assert.throws(() => parseRef("42"), CmdError);
  assert.throws(() => parseRef("e0"), CmdError);
  assert.throws(() => parseRef("e1x"), CmdError);
});

void test("a target is one of ref, selector, or a point", () => {
  assert.deepEqual(parseTarget({ ref: "e5" }), { kind: "ref", backendNodeId: 5 });
  assert.deepEqual(parseTarget({ selector: "#go" }), { kind: "selector", selector: "#go" });
  assert.deepEqual(parseTarget({ x: 1, y: 2 }), { kind: "point", x: 1, y: 2 });
  assert.equal(parseTarget({}), undefined);
  assert.throws(() => parseTarget({ ref: "e5", selector: "a" }), /one of/);
  assert.throws(() => parseTarget({ x: 1 }), /together/);
  assert.throws(() => parseTarget({ x: "1", y: 2 }), /number/);
});

void test("url patterns: substring, glob, regex", () => {
  assert.ok(urlMatches("https://a.com/x/done", "done"));
  assert.ok(urlMatches("https://a.com/x/done", "https://a.com/*/done"));
  assert.ok(!urlMatches("https://a.com/x/done", "https://b.com/*"));
  assert.ok(urlMatches("https://a.com/item/12", "/item\\/\\d+$/"));
  assert.throws(() => urlMatches("x", "/(/"), CmdError);
});

void test("screens scale down to the longest side", () => {
  assert.equal(fitScale(800, 600, 1, 1600), 1);
  assert.equal(fitScale(1600, 800, 2, 1600), 0.5);
  assert.ok(Math.abs(fitScale(1000, 20000, 1, 2000) - 0.1) < 1e-9);
});

void test("clip says what it cut", () => {
  assert.equal(clip("abc", 5), "abc");
  assert.match(clip("abcdef", 3), /^abc\n\[cut: 3 more/);
});

void test("key combinations", () => {
  const c = parseCombo("Ctrl+Shift+k");
  assert.equal(c.modifiers, MOD_CTRL | MOD_SHIFT);
  assert.equal(c.main.code, "KeyK");
  const ev = comboEvents(c);
  assert.equal(ev.length, 6);
  assert.equal(ev[2]?.type, "rawKeyDown", "no text with Control held");
  assert.equal(ev.at(-1)?.key, "Control");
  assert.equal(ev.at(-1)?.modifiers, 0);
  const enter = comboEvents(parseCombo("Enter"));
  assert.equal(enter[0]?.type, "keyDown");
  assert.equal(enter[0].text, "\r");
  assert.equal(parseSequence("Control+a Delete").length, 2);
  assert.equal(parseCombo("F5").main.keyCode, 116);
  assert.throws(() => parseCombo("a+b"), /not a modifier/);
  assert.throws(() => parseCombo("Bogus"), /unknown key/);
});

void test("typing characters", () => {
  const up = charEvents("A");
  assert.equal(up[0]?.modifiers, MOD_SHIFT);
  assert.equal(up[0].text, "A");
  const e = charEvents("é");
  assert.equal(e[0]?.text, "é");
  assert.equal(charEvents("\n")[0]?.key, "Enter");
});

void test("console log is bounded and read since a mark", () => {
  const log = new ConsoleLog(3);
  for (let i = 0; i < 5; i += 1) log.push({ time: i, level: i % 2 === 0 ? "log" : "error", source: "console", text: `m${i}` });
  assert.equal(log.mark(), 5);
  assert.deepEqual(log.since(0, 10).map((e) => e.text), ["m2", "m3", "m4"]);
  assert.deepEqual(log.since(3, 10).map((e) => e.text), ["m3", "m4"]);
  assert.deepEqual(log.since(0, 10, "error").map((e) => e.text), ["m3"]);
  assert.equal(log.since(0, 1).length, 1);
});

void test("network log tracks requests and drops the oldest", () => {
  const net = new NetLog(2);
  net.started({ requestId: "1", url: "https://x/a", method: "GET", type: "Document", start: 0 });
  net.started({ requestId: "2", url: "https://x/api", method: "POST", type: "Fetch", start: 10 });
  assert.equal(net.inFlight(), 2);
  net.finished("2", 50, 123, undefined);
  const two = net.get("2");
  assert.equal(two?.duration, 40);
  assert.equal(net.inFlight(), 1);
  net.started({ requestId: "3", url: "https://x/b", method: "GET", type: "Image", start: 60 });
  assert.equal(net.get("1"), undefined);
  assert.deepEqual(net.query({ since: 0, limit: 10, filter: "api" }).map((e) => e.requestId), ["2"]);
  net.finished("3", 70, undefined, "net::ERR_FAILED");
  assert.deepEqual(net.query({ since: 0, limit: 10, failedOnly: true }).map((e) => e.requestId), ["3"]);
  assert.equal(net.mark(), 3);
});

void test("console arguments as text", () => {
  assert.equal(remoteText({ type: "string", value: "hi" }), "hi");
  assert.equal(remoteText({ type: "number", value: 3 }), "3");
  assert.equal(remoteText({ type: "object", description: "Array(2)" }), "Array(2)");
  assert.equal(remoteText({ type: "number", unserializableValue: "NaN" }), "NaN");
});

const AX = [
  { nodeId: "1", ignored: false, role: { value: "RootWebArea" }, name: { value: "Test" }, childIds: ["2", "3", "6"], backendDOMNodeId: 1 },
  { nodeId: "2", parentId: "1", ignored: false, role: { value: "heading" }, name: { value: "Hello" }, childIds: ["4"], backendDOMNodeId: 10, properties: [{ name: "level", value: { value: 1 } }] },
  { nodeId: "3", parentId: "1", ignored: false, role: { value: "generic" }, name: { value: "" }, childIds: ["5"], backendDOMNodeId: 11 },
  { nodeId: "4", parentId: "2", ignored: false, role: { value: "StaticText" }, name: { value: "Hello" }, childIds: [] },
  { nodeId: "5", parentId: "3", ignored: false, role: { value: "button" }, name: { value: "Go" }, childIds: [], backendDOMNodeId: 12, properties: [{ name: "focused", value: { value: true } }, { name: "disabled", value: { value: false } }] },
  { nodeId: "6", parentId: "1", ignored: false, role: { value: "textbox" }, name: { value: "Name" }, value: { value: "Ann" }, childIds: [], backendDOMNodeId: 13 },
];

void test("snapshot outline with refs", () => {
  const s = formatTree(AX, { interactiveOnly: false, maxNodes: 100, maxChars: 10_000 });
  assert.equal(s.text, [
    "- heading \"Hello\" [ref=e10] level=\"1\"",
    "- button \"Go\" [ref=e12] focused",
    "- textbox \"Name\" [ref=e13] value=\"Ann\"",
  ].join("\n"));
  assert.equal(s.truncated, false);
});

void test("snapshot: interactive only, a subtree, and the bound", () => {
  const i = formatTree(AX, { interactiveOnly: true, maxNodes: 100, maxChars: 10_000 });
  assert.equal(i.elements, 2);
  const sub = formatTree(AX, { interactiveOnly: false, maxNodes: 100, maxChars: 10_000, root: 11 });
  assert.equal(sub.text, "- button \"Go\" [ref=e12] focused");
  const cut = formatTree(AX, { interactiveOnly: false, maxNodes: 1, maxChars: 10_000 });
  assert.ok(cut.truncated);
  assert.match(cut.text, /\[cut at 1 lines/);
  assert.equal(formatTree([], { interactiveOnly: false, maxNodes: 1, maxChars: 1 }).text, "(empty page)");
});

void test("snapshot survives a cycle", () => {
  const loop = [
    { nodeId: "1", ignored: false, role: { value: "button" }, name: { value: "A" }, childIds: ["2"], backendDOMNodeId: 1 },
    { nodeId: "2", parentId: "1", ignored: false, role: { value: "button" }, name: { value: "B" }, childIds: ["1"], backendDOMNodeId: 2 },
  ];
  assert.equal(formatTree(loop, { interactiveOnly: false, maxNodes: 100, maxChars: 10_000 }).elements, 2);
});
