const footer = document.querySelector("footer");
const status = document.getElementById("status");
const time = document.getElementById("time");

function closed(message) {
  footer.hidden = true;
  time.textContent = "";
  document.getElementById("heading").textContent = "Request closed";
  status.textContent = message;
}

function expired() {
  closed("This request has expired.");
}

async function display() {
  const request = await chrome.runtime.sendMessage({ action: "preview" });
  if (request?.status !== "pending" || request.until <= Date.now()) return expired();
  document.getElementById("url").textContent = request.url;
  document.getElementById("label").textContent = request.label;
  footer.hidden = false;
  document.getElementById("deny").focus();
  let timer;
  function tick() {
    const left = request.until - Date.now();
    if (left <= 0) return expired();
    time.textContent = Math.ceil(left / 1000) + "s left";
    timer = setTimeout(tick, Math.min(1000, left));
  }
  tick();
  chrome.runtime.onMessage.addListener((event, sender) => {
    if (sender.id !== chrome.runtime.id || event.withdrawn !== request.id) return;
    clearTimeout(timer);
    closed("The agent withdrew this request.");
  });
  footer.addEventListener("click", async event => {
    if (!event.isTrusted || event.target.tagName !== "BUTTON" || footer.hidden) return;
    clearTimeout(timer);
    if (Date.now() >= request.until) return expired();
    footer.hidden = true;
    time.textContent = "";
    try {
      const result = await chrome.runtime.sendMessage({ action: event.target.id, id: request.id });
      if (result.status === "changed") closed("The link changed. Sharing stopped.");
      else if (result.status === "expired") expired();
      else window.close();
    } catch {
      expired();
    }
  });
}

display().catch(expired);
