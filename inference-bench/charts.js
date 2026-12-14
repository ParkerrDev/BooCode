function scale(values) {
  const max = Math.max(...values),
    min = Math.min(...values)
  if (max / min > 16) {
    const ticks = []
    for (let i = Math.floor(Math.log10(min)); i <= Math.ceil(Math.log10(max)); i++) {
      for (let m of [1, 2, 5]) ticks.push(m * 10 ** i)
    }
    const a = ticks.findLastIndex((v) => v <= min * 0.95)
    const b = ticks.findIndex((v) => v >= max * 1.04)
    const steps = ticks.slice(Math.max(0, a), b < 0 ? undefined : b + 1)
    const start = steps[0],
      end = steps.at(-1)
    return {
      log: true,
      ticks: steps.filter((_, i) => i % Math.ceil(steps.length / 9) === 0),
      pos: (v) => Math.log(v / start) / Math.log(end / start),
    }
  }
  const pow = 10 ** Math.floor(Math.log10(max / 4))
  const step = pow * [1, 1.25, 1.5, 2, 2.5, 3, 4, 5, 6, 8, 10].find((x) => x * pow >= max / 5)
  const count = Math.ceil((max * 1.04) / step)
  return { ticks: Array.from({ length: count + 1 }, (_, i) => i * step), pos: (v) => v / (count * step) }
}

function axisTitle(key, scale) {
  const [name, unit] = measures[key]
  return (key === 'ttft' ? 'Time to first token' : name) + ' (' + unit + (scale.log ? ', log' : '') + ')'
}

function plot(el) {
  const w = el.clientWidth,
    h = el.clientHeight
  if (!w || !h) return
  const compact = w < 470
  const left = compact ? 53 : 68,
    top = 14,
    width = w - left - 22,
    height = h - top - 49
  const [y, x] = current.metrics
  const rows = board.flatMap((a) => a.runs)
  const frontier = pareto(rows, x, y)
  const X = scale(rows.map((r) => r[x])),
    Y = scale(rows.map((r) => r[y]))
  const px = (r) => left + X.pos(r[x]) * width,
    py = (r) => top + (1 - Y.pos(r[y])) * height
  const tick = (v) => (v >= 10000 ? number(v / 1000, 1) + 'k' : number(v, 2))
  const line = frontier.map((r) => px(r) + ',' + py(r)).join(' ')
  const dot = (r, i) => {
    const info = [
      catalog[r.id].name,
      current.axis + ' ' + r.level,
      measures[x][0] + ' ' + format(x, r[x]),
      measures[y][0] + ' ' + format(y, r[y]),
      frontier.includes(r) ? 'Pareto efficient' : '',
    ].filter(Boolean)
    const c = colors[r.id]
    return `<g data-engine="${r.id}" data-tip="${info.join('|')}" data-point="${i}" role="button" tabindex="0" aria-label="${info.join(', ')}" transform="translate(${px(r)},${py(r)})" style="color:${c}">${frontier.length === 1 && frontier[0] === r ? '<circle r="10" stroke="var(--blue)" stroke-dasharray="3 2" fill="none"/>' : ''}<circle r="10" fill="currentColor" opacity=".13"/><circle r="6.2" stroke-width="1.7" stroke="var(--card)" fill="currentColor"/></g>`
  }
  const labels = []
  const points = rows.map((r) => [px(r), py(r)])
  for (const a of board) {
    const len = a.name.length * 6.6 + 4
    const order = [...a.runs].sort((r, t) => t[y] - r[y])
    loop: for (const r of order) {
      const offsets = [
        [13, 4],
        [-len - 13, 4],
        [-len / 2, -15],
        [-len / 2, 24],
        [9, -11],
        [-len - 10, -12],
        [12, 22],
        [-len - 10, 22],
      ]
      for (const [dx, dy] of offsets) {
        const lx = px(r) + dx,
          ly = py(r) + dy
        if (lx < left - 2 || lx + len > w - 4 || ly < 12 || ly > top + height - 2) continue
        if (
          points.some(([cx, cy]) => cx > lx - 10 && cx < lx + len + 10 && cy > ly - 21 && cy < ly + 11)
        )
          continue
        if (labels.some((l) => lx < l.x + l.len + 3 && lx + len > l.x - 3 && Math.abs(ly - l.y) < 17))
          continue
        labels.push({ x: lx, y: ly, len, id: a.id, name: a.name })
        break loop
      }
    }
  }
  const gradient = el.id + 'fill'
  el.innerHTML = `<svg width="${w}" height="${h}" role="group" aria-label="Performance trade-offs">
  <defs><linearGradient id="${gradient}" x1="0" y1="0" x2="0" y2="1"><stop stop-color="var(--blue)" stop-opacity=".14"/><stop offset="1" stop-color="var(--blue)" stop-opacity=".015"/></linearGradient></defs>
  ${X.ticks
    .map((v, i) => {
      const x = left + width * X.pos(v)
      return `<path class="grid" d="M${x} ${top}v${height}"/><text text-anchor="middle" x="${x}" y="${height + top + 19}">${compact && i % 2 ? '' : tick(v)}</text>`
    })
    .join('')}
  ${Y.ticks
    .map((v, i) => {
      const y = top + height * (1 - Y.pos(v))
      return `<path class="grid" d="M${left} ${y}h${width}"/><text text-anchor="end" x="${left - 10}" y="${y + 4}">${height < 220 && i % 2 && Y.ticks.length > 6 ? '' : tick(v)}</text>`
    })
    .join('')}
  <text text-anchor="middle" transform="translate(13 ${top + height / 2}) rotate(-90)">${axisTitle(y, Y)}</text>
  <text text-anchor="middle" x="${left + width / 2}" y="${h - 3}">${axisTitle(x, X)}</text>
  ${frontier.length > 1 ? `<polygon points="${px(frontier[0])},${top + height} ${line} ${px(frontier.at(-1))},${top + height}" fill="url(#${gradient})"/><polyline points="${line}" stroke="var(--blue)" stroke-width="2" stroke-dasharray="5 4" fill="none"/>` : ''}
  ${labels.map((l) => `<text data-engine="${l.id}" data-open="${l.id}" class="point-label" x="${l.x}" y="${l.y}">${l.name}</text>`).join('')}
  ${rows.map(dot).join('')}
  </svg>`
}
const observer = new ResizeObserver((entries) => entries.forEach((e) => plot(e.target)))
function bars() {
  return `<div class="bars">${board
    .map(
      (
        a,
      ) => `<button data-engine="${a.id}" data-open="${a.id}" class="barrow" style="--color:${colors[a.id]}">
      <span class="rank">${a.rank}</span>${logo(a)}<b>${a.name}</b>
      <span class="track"><i style="width:${a.score}%"></i></span><strong>${a.score.toFixed(1)}</strong></button>`,
    )
    .join('')}</div>`
}
function radar(selected) {
  const axes = current.metrics,
    n = axes.length
  const point = (i, r) => [
    185 + Math.sin((i * 2 * Math.PI) / n) * r,
    125 - Math.cos((i * 2 * Math.PI) / n) * r,
  ]
  const poly = (values) => values.map((v, i) => point(i, 90 * v).join(',')).join(' ')
  if (n < 3) return selected.map((a) => `<p>${a.name}</p>${breakdown(a)}`).join('')
  return `<svg viewBox="0 0 370 250" class="radar" role="img" aria-label="Performance relative to each metric leader">
  ${[1, 0.8, 0.6, 0.4, 0.2].map((k) => `<polygon points="${poly(axes.map(() => k))}" fill="none" stroke="var(--border)"/>`).join('')}
  ${axes.map((k, i) => `<path d="M185 125L${point(i, 90)}" stroke="var(--border)"/><text text-anchor="middle" x="${point(i, 131)[0]}" y="${point(i, 108)[1] + 4}">${measures[k][0]}</text>`).join('')}
  ${selected.map((a) => `<polygon data-engine="${a.id}" points="${poly(a.ratios)}" fill="${colors[a.id]}" stroke="${colors[a.id]}" fill-opacity=".10" stroke-width="2"/>`).join('')}</svg>`
}
function breakdown(a) {
  return current.metrics
    .map(
      (k, i) =>
        `<div class="metricbar"><span>${measures[k][0]}</span><span class="track"><i style="width:${a.ratios[i] * 100}%;background:${colors[a.id]}"></i></span><b>${(a.ratios[i] * 100).toFixed(1)}</b></div>`,
    )
    .join('')
}

