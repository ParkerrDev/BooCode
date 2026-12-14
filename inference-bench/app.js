const $ = (s) => document.querySelector(s)
const $$ = (s) => [...document.querySelectorAll(s)]
const escapeHTML = (s) =>
  String(s)
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
const icon = (key, size = 17) =>
  `<svg viewBox="0 0 24 24" width="${size}" height="${size}" stroke="currentColor" fill="none" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${icons[key]}</svg>`
const number = (n, d = 1) => n.toLocaleString('en-US', { maximumFractionDigits: d })
const format = (k, v) =>
  v == null
    ? 'N/A'
    : k === 'cost'
      ? '$' + v.toFixed(2)
      : number(v, v < 10 ? 2 : 1) + (measures[k][1] === '%' ? '%' : ' ' + measures[k][1])
const markFiles = {
  sglang: 'sglang',
  vllm: 'vllm',
  'tensorrt-llm': 'nvidia',
  ollama: 'ollama',
  'llama.cpp': 'llama',
  tensorrt: 'nvidia',
  dynamo: 'nvidia',
  triton: 'nvidia',
}
const logo = (a) =>
  markFiles[a.id]
    ? `<img class="logo ${markFiles[a.id]}" src="marks/${markFiles[a.id]}.svg" alt="">`
    : `<span class="logo monogram" style="color:${colors[a.id] || 'var(--muted)'}">${a.name[0].toUpperCase()}</span>`
const btn = (action, label, glyph, cls = '') =>
  `<button type="button" class="btn ${cls}" data-action="${action}">${glyph ? icon(glyph) : ''}${label}</button>`
const ib = (action, label, glyph) =>
  `<button type="button" class="icon" data-action="${action}" title="${label}" aria-label="${label}">${icon(glyph, 18)}</button>`
const info = (action, label) =>
  `<button class="info" data-action="${action}" aria-label="${label}" title="${label}">${icon('info', 15)}</button>`
const external = (url, text) =>
  `<a class="external" target="_blank" rel="noopener noreferrer" href="${escapeHTML(url)}">${escapeHTML(text)} ${icon('arrow-up-right', 15)}</a>`
const options = (arr, value) =>
  arr
    .map(
      ([id, name]) =>
        `<option value="${escapeHTML(id)}" ${id == value ? 'selected' : ''}>${escapeHTML(name)}</option>`,
    )
    .join('')
const select = (id, label, arr, value, glyph = '') =>
  `<label class="select">${glyph ? icon(glyph, 16) : ''}<span>${escapeHTML(arr.find((x) => x[0] == value)?.[1])}</span>${icon('chevron-down', 14)}<select id="${id}" aria-label="${label}">${options(arr, value)}</select></label>`
const dialog = $('#dialog'),
  main = $('#main')
const engines = Object.values(catalog)
const testsFor = (id) => suites.filter((s) => s.rows.some((r) => r.id === id))
const pages = {
  overview: 'Leaderboard',
  benchmarks: 'Benchmarks',
  engines: 'Engines',
  models: 'API models',
  methodology: 'Methodology',
}
let current = suites[0],
  level = 'all',
  profile = 'Balanced',
  weights = weightsFor(current, profile),
  board = [],
  page,
  category = 'Overview',
  sort = 'score',
  direction = -1,
  selection = [],
  group = 'All',
  query = ''
let modelSort = 3,
  modelDir = -1,
  modelQuery = ''
