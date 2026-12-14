function parse(raw) {
  if (raw.length > 524288) return null
  try {
    const list = JSON.parse(raw)
    if (!Array.isArray(list) || list.length > 64) return null
    return list.map(function(item) {
      if (typeof item.name !== "string" || !item.name || item.name.length > 48 || /[\x00-\x1f]/.test(item.name)) throw Error("Invalid provider")
      function line(value) {
        return typeof value === "string" && value.length <= 4096 ? value : ""
      }
      const percent = item.peak
      const info = details(item)
      return {name: item.name, icon: info.icon, windows: info.windows, tier: info.tier, credits: info.credits,
              today: info.today, canReset: item.canReset === true && item.icon === "codex",
              usage: line(item.usage) || line(item.usage_status), reset: line(item.reset),
              until: Number.isSafeInteger(item.valid_until) ? item.valid_until : null,
              peak: typeof percent === "number" && percent >= 0 && percent <= 100 ? percent : null}
    })
  } catch (_) { return null }
}

function highest(list) {
  let result = null
  for (const item of list || []) {
    if (item.peak !== null && (result === null || item.peak > result)) result = item.peak
  }
  return result
}

function panel(raw) {
  const empty = {profiles: null, files: []}
  if (raw.length > 524288) return empty
  try {
    const data = JSON.parse(raw)
    if (!Array.isArray(data.files) || data.files.length > 66 ||
        data.files.some(p => typeof p !== "string" || !p.startsWith("/") || p.length > 4096)) return empty
    return {profiles: parse(JSON.stringify(data.profiles)), files: data.files}
  } catch (_) { return empty }
}

function refreshAfter(profiles, now) {
  let earliest = null
  for (const profile of profiles || []) {
    if (profile.until !== null && (earliest === null || profile.until < earliest)) earliest = profile.until
  }
  return earliest === null ? null : Math.max(1, Math.min(3600000, earliest * 1000 - now))
}

function shortText(value) {
  return typeof value === "string" && value.length <= 64 && !/[\x00-\x1f]/.test(value) ? value : ""
}

function plain(value) {
  return value.replace(/</g, "‹").replace(/>/g, "›").replace(/[\u202a-\u202e\u2066-\u2069]/g, "")
}

function details(item) {
  const limits = Array.isArray(item.limits) ? item.limits.slice(0, 13) : []
  const windows = []
  let credits = null
  for (const row of limits) {
    if (!row || !shortText(row.label)) continue
    const end = Date.parse(shortText(row.resets_at))
    if (row.credit === true) {
      credits = {label: row.label, end: end}
      continue
    }
    if (row.credit !== false) continue
    const used = Number.isFinite(row.used) && row.used >= 0 && row.used <= 100 ? row.used : null
    if (used === null && !Number.isFinite(end)) continue
    const title = row.label.replace(/\s*\(\d+-(?:day|hour)s?\)$/i, "")
    windows.push({title: title, used: used, end: end, markers: []})
  }
  const visible = windows.filter(function(w) {
    const scope = /^(.+) (Weekly|Session|Monthly)$/.exec(w.title)
    if (!scope || w.used === null) return true
    const parent = windows.find(p => p.title === scope[2] && p.used !== null && Math.abs(p.end - w.end) < 60000)
    if (!parent) return true
    parent.markers.push({title: w.title, percent: w.used / 100})
    return false
  })
  const today = item.today
  return {icon: shortText(item.icon), tier: shortText(item.tier), credits: credits, windows: visible,
          today: today && Number.isSafeInteger(today.tokens) && today.tokens >= 0 ?
            {tokens: today.tokens, stamp: Date.parse(shortText(today.stamp))} : null}
}

function total(profiles, now) {
  let result = null
  for (const item of profiles || []) {
    if (!item.today || !(item.today.stamp <= now + 60000) ||
        new Date(item.today.stamp).toDateString() !== new Date(now).toDateString()) continue
    result = (result || 0) + item.today.tokens
    if (!Number.isSafeInteger(result)) return null
  }
  return result
}

function duration(end, now, format) {
  if (!Number.isFinite(end) || end <= now) return ""
  const minutes = Math.max(1, Math.floor((end - now) / 60000))
  const hours = Math.floor(minutes / 60)
  if (hours >= 24) return format(Math.floor(hours / 24)) + "d " + format(hours % 24) + "h"
  if (hours > 0) return format(hours) + "h " + format(minutes % 60) + "m"
  return format(minutes) + "m"
}

function logo(key, light) {
  const both = ["agy","codex","copilot","cursor","devin","fireworks","grok","grokbot","hermes",
                "kimi","local","minimax","muse","ollama","opencode","openrouter","synthetic","vibe","zai"]
  if (both.indexOf(key) >= 0) return key + (light ? "-light" : "") + ".svg"
  return ["claude","deepseek","kimchi","qwen"].indexOf(key) >= 0 ? key + ".svg" : ""
}

function resetResult(raw, confirming) {
  const failed = {outcome: confirming ? "uncertain" : "failed"}
  if (raw.length > 4096) return failed
  try {
    const r = JSON.parse(raw)
    if (r.outcome === "noCredit" || r.outcome === "unavailable") return {outcome:r.outcome}
    if (confirming && ["reset","alreadyRedeemed","nothingToReset"].indexOf(r.outcome) >= 0) return {outcome:r.outcome}
    if (confirming || r.outcome !== "review" || typeof r.account !== "string" || !r.account ||
        r.account.length > 270 || /[\x00-\x1f\u202a-\u202e\u2066-\u2069]/.test(r.account) ||
        typeof r.review !== "string" || !/^\d{1,12}\.[0-9a-f]{64}$/.test(r.review) ||
        !Number.isSafeInteger(r.available) || r.available < 1) return failed
    const expires = Number.isSafeInteger(r.expires) && r.expires > 0 && r.expires <= 8640000000000 ?
      r.expires * 1000 : null
    return {outcome:"review", account:plain(r.account), review:r.review, available:r.available, expires:expires}
  } catch (_) { return failed }
}
