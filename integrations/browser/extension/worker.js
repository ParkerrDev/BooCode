import { clean, review } from "./page.mjs";

let granted;
const reviewPath = "confirm.html";
const reviewSeconds = 45;
const sharingTitle = "Sharing with OmarchyCode. Click to stop.";

function label(tabId, text, title) {
  chrome.action.setBadgeText({ tabId, text }).catch(() => {});
  chrome.action.setTitle({ tabId, title }).catch(() => {});
}

function clearRequest(grant) {
  if (!grant.pending) return;
  clearTimeout(grant.timer);
  grant.pending = undefined;
  chrome.action.setPopup({ tabId: grant.tabId, popup: "" }).catch(() => {});
}

async function page(grant, kind, payload = null) {
  const target = { tabId: grant.tabId };
  if (kind !== "start") target.documentIds = [grant.documentId];
  const [injection] = await chrome.scripting.executeScript({
    target, func: review, args: [grant.key, kind, payload]
  });
  return injection;
}

function release(grant) {
  // A navigation may already have destroyed the isolated world.
  if (grant.documentId) page(grant, "end").catch(() => {});
}

function stop(grant, error) {
  if (!grant || grant !== granted) return;
  granted = undefined;
  clearTimeout(grant.connectTimer);
  release(grant);
  clearRequest(grant);
  grant.port?.disconnect();
  label(grant.tabId, error ? "!" : "", error || "Share this tab with OmarchyCode");
}

function deny(grant) {
  clearRequest(grant);
  grant.links = [];
  label(grant.tabId, "ON", sharingTitle);
}

async function requestClick(grant, target) {
  const link = grant.links.find(item => item.id === target);
  if (!link) return { error: "Request a current snapshot and use an exact link id." };
  const request = { link, until: Date.now() + 1000 * reviewSeconds };
  grant.pending = request;
  await chrome.action.setPopup({ tabId: grant.tabId, popup: reviewPath });
  if (grant !== granted || grant.pending !== request) return { error: "Request closed." };
  label(grant.tabId, "?", "Review a link request");
  grant.timer = setTimeout(() => {
    if (grant === granted && grant.pending === request) deny(grant);
  }, request.until - Date.now());
  return { result: { status: "pending", message: `Review the link in the extension within ${reviewSeconds} seconds.` } };
}

async function read(grant, action) {
  const { result } = await page(grant, "read", action);
  grant.links = result.links;
  return { result: { untrustedPageContent: {
    title: clean(result.title), headings: result.headings.map(clean), text: result.text.map(clean),
    links: grant.links.map(({ id, label, href }) => ({ id, label: clean(label), url: clean(href) }))
  } } };
}

async function command(grant, { type, actions, id, action, target }) {
  if (grant !== granted) return;
  if (!grant.actions || type) {
    if (type !== "ready" || grant.actions || !Array.isArray(actions)) {
      stop(grant, "Browser host disconnected. Click to share again.");
      return;
    }
    clearTimeout(grant.connectTimer);
    grant.actions = actions;
    label(grant.tabId, "ON", sharingTitle);
    return;
  }
  if (!grant.actions.includes(action)) {
    grant.port.postMessage({ id, error: "Unsupported action" });
    return;
  }
  if (grant.pending || grant.reviewing) {
    grant.port.postMessage({ id, error: "A link request is awaiting review." });
    return;
  }
  try {
    const response = action === "click" ? await requestClick(grant, target) : await read(grant, action);
    if (grant === granted) grant.port.postMessage({ id, ...response });
  } catch {
    stop(grant, "Could not read this page. Click to share again.");
  }
}

// The native host can request a click. Only the extension's own popup can authorize it.
chrome.runtime.onMessage.addListener((message, sender, respond) => {
  if (sender.id !== chrome.runtime.id || sender.url !== chrome.runtime.getURL(reviewPath) || sender.tab)
    return false;
  const grant = granted;
  const request = grant?.pending;
  if (!request || request.until <= Date.now()) {
    if (grant && request) deny(grant);
    respond({ status: "expired" });
    return false;
  }
  if (message.action === "preview") {
    respond({ status: "pending", id: request.link.id, url: request.link.href,
      label: clean(request.link.label), until: request.until });
    return false;
  }
  if (message.id !== request.link.id) {
    respond({ status: "expired" });
    return false;
  }
  if (message.action === "stop") stop(grant);
  else if (message.action === "deny") deny(grant);
  else if (message.action === "approve") {
    grant.reviewing = true;
    clearRequest(grant);
    page(grant, "open", request).then(({ result }) => {
      stop(grant);
      respond({ status: result ? "opened" : "changed" });
    }).catch(() => {
      stop(grant);
      respond({ status: "changed" });
    });
    return true;
  }
  respond({ status: "closed" });
  return false;
});

chrome.action.onClicked.addListener(async tab => {
  const current = granted;
  stop(current);
  if (!Number.isInteger(tab.id) || tab.id < 0 || current?.tabId === tab.id) return;
  const grant = { tabId: tab.id, key: crypto.randomUUID(), links: [] };
  granted = grant;
  try {
    const { documentId, result } = await page(grant, "start");
    grant.documentId = documentId;
    if (grant !== granted) return release(grant);
    if (!result || !documentId) return stop(grant, "Only HTTP and HTTPS tabs can be shared.");
    label(tab.id, "…", "Connecting to OmarchyCode. Click to stop.");
    grant.port = chrome.runtime.connectNative("dev.parkerr.omarchycode");
    grant.connectTimer = setTimeout(() =>
      stop(grant, "Browser host did not start. Reinstall the OmarchyCode browser host."), 7000);
    grant.port.onMessage.addListener(message => command(grant, message));
    grant.port.onDisconnect.addListener(() => stop(grant, chrome.runtime.lastError?.message ||
      "Connection closed. Click to share again."));
  } catch {
    stop(grant, "Could not share this tab. Check the browser host installation.");
  }
});

function revoke(id) {
  if (id === granted?.tabId) stop(granted);
}
chrome.tabs.onRemoved.addListener(revoke);
chrome.tabs.onReplaced.addListener((_, removedId) => revoke(removedId));
chrome.tabs.onUpdated.addListener((id, info) => {
  if (info.status === "loading" || info.url) revoke(id);
});