try {
  document.documentElement.dataset.theme = localStorage.getItem('theme') || 'light'
} catch {}
function header() {
  $('#header').innerHTML = `<a class="brand" href="#overview"><img src="mark.svg" alt="">InferBench</a>
  <nav>${Object.entries(pages)
    .map(([id, title]) => `<a href="#${id}" ${id === page ? 'aria-current="page"' : ''}>${title}</a>`)
    .join('')}</nav>
  <div class="tools"><button data-action="search" class="search">${icon('search', 17)}<span>Search engines...</span><kbd>/</kbd></button>
  ${ib('theme', 'Switch to ' + (document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark') + ' mode', document.documentElement.dataset.theme === 'dark' ? 'sun' : 'moon')}
  </div>`
}
function trendSection() {
  if (levelsOf(current).length < 2) return ''
  const items = available().filter((k) => measures[k][2] && k !== 'success')
  return `<section class="card trendCard"><div class="tabletop"><h2>Performance by ${current.axis.toLowerCase()}</h2>
    ${select(
      'series',
      'Chart metric',
      items.map((k) => [k, measures[k][0]]),
      current.metrics[0],
    )}</div>
    <div id="trend">${scalingChart(current.metrics[0])}</div></section>`
}
let studyQuery = ''
function studies() {
  if (new URLSearchParams(location.hash.split('?')[1]).get('study') === '4060') return showLaptopStudy()
  main.innerHTML = `<div class="intro"><div><h1>Benchmark library</h1><p>${suites.length} suites · ${unique(suites.map((s) => s.hardware)).length} hardware configurations · ${unique(suites.map((s) => s.source)).length} sources</p></div>
  ${searchInput('study', 'Search engines, hardware or models', studyQuery)}</div>
  ${laptopLink()}
  <div class="card scroll" id="studyList"></div><article class="card prose archive"><h3>Supplemental measurements</h3><p>Historical and project-reported results with different methods. These stay outside the rankings.</p>${evidence()}</article>`
  studyList()
}
function studyList() {
  const list = suites.filter((s) =>
    matches(
      studyQuery,
      [s.model, s.test, s.hardware, s.source, ...s.rows.map((r) => catalog[r.id].name)].join(' '),
    ),
  )
  $('#studyList').innerHTML = list.length
    ? `<table class="simple"><thead><tr><th>Model</th><th>Hardware</th><th>Workload</th><th>Engines</th><th>Balanced winner</th><th>Source</th><th></th></tr></thead><tbody>
  ${list
    .map((s) => {
      const entries = rank(s, 'all', weightsFor(s, 'Balanced'))
      return `<tr data-suite="${suites.indexOf(s)}"><td><button data-suite="${suites.indexOf(s)}">${s.model}</button></td><td>${s.hardware}</td><td>${s.test}</td><td>${entries.length}</td><td><b>${entries[0].name}</b></td><td>${s.source}</td><td>${icon('chevron-right', 14)}</td></tr>`
    })
    .join('')}</tbody></table>`
    : '<p class="inside">No matching suites. Try a hardware or model name.</p>'
}

