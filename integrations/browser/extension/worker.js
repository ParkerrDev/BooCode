import { clean, review } from "./page.mjs";

let granted;
const reviewPath = "confirm.html";
const reviewSeconds = 45;
const sharingTitle = "Sharing with P3 Code. Click to stop.";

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

function report(grant, request, status, closing = false) {
  const id = request?.waiting;
  if (!Number.isSafeInteger(id)) return false;
  try {
    grant.port.postMessage({ type: "review", id, result: { status } });
    if (closing) {
      // Wait for the native host to deliver the result before closing its pipe.
      grant.receipt = id;
      grant.disconnectTimer = setTimeout(() => grant.port.disconnect(), 1000);
    }
    return true;
  } catch {
    return false;
  }
}

function stop(grant, error, status = "stopped") {
  if (!grant || grant !== granted) return;
  granted = undefined;
  clearTimeout(grant.connectTimer);
  clearTimeout(grant.checkTimer);
  release(grant);
  const request = grant.pending || grant.reviewing;
  clearRequest(grant);
  if (!report(grant, request, status, true)) grant.port?.disconnect();
  label(grant.tabId, error ? "!" : "", error || "Share this tab with P3 Code");
}

function deny(grant, status = "denied") {
  const request = grant.pending;
  clearRequest(grant);
  grant.links = [];
  label(grant.tabId, "ON", sharingTitle);
  if (status === "withdrawn") {
    chrome.runtime.sendMessage({ withdrawn: request.link.id }).catch(() => {});
  } else report(grant, request, status);
}

async function requestClick(grant, target, waiting) {
  const link = grant.links.find(item => item.id === target);
  if (!link) return { error: "Request a current snapshot and use an exact link id." };
  const request = { link, until: Date.now() + 1000 * reviewSeconds, waiting };
  grant.pending = request;
  await chrome.action.setPopup({ tabId: grant.tabId, popup: reviewPath });
  if (grant !== granted || grant.pending !== request) return;
  label(grant.tabId, "?", "Review a link request");
  grant.timer = setTimeout(() => {
    if (grant === granted && grant.pending === request) deny(grant, "expired");
  }, request.until - Date.now());
  if (waiting === undefined)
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
  if (type === "received") {
    if (grant.receipt !== undefined && grant.receipt === id) {
      clearTimeout(grant.disconnectTimer);
      grant.receipt = undefined;
      grant.port.disconnect();
    }
    return;
  }
  if (grant !== granted) return;
  if (type === "withdraw") {
    if (Number.isSafeInteger(id) && grant.pending?.waiting === id) deny(grant, "withdrawn");
    return;
  }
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
    const response = action === "click" || action === "follow"
      ? await requestClick(grant, target, action === "follow" ? id : undefined)
      : await read(grant, action);
    if (grant === granted && response) {
      if (action === "follow") response.type = "review";
      grant.port.postMessage({ id, ...response });
    }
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
    if (grant && request) deny(grant, "expired");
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
    grant.reviewing = request;
    clearRequest(grant);
    const until = Math.min(request.until, Date.now() + 4000);
    const finish = status => {
      if (grant !== granted) return;
      stop(grant, null, status);
      respond({ status });
    };
    grant.checkTimer = setTimeout(() => finish("changed"), until - Date.now());
    page(grant, "open", { ...request, until })
      .then(({ result }) => finish(result ? "opened" : "changed"))
      .catch(() => finish("changed"));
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
    label(tab.id, "…", "Connecting to P3 Code. Click to stop.");
    grant.port = chrome.runtime.connectNative("dev.parkerr.omarchycode");
    grant.connectTimer = setTimeout(() =>
      stop(grant, "Browser host did not start. Reinstall the P3 Code browser host."), 7000);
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
  // The approved navigation itself can start before executeScript resolves.
  if (id === granted?.tabId && granted?.reviewing) return;
  if (info.status === "loading" || info.url) revoke(id);
});
