function parse(raw) {
  if (raw.length > 524288) return null
  try {
    const list = JSON.parse(raw)
    if (!Array.isArray(list) || list.length > 64) return null
    return list.map(function(item) {
      if (typeof item.name !== "string" || item.name.length > 48) throw Error("Invalid provider")
      function line(value) {
        return typeof value === "string" && value.length <= 4096 ? value : ""
      }
      const percent = item.peak
      return {name: item.name, usage: line(item.usage) || line(item.usage_status), reset: line(item.reset),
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