function route() {
  page = location.hash.slice(1).split('?')[0] || 'overview'
  if (!Object.hasOwn(pages, page)) page = 'overview'
  const params = new URLSearchParams(location.hash.split('?')[1])
  if (params.has('suite') && /^\d+$/.test(params.get('suite')) && suites[params.get('suite')])
    setTest(suites[params.get('suite')])
  if (params.has('group')) group = params.get('group')
  dialog.close()
  header()
  render()
  scrollTo(0, 0)
}
function render() {
  observer.disconnect()
  $('#tooltip').hidden = true
  document.title = (page === 'overview' ? 'Inference Engine Benchmarks' : pages[page]) + ' | InferBench'
  if (page === 'overview') overview()
  if (page === 'benchmarks') studies()
  if (page === 'engines') directory()
  if (page === 'models') apiModels()
  if (page === 'methodology') methodology()
}
function setTest(s) {
  current = s
  level = 'all'
  profile = 'Balanced'
  weights = weightsFor(s, profile)
  selection = []
  sort = 'score'
  direction = -1
  category = 'Overview'
}
function overview() {
  const s = current
  board = rank(s, level, weights)
  const models = unique(suites.map((t) => t.model)),
    devices = unique(suites.map((t) => t.hardware))
  const workloads = suites.filter((t) => t.hardware === s.hardware && t.model === s.model)
  const levels = levelsOf(s)
  const choice = (items) => items.map((m) => [m, m])
  main.innerHTML = `<div class="intro"><div><h1>Inference Engine Benchmarks</h1>
    <div class="meta"><a href="#engines">${icon('box', 15)}${engines.length} projects</a><i></i><a href="#benchmarks">${icon('database', 15)}${suites.reduce((n, t) => n + t.rows.length, 0)} results</a><i></i><span>${icon('calendar-days', 15)}Updated Dec 12, 2026</span></div></div>
    <div class="actions">${btn('csv', 'Export CSV', 'download')}${btn('compare', 'Compare engines', 'columns-2', 'primary')}</div></div>
    <div class="filters">${select('hardware', 'Hardware', choice(devices), s.hardware, 'cpu')}
    ${select('model', 'Model', choice(models), s.model, 'box')}
    ${select(
      'test',
      'Workload',
      workloads.map((t) => [suites.indexOf(t), t.test]),
      suites.indexOf(s),
      'layers',
    )}
    ${levels.length > 1 ? select('load', s.axis, [['all', s.axis === 'Concurrency' ? 'All loads' : 'All lengths'], ...levels.map((l) => [l, s.axis + ' · ' + l])], level, 'gauge') : ''}
    <button class="source" data-action="source">${icon('book-open', 16)}Test details</button></div>
    <div class="charts">
    <section class="card chart"><div class="panelhead"><h2>Performance frontier ${info('frontier', 'How the Pareto frontier works')}</h2>
    <span class="linekey">${
      pareto(
        board.flatMap((a) => a.runs),
        s.metrics[1],
        s.metrics[0],
      ).length > 1
        ? '<i></i>Pareto frontier'
        : '<em></em>Efficient point'
    }</span>${ib('expand', 'Expand chart', 'maximize-2')}</div>
    <div id="scatter" class="scatter"></div></section>
    <section class="card ranks"><div class="panelhead"><h2>Overall ranking ${info('explain', 'How scores are calculated')}</h2>
    ${btn('weights', profile, 'sliders-horizontal', 'small')}</div>
    ${bars()}<div class="scale"><span>Score out of 100</span><button data-action="explain">How it works ${icon('chevron-right', 14)}</button></div></section></div>
    <section class="card board" id="board"></section>
    <div class="context"><div><h2>${s.model} · ${s.hardware}</h2><p>${s.note}</p></div><div>${external(s.urls[0], s.source)}<small>${s.date}</small></div></div>
    ${trendSection()}
    <section class="more"><h2>Explore other benchmarks</h2>${laptopLink()}${suiteLinks([suites[0], suites[1], suites[12], suites[13], suites.find((a) => a.hardware === 'Apple M5 Max' && a.model === 'Qwen3.5 9B'), suites[2]].filter((t) => t !== current))}</section>`
  observer.observe($('#scatter'))
  table()
}
function available() {
  return Object.keys(measures).filter((k) => board.some((a) => a.metrics[k] != null))
}
function categories() {
  const valid = available()
  const sets = {
    Overview: unique([
      ...current.metrics,
      ...['cost', 'success', 'ctx', 'latency', 'n', 'wall', 'prompt', 'generated'],
    ])
      .filter((k) => valid.includes(k))
      .slice(0, 5),
    Throughput: ['rate', 'gen', 'pre', 'rps', 'input', 'output', 'prompt', 'generated'],
    Latency: ['ttft', 'meanTT', 'tt95', 'tt99', 'itl', 'meanIT', 'tpot', 'latency', 'p95', 'tail'],
    Efficiency: ['cost', 'start', 'rate', 'rps', 'success'],
    Quality: ['gsm', 'human', 'ctx'],
  }
  for (const [name, list] of Object.entries(sets)) {
    sets[name] = list.filter((k) => valid.includes(k))
    if (
      !sets[name].length ||
      (name === 'Efficiency' && !valid.includes('cost')) ||
      (name === 'Throughput' && sets[name].length === 1 && !valid.includes('rate'))
    )
      delete sets[name]
  }
  return sets
}
function sortable(k, name) {
  return `<th aria-sort="${sort !== k ? 'none' : direction === -1 ? 'descending' : 'ascending'}"><button data-sort="${k}" title="${measures[k]?.[3] || name}">${name}${icon(sort !== k ? 'arrow-up-down' : direction === -1 ? 'arrow-down' : 'arrow-up', 13)}</button></th>`
}
function table() {
  const sets = categories(),
    keys = sets[category]
  const rows = [...board].sort((a, b) => {
    if (sort === 'name') return direction * a.name.localeCompare(b.name)
    const read = (a) => (sort === 'score' ? a.score : a.metrics[sort])
    return read(a) == null ? 1 : read(b) == null ? -1 : direction * (read(a) - read(b))
  })
  $('#board').innerHTML =
    `<div class="tabletop"><h2>Engine leaderboard <small>${board.length}</small></h2>
  <div class="seg">${Object.keys(sets)
    .map((c) => `<button data-category="${c}" aria-pressed="${category === c}">${c}</button>`)
    .join('')}</div></div>
  <div class="scroll"><table><thead><tr><th class="check"></th><th>#</th>${sortable('name', 'Engine')}${sortable('score', 'Score')}
  ${keys.map((k) => sortable(k, k === 'ttft' ? 'TTFT' : k === 'itl' ? 'ITL' : k === 'cost' ? 'GPU $/1M' : measures[k][0])).join('')}<th></th></tr></thead>
  <tbody>${rows
    .map(
      (a) => `<tr data-engine="${a.id}" data-open="${a.id}">
  <td class="check"><input aria-label="Compare ${a.name}" type="checkbox" value="${a.id}" ${selection.includes(a.id) ? 'checked' : ''}></td><td class="ord">${a.rank}</td>
  <td><button class="name" data-open="${a.id}">${logo(a)}<b>${a.name}</b><small>${a.version}</small></button></td>
  <td><span class="score">${a.score.toFixed(1)}</span></td>
  ${keys.map((k) => `<td title="${measures[k][3]}">${format(k, a.metrics[k])}</td>`).join('')}<td class="go">${icon('chevron-right', 16)}</td></tr>`,
    )
    .join('')}</tbody></table></div>
  <div class="tablefoot">${level === 'all' && levelsOf(current).length > 1 ? 'Geometric means across ' + levelsOf(current).length + ' ' + (current.axis === 'Concurrency' ? 'concurrency levels' : 'lengths') : 'Individual workload results'} · ${unique(board.map((a) => a.format)).join(' / ')}<button data-action="raw">View raw data ${icon('chevron-right', 14)}</button></div>`
  updateCount()
}
function updateCount() {
  const compare = $('[data-action="compare"]')
  if (compare)
    compare.innerHTML =
      icon('columns-2') + 'Compare engines' + (selection.length ? ' (' + selection.length + ')' : '')
}
function suiteLinks(suitesList) {
  return `<div class="suiteLinks">${suitesList.map((s) => `<button data-suite="${suites.indexOf(s)}"><span>${icon('cpu')}${s.hardware}</span><b>${s.model}</b><small>${s.test}</small>${icon('chevron-right')}</button>`).join('')}</div>`
}
function sourceInfo() {
  return `<h3>${current.model} · ${current.hardware}</h3><p>${current.note}</p>
  <div class="sources">${current.urls.map((url) => external(url, current.source + ' / ' + url.split('/').pop())).join('')}</div>
  <p>${current.date} · ${current.test} · ${current.axis} · ${levelsOf(current).join(', ')}</p>
  ${simpleTable(
    ['Engine', 'Version', 'Configuration'],
    board.map((a) => [a.name, a.version || 'Unspecified', a.format]),
  )}`
}
function simpleTable(labels, rows) {
  return `<div class="scroll"><table class="simple"><thead><tr>${labels.map((l) => `<th>${l}</th>`).join('')}</tr></thead><tbody>${rows.map((row) => '<tr>' + row.map((v) => '<td>' + v + '</td>').join('') + '</tr>').join('')}</tbody></table></div>`
}
function rawData(list) {
  const cols = available()
  return simpleTable(
    ['Engine', current.axis, ...cols.map((k) => measures[k][0])],
    list.flatMap((a) => a.runs.map((r) => [a.name, r.level, ...cols.map((k) => format(k, r[k]))])),
  )
}
function show(title, content, wide = false) {
  document.body.append($('#tooltip'))
  observer.disconnect()
  if ($('#scatter')) observer.observe($('#scatter'))
  dialog.className = wide ? 'wide' : ''
  dialog.innerHTML = `<div class="dialoghead"><h2>${title}</h2>${ib('close', 'Close', 'x')}</div><div class="inside">${content}</div>`
  if (!dialog.open) dialog.showModal()
  dialog.scrollTop = 0
  $('#tooltip').hidden = true
}
function evidence(filter = () => true) {
  return notes
    .filter(filter)
    .map(
      (n) =>
        `<details><summary>${n.title}</summary><p>${n.note}</p>${simpleTable(n.header, n.rows)}${external(n.url, 'Original measurements')}</details>`,
    )
    .join('')
}
function commonTests(active) {
  const shared = suites.filter((s) => active.every((a) => s.rows.some((r) => r.id === a.id)))
  if (shared.length < 2) return ''
  const comparisons = shared.map((s) => ({
    s,
    results: rank(s, 'all', weightsFor(s, 'Balanced')).filter((b) => active.some((a) => a.id === b.id)),
  }))
  return `<h3>Across ${shared.length} shared tests</h3>
    <p>Balanced scores use every load and the full field in each test. Each row has its own reference values. Compare within a row.</p>
    ${simpleTable(
      ['Benchmark', ...active.map((a) => a.name)],
      comparisons.map(({ s, results }) => [
        `<button class="external" data-suite="${suites.indexOf(s)}">${s.hardware} · ${s.model} · ${s.test}</button>`,
        ...active.map((a) => {
          const item = results.find((b) => a.id === b.id)
          const score = item.score.toFixed(1)
          return item === results[0] ? '<b class="winner">' + score + '</b>' : score
        }),
      ]),
    )}`
}

