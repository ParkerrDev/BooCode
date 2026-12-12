const footer = document.querySelector("footer");
const status = document.getElementById("status");

function expired() {
  footer.hidden = true;
  status.textContent = "This request has expired.";
}

async function display() {
  const request = await chrome.runtime.sendMessage({ action: "preview" });
  if (request?.status !== "pending" || request.until <= Date.now()) return expired();
  document.getElementById("url").textContent = request.url;
  document.getElementById("label").textContent = request.label;
  footer.hidden = false;
  document.getElementById("deny").focus();
  const timer = setTimeout(expired, request.until - Date.now());
  footer.addEventListener("click", async event => {
    if (!event.isTrusted || event.target.tagName !== "BUTTON") return;
    clearTimeout(timer);
    footer.hidden = true;
    try {
      const result = await chrome.runtime.sendMessage({ action: event.target.id, id: request.id });
      if (result.status === "changed") status.textContent = "The link changed. Sharing stopped.";
      else if (result.status === "expired") expired();
      else window.close();
    } catch {
      expired();
    }
  });
}

display().catch(expired);
