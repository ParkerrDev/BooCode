import { clean, review } from "./page.mjs";

let granted;
const reviewPath = "confirm.html";

function label(tabId, text, title) {
  chrome.action.setBadgeText({ tabId, text }).catch(() => {});
  chrome.action.setTitle({ tabId, title }).catch(() => {});
}

function clearRequest(grant) {
  clearTimeout(grant.timer);
  grant.pending = undefined;
  chrome.action.setPopup({ tabId: grant.tabId, popup: "" }).catch(() => {});
}

function stop(grant, error) {
  if (!grant || grant !== granted) return;
  granted = undefined;
  clearRequest(grant);
  grant.port?.disconnect();
  label(grant.tabId, error ? "!" : "", error || "Share this tab with OmarchyCode");
}

function deny(grant) {
  clearRequest(grant);
  grant.links = [];
  label(grant.tabId, "ON", "Sharing with OmarchyCode. Click to stop.");
}

async function requestClick(grant, target) {
  const link = grant.links.find(item => item.id === target);
  if (!link) return { error: "Request a current snapshot and use an exact link id." };
  grant.pending = { link, until: Date.now() + 45000 };
  await chrome.action.setPopup({ tabId: grant.tabId, popup: reviewPath });
  if (grant !== granted || !grant.pending) return {};
  label(grant.tabId, "?", "Review a link request");
  grant.timer = setTimeout(() => {
    if (grant === granted && grant.pending) deny(grant);
  }, 45000);
  return { result: { status: "pending", message: "Review the link in the extension within 45 seconds." } };
}

async function page(grant, action, link = null) {
  const [{ result }] = await chrome.scripting.executeScript({
    target: { tabId: grant.tabId, documentIds: [grant.documentId] },
    func: review,
    args: [action, link]
  });
  return result;
}

async function read(grant, action) {
  if (!["snapshot", "up", "down", "top", "bottom"].includes(action))
    return { error: "Unsupported action" };
  const result = await page(grant, action);
  grant.links = result.links;
  return { result: { untrustedPageContent: {
    title: clean(result.title), headings: result.headings.map(clean), text: result.text.map(clean),
    links: grant.links.map(({ id, label, href }) => ({ id, label: clean(label), url: clean(href) }))
  } } };
}

async function command(grant, { id, action, target }) {
  if (grant !== granted) return;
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
  if (!request || request.until < Date.now()) {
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
    page(grant, "activate", request.link).then(ok => {
      stop(grant);
      respond({ status: ok ? "opened" : "changed" });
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
  if (!tab.id || current?.tabId === tab.id) return;
  const grant = { tabId: tab.id, links: [] };
  granted = grant;
  try {
    const [{ documentId, result }] = await chrome.scripting.executeScript({
      target: { tabId: tab.id },
      func: () => ["http:", "https:"].includes(location.protocol)
    });
    if (grant !== granted) return;
    if (!result || !documentId) return stop(grant, "Only HTTP and HTTPS tabs can be shared.");
    grant.documentId = documentId;
    grant.port = chrome.runtime.connectNative("dev.parkerr.omarchycode");
    grant.port.onMessage.addListener(message => command(grant, message));
    grant.port.onDisconnect.addListener(() => stop(grant, chrome.runtime.lastError?.message ||
      "Connection closed. Click to share again."));
    label(tab.id, "ON", "Sharing with OmarchyCode. Click to stop.");
  } catch {
    stop(grant, "Could not share this tab. Check the browser host installation.");
  }
});

chrome.tabs.onRemoved.addListener(id => {
  if (id === granted?.tabId) stop(granted);
});
chrome.tabs.onUpdated.addListener((id, info) => {
  if (id === granted?.tabId && (info.status === "loading" || info.url)) stop(granted);
});