function details(id) {
  const a = catalog[id],
    entry = page === 'overview' && board.find((b) => b.id === id),
    tests = testsFor(id)
  show(
    logo(a) + a.name,
    `<div class="meta">${a.group} · ${a.target}</div><p>${a.summary}</p>
  ${external(a.url, 'Project source')}${a.report ? '<h3>Author report</h3><p>' + a.report + '</p>' : ''}
  ${
    entry
      ? `<h3>#${entry.rank} · ${entry.score.toFixed(1)} / 100</h3><p>${current.model} · ${current.hardware} · ${current.test} · ${entry.format}</p>
  ${breakdown(entry)}<p>Percentage of the best result on each metric, with lower times inverted.</p>
  ${rawData([entry])}<p>${external(current.urls[0], current.source)}</p>`
      : ''
  }
  ${evidence((n) => n.engines.includes(id))}
  <h3>${tests.length ? 'Available benchmarks (' + tests.length + ')' : 'Benchmark coverage'}</h3>
  ${tests.length ? suiteLinks(tests) : '<p>No matched runs in this snapshot. This project is unranked.</p>'}`,
    true,
  )
}
function compare() {
  if (selection.length === 0) selection = board.slice(0, 2).map((a) => a.id)
  table()
  const active = board.filter((a) => selection.includes(a.id))
  show(
    'Compare engines',
    `<div class="meta">${current.model} · ${current.hardware} · ${current.test}</div>
  <div class="choices">${board.map((a) => `<button class="btn" data-pick="${a.id}" aria-pressed="${selection.includes(a.id)}" style="--color:${colors[a.id]}"><i></i>${a.name}</button>`).join('')}</div>
  ${
    active.length < 2
      ? '<p>Select at least two engines to compare results.</p>'
      : `
  <div class="comparison"><div>${radar(active)}</div><div>${active.map((a) => `<h3 style="color:${colors[a.id]}">${a.name} · ${a.score.toFixed(1)}</h3><p>${a.summary}</p>`).join('')}</div></div>
  <p>Colored profiles show each engine’s percentage of the best result on every scored metric. ${level === 'all' ? 'Values use geometric means across the selected test.' : ''}</p>
  ${simpleTable(
    ['Metric', ...active.map((a) => a.name)],
    [
      ['Weights / setup', ...active.map((a) => a.format)],
      ...available().map((k) => {
        const values = active.map((a) => a.metrics[k]),
          best = measures[k][2] === 1 ? Math.max(...values) : Math.min(...values)
        return [
          measures[k][0],
          ...values.map((v) =>
            v === best && measures[k][2] ? `<b class="winner">${format(k, v)}</b>` : format(k, v),
          ),
        ]
      }),
    ],
  )}
  ${commonTests(active)}`
  }`,
    true,
  )
}
function csv() {
  const cols = available()
  const header = [
    'source',
    'hardware',
    'model',
    'workload',
    'engine',
    'version',
    'configuration',
    current.axis,
    ...cols.map((k) => measures[k][0] + ' (' + measures[k][1] + ')'),
    'selection_score',
    'selection_levels',
    'metric_weights',
    'urls',
  ]
  const rows = board.flatMap((a) =>
    a.runs.map((r) => [
      current.source,
      current.hardware,
      current.model,
      current.test,
      a.name,
      r.version,
      r.format,
      r.level,
      ...cols.map((k) => r[k]),
      a.score.toFixed(4),
      level,
      current.metrics.map((k, i) => k + '=' + weights[i]).join(' '),
      current.urls.join(' '),
    ]),
  )
  const data = [header, ...rows]
    .map((row) => row.map((v) => '"' + String(v ?? '').replaceAll('"', '""') + '"').join(','))
    .join('\r\n')
  const url = URL.createObjectURL(new Blob([data], { type: 'text/csv;charset=utf-8' })),
    a = document.createElement('a')
  a.href = url
  a.download = 'inferbench-' + current.model.replaceAll(' ', '-') + '.csv'
  a.click()
  setTimeout(() => URL.revokeObjectURL(url), 2000)
}
const equation = `<h3>Overall score</h3><p>For each load, compare every metric with the best engine in that same test. Divide throughput by the highest throughput. Divide the fastest time by each engine’s time. Each ratio is between zero and one.</p>
<div class="formula">Score = 100 × exp(Σ weight × ln(ratio) / Σ weight)</div>
<p>Each selected load contributes equally. Balanced gives equal weight to each scored metric. A perfect score requires matching all leaders on the weighted metrics. The geometric mean penalizes large slowdowns. Small differences may be measurement noise.</p>`
const frontierInfo = `<h3>Pareto frontier</h3><p>A point is efficient when no other plotted result is at least as good on both axes and strictly better on one. The dashed line links efficient observations. Its segments are visual guides. No intermediate loads were tested.</p>
<p>Each dot is one engine at one load. More tokens per second is better. For time metrics, less is better. Log axes show equal ratios at equal distances. The frontier can compare different loads, while the overall score always compares like loads.</p>`
function methodology() {
  main.innerHTML = `<div class="intro"><h1>Methodology &amp; sources</h1></div>
  <article class="card prose">${equation}${frontierInfo}
  <h3>Which engines qualify?</h3><p>A suite fixes the model family, hardware, study and workload. It includes at least two engines with positive readings for every scored metric and the same set of loads. Missing entries stay unranked. Model formats can differ. A result describes the tested software, weights and settings together.</p>
  <p>All-load table cells use geometric means. Select one load or export CSV to inspect individual values. Cost, success, sample count and other diagnostics are visible separately. A fast successful stream can coexist with failed requests. Review the test notes before deploying.</p>
  <h3>Metric definitions</h3><dl>${Object.values(measures)
    .map(([name, unit, , text]) => `<dt>${name} (${unit})</dt><dd>${text}</dd>`)
    .join('')}</dl>
  <h3>Excluded evidence</h3><p>The ${external('https://github.com/saicharan0810/vllm-tgi-benchmark/blob/13f64c9cd8a01f7ea4ab5e6d23119fcd7afc6809/docs/RESULTS.md', 'vLLM and TGI comparison')} lists 1,845 tokens/s at concurrency one alongside 17.2 ms per output token for Llama 2 7B. That interval implies about 58 output tokens/s for one stream. Without a reconciliation of token counts and timing, this study is excluded.</p>
  <h3>Research snapshot</h3><p>Collected December 12, 2026. The directory covers execution engines, serving layers, compilers and selected research projects. Vibe-coded designations come from the authors. The collection is curated and incomplete. Rankings use published results without independent hardware replication.</p>
  ${unique(suites.map((s) => s.source))
    .map((src) => {
      const tests = suites.filter((s) => s.source === src)
      return `<details><summary>${src} · ${tests.length} suites</summary><p>${tests[0].note}</p><div class="sources">${unique(
        tests.flatMap((s) => s.urls),
      )
        .map((url) => external(url, url.split('/').pop()))
        .join('')}</div>${suiteLinks(tests)}</details>`
    })
    .join('')}
  <p>${external(hosted.source, 'Artificial Analysis')} supplies the separate API model table. Retrieved ${new Date(hosted.date).toUTCString()}. The API figures never enter engine scores.</p>
  </article>`
}
function searchInput(id, placeholder, value = '') {
  return `<label class="input">${icon('search')}<input type="search" id="${id}" aria-label="${placeholder}" placeholder="${placeholder}" value="${escapeHTML(value)}"></label>`
}
function directory() {
  const groups = ['All', 'Benchmarked', ...unique(engines.map((a) => a.group))]
  main.innerHTML = `<div class="intro"><div><h1>Engine directory</h1><p>${engines.length} inference engines, runtimes and related projects</p></div>${searchInput('query', 'Find engines or hardware', query)}</div>
  <div class="seg groups">${groups.map((g) => `<button data-group="${g}" aria-pressed="${group === g}">${g}</button>`).join('')}</div>
  <div id="results"></div>`
  engineResults()
}
const matches = (q, item) =>
  q
    .toLowerCase()
    .trim()
    .split(/\s+/)
    .every((k) => item.toLowerCase().includes(k))