// Equally spaced test levels keep each measured workload inspectable.
function scalingChart(key) {
  const levels = levelsOf(current),
    all = current.rows
  const axis = scale(all.map((r) => r[key]))
  const w = 720,
    h = 226,
    left = 65,
    right = 666,
    base = h - 35
  const x = (i) => left + (i * (right - left)) / (levels.length - 1)
  const y = (v) => base - axis.pos(v) * (base - 16)
  const series = board.map((a) => {
    const values = levels.map((l) => all.find((r) => r.id === a.id && r.level === l)[key])
    return { ...a, values }
  })
  return `<div class="trend"><svg viewBox="0 0 ${w} ${h}" role="img" aria-label="${axisTitle(key, axis)} by ${current.axis}">
    ${axis.ticks.map((t) => `<path class="grid" d="M${left},${y(t)}H${right}"/><text x="${left - 12}" y="${y(t) + 4}" text-anchor="end">${number(t, 2)}</text>`).join('')}
    ${levels.map((l, i) => `<text x="${x(i)}" y="${base + 23}" text-anchor="middle">${l}</text>`).join('')}
    ${series
      .map(
        (
          a,
        ) => `<g style="color:${colors[a.id]}" data-engine="${a.id}"><polyline fill="none" stroke="currentColor" stroke-width="2.5" points="${a.values.map((v, i) => x(i) + ',' + y(v)).join(' ')}"/>
    ${a.values.map((v, i) => `<circle data-tip="${a.name}|${current.axis} · ${levels[i]}|${format(key, v)}" data-engine="${a.id}" cx="${x(i)}" cy="${y(v)}" r="5" fill="currentColor" stroke="var(--card)" stroke-width="1.5"/>`).join('')}</g>`,
      )
      .join('')}
  </svg><div>${simpleTable(
    ['Engine', ...levels],
    series.map((a) => [
      `<span class="legend" style="--color:${colors[a.id]}">${a.name}</span>`,
      ...a.values.map((v) => format(key, v)),
    ]),
  )}</div></div>
  <div class="tablefoot">${current.axis} · ${axisTitle(key, axis)} · All measured levels</div>`
}