function engineResults() {
  const list = engines.filter(
    (a) =>
      (group === 'All' || a.group === group || (group === 'Benchmarked' && testsFor(a.id).length)) &&
      matches(query, [a.name, a.target, a.group, a.summary].join(' ')),
  )
  $('#results').innerHTML = list.length
    ? list
        .map(
          (a) =>
            `<button class="project" data-open="${a.id}"><span>${logo(a)}<b>${a.name}</b></span><small>${a.target}</small><span>${a.summary}</span><span>${testsFor(a.id).length ? testsFor(a.id).length + ' suites' : a.group}${icon('chevron-right', 16)}</span></button>`,
        )
        .join('')
    : `<p>No projects match these filters.</p>${btn('clear', 'Clear filters')}`
}
function apiModels() {
  main.innerHTML = `<div class="intro"><div><h1>API model benchmarks</h1><p>Hosted performance from ${external(hosted.source, 'Artificial Analysis')} · ${new Date(hosted.date).toUTCString()}</p></div>${searchInput('modelQuery', 'Search API models', modelQuery)}</div><p>Performance v3 means for ${hosted.rows.length} model variants with measured speed. Provider infrastructure varies. These figures are excluded from engine rankings.</p><div class="card scroll" id="modelTable"></div>`
  modelTable()
}
function modelTable() {
  const rows = hosted.rows
    .filter((r) => matches(modelQuery, r[0] + ' ' + r[1]))
    .sort((a, b) => {
      const x = a[modelSort],
        y = b[modelSort]
      return x == null
        ? 1
        : y == null
          ? -1
          : modelDir * (typeof x === 'string' ? x.localeCompare(y) : x - y)
    })
  $('#modelTable').innerHTML = rows.length
    ? simpleTable(
        ['Model', 'Creator', '', 'Output (tok/s)', 'First token (s)', 'Input ($/1M)', 'Output ($/1M)']
          .map((n, i) =>
            n
              ? `<button data-modelsort="${i}">${n} ${icon(i !== modelSort ? 'arrow-up-down' : modelDir === 1 ? 'arrow-up' : 'arrow-down', 14)}</button>`
              : '',
          )
          .filter(Boolean),
        rows.map(([name, creator, url, ...v]) => [
          external(url, name),
          escapeHTML(creator),
          ...v.map((n) => (n == null ? 'N/A' : number(n, n < 0.1 ? 4 : 2))),
        ]),
      )
    : '<p class="inside">No matching models. Try another name or provider.</p>'
}
function search() {
  show(
    'Search engines',
    searchInput('quick', 'Search by engine, hardware or category') + '<div id="quickList"></div>',
  )
  $('#quick').focus()
  quickResults('')
}
function quickResults(q) {
  const list = engines.filter((a) => matches(q, [a.name, a.group, a.target, a.summary].join(' ')))
  $('#quickList').innerHTML =
    list
      .map(
        (a) =>
          `<button class="quick" data-open="${a.id}">${logo(a)}${a.name}<small>${a.group}</small>${icon('chevron-right')}</button>`,
      )
      .join('') || '<p>No matching projects.</p>'
}
let draft, mode
function weightPanel(reset = true) {
  if (reset) {
    draft = [...weights]
    mode = profile
  }
  const presets = [
    'Balanced',
    ...(current.metrics.includes('gsm') ? ['Quality'] : ['Interactive']),
    'Throughput',
  ].filter(
    (p, i, arr) =>
      arr.findIndex((x) => String(weightsFor(current, x)) === String(weightsFor(current, p))) === i,
  )
  show(
    'Ranking weights',
    `<div class="seg">${presets.map((p) => `<button data-profile="${p}" aria-pressed="${mode === p}">${p}</button>`).join('')}</div>
  <p>Set the relative importance of each metric. Zero removes it from the score.</p>
  ${current.metrics.map((k, i) => `<label class="weight">${measures[k][0]}<input data-weight="${i}" type="range" min="0" max="10" value="${draft[i]}"><output>${draft[i]}</output></label>`).join('')}
  <div id="preview" aria-live="polite"></div><div class="actions">${btn('close', 'Cancel')}${btn('apply', 'Apply weights', '', 'primary')}</div>`,
  )
  preview()
}
function preview() {
  const valid = draft.some((v) => v)
  $('[data-action="apply"]').disabled = !valid
  $('#preview').innerHTML = valid
    ? rank(current, level, draft)
        .map((a) => `<span>${a.name} <b>${a.score.toFixed(1)}</b></span>`)
        .join('')
    : 'Give at least one metric a positive weight.'
}
const actions = {
  search,
  compare,
  csv,
  close: () => dialog.close(),
  clear: () => {
    group = 'All'
    query = ''
    directory()
  },
  theme: () => {
    const theme = document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark'
    document.documentElement.dataset.theme = theme
    try {
      localStorage.setItem('theme', theme)
    } catch {}
    header()
  },
  weights: () => weightPanel(),
  apply: () => {
    weights = [...draft]
    profile = mode
    sort = 'score'
    direction = -1
    dialog.close()
    render()
  },
  explain: () =>
    show(
      'How ranking works',
      equation +
        simpleTable(
          ['Metric', 'Weight'],
          current.metrics.map((k, i) => [
            measures[k][0],
            weights[i] + ' / ' + weights.reduce((a, b) => a + b),
          ]),
        ) +
        '<p>Weights apply only to this suite. Diagnostics such as estimated GPU cost do not affect the score.</p>' +
        btn('weights', 'Adjust weights', 'sliders-horizontal'),
    ),
  frontier: () => show('Performance frontier', frontierInfo + btn('raw', 'View raw data', 'database')),
  raw: () =>
    show('Raw results', rawData(board) + sourceInfo() + btn('csv', 'Export CSV', 'download'), true),
  source: () => show('Test details', sourceInfo() + btn('raw', 'View raw data', 'database')),
  expand: () => {
    show('Performance frontier', '<div id="large" class="scatter"></div>' + frontierInfo, true)
    observer.observe($('#large'))
  },
}
document.addEventListener('click', (e) => {
  if (e.target === dialog) {
    const r = dialog.getBoundingClientRect()
    if (e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom)
      dialog.close()
    return
  }
  if (e.target.closest('input,select,.check')) return
  const el = e.target.closest('button,[data-open],[data-point],[data-suite]')
  if (!el) return
  const d = el.dataset
  if (d.action) actions[d.action]()
  if (d.open) details(d.open)
  if (d.point != null) {
    const r = board.flatMap((a) => a.runs)[+d.point]
    show(
      catalog[r.id].name + ' · ' + current.axis + ' ' + r.level,
      simpleTable(
        ['Metric', 'Measurement'],
        available().map((k) => [measures[k][0], format(k, r[k])]),
      ) +
        '<p>' +
        external(current.urls[0], current.source) +
        '</p>' +
        btn('raw', 'All results', 'database'),
    )
  }
  if (d.profile) {
    draft = weightsFor(current, d.profile)
    mode = d.profile
    weightPanel(false)
  }
  if (d.pick) {
    selection = selection.includes(d.pick)
      ? selection.filter((a) => a !== d.pick)
      : selection.concat(d.pick)
    if (!selection.length) {
      table()
      dialog.close()
    } else compare()
  }
  if (d.sort) {
    direction = sort === d.sort ? -direction : d.sort === 'name' ? 1 : -(measures[d.sort]?.[2] || 1)
    sort = d.sort
    table()
  }
  if (d.category) {
    category = d.category
    sort = {
      Overview: 'score',
      Latency: categories().Latency?.[0],
      Throughput: categories().Throughput?.[0],
      Efficiency: 'cost',
      Quality: 'gsm',
    }[category]
    direction = -(measures[sort]?.[2] || 1)
    table()
  }
  if (d.group) {
    group = d.group
    directory()
    document.querySelector('[data-group][aria-pressed=true]').scrollIntoView({ block: 'nearest' })
  }
  if (d.modelsort) {
    const n = +d.modelsort
    modelDir = n === modelSort ? -modelDir : n === 3 ? -1 : 1
    modelSort = n
    modelTable()
  }
  if (d.suite != null) {
    dialog.close()
    const link = '#overview?suite=' + d.suite
    if (location.hash === link) route()
    else location.hash = link
  }
})
document.addEventListener('change', (e) => {
  const t = e.target,
    v = t.value
  if (t.id === 'series') {
    $('#trend').innerHTML = scalingChart(v)
    t.previousElementSibling.previousElementSibling.textContent = measures[v][0]
    return
  }
  if (t.type === 'checkbox') {
    selection = t.checked ? selection.concat(v) : selection.filter((id) => id !== v)
    updateCount()
    return
  }
  if (!['model', 'hardware', 'test', 'load'].includes(t.id)) return
  if (t.id === 'load') {
    level = v === 'all' ? v : levelsOf(current).find((l) => l == v)
  } else {
    const key = t.id === 'model' ? 'hardware' : 'model'
    const tests = suites
      .filter((s) => s[t.id] === v)
      .sort((a, b) => unique(b.rows.map((r) => r.id)).length - unique(a.rows.map((r) => r.id)).length)
    setTest(
      t.id === 'test'
        ? suites[+v]
        : tests.find((s) => s[key] === current[key] && s.test === current.test) ||
            tests.find((s) => s[key] === current[key]) ||
            tests[0],
    )
    history.replaceState(null, '', '#overview?suite=' + suites.indexOf(current))
  }
  render()
  $('#' + t.id)?.focus({ preventScroll: true })
})
document.addEventListener('input', ({ target: t }) => {
  if (t.id === 'quick') quickResults(t.value)
  if (t.id === 'study') {
    studyQuery = t.value
    studyList()
  }
  if (t.id === 'query') {
    query = t.value
    engineResults()
  }
  if (t.id === 'modelQuery') {
    modelQuery = t.value
    modelTable()
  }
  if (t.dataset.weight != null) {
    draft[+t.dataset.weight] = +t.value
    t.nextElementSibling.value = t.value
    mode = 'Custom'
    $$('[data-profile]').forEach((b) => b.setAttribute('aria-pressed', 'false'))
    preview()
  }
})
document.addEventListener('keydown', (e) => {
  if (e.key === '/' && !e.ctrlKey && !e.metaKey && !dialog.open && !e.target.matches('input,select')) {
    e.preventDefault()
    search()
  }
  if (e.key === 'Enter' && e.target.id === 'quick') $('.quick')?.click()
  if (['Enter', ' '].includes(e.key) && e.target.closest('[data-point]')) {
    e.preventDefault()
    e.target.dispatchEvent(new MouseEvent('click', { bubbles: true }))
  }
})
function highlight(el) {
  const key = el?.dataset.engine

  $$('[data-engine]').forEach((a) =>
    a.classList.toggle('dim', !!key && a.dataset.engine !== key && !a.matches('tr')),
  )
  const tip = $('#tooltip')
  if (!el?.dataset.tip) {
    tip.hidden = true
    return
  }
  const pos = el.getBoundingClientRect()
  ;(el.closest('dialog') || document.body).append(tip)
  tip.innerHTML = el.dataset.tip
    .split('|')
    .map((line) => '<div>' + line + '</div>')
    .join('')
  tip.hidden = false
  tip.style.left = Math.min(innerWidth - tip.offsetWidth - 10, Math.max(8, pos.right + 6)) + 'px'
  tip.style.top = Math.max(8, pos.y - tip.offsetHeight - 4) + 'px'
}
for (const event of ['mouseover', 'focusin'])
  document.addEventListener(event, (e) => highlight(e.target.closest('[data-engine]')))
for (const event of ['mouseout', 'focusout'])
  document.addEventListener(event, (e) => {
    if (e.target.closest('[data-engine]')) highlight(null)
  })
dialog.addEventListener('close', () => {
  highlight(null)
  observer.disconnect()
  if ($('#scatter')) observer.observe($('#scatter'))
})
window.addEventListener('scroll', () => ($('#tooltip').hidden = true), true)
window.addEventListener('hashchange', route)
route()
