// Run with node tools/check.cjs from the project directory.
const fs = require('node:fs')
const assert = require('node:assert/strict')
const vm = require('node:vm')
const files = ['data/engines', 'data/runs', 'data/notes', 'data/hosted', 'metrics', 'charts']
const context = { ResizeObserver: class {} }
vm.runInNewContext(
  files.map((f) => fs.readFileSync(f + '.js', 'utf8')).join('\n') +
    '\nObject.assign(globalThis,{rank,weightsFor,levelsOf,measures,colors,catalog,suites,notes,hosted,scale,pareto})',
  context,
)
const { rank, weightsFor, levelsOf, colors, catalog, suites, notes, hosted, scale, pareto } = context
const seen = new Set()
let count = 0
for (const s of suites) {
  const identity = [s.model, s.hardware, s.test].join('/')
  assert(!seen.has(identity), identity)
  seen.add(identity)
  assert(s.urls.every((url) => url.startsWith('https://')) && s.urls.length)
  const keys = new Set()
  const levels = levelsOf(s)
  for (const r of s.rows) {
    assert(catalog[r.id] && colors[r.id])
    const key = [r.id, r.level].join('/')
    assert(!keys.has(key), key)
    keys.add(key)
    for (const m of s.metrics) assert(r[m] > 0 && Number.isFinite(r[m]), m)
    if (r.success != null) assert(r.success > 0 && r.success <= 100)
    count++
  }
  for (const m of s.metrics) {
    const axis = scale(s.rows.map((r) => r[m]))
    for (const r of s.rows) assert(axis.pos(r[m]) >= 0 && axis.pos(r[m]) <= 1)
  }
  for (const level of ['all', ...levels]) {
    const rows = s.rows.filter((r) => level === 'all' || level === r.level)
    const [y, x] = s.metrics
    assert(pareto(rows, x, y).length > 0)
    for (const mode of ['Balanced', 'Interactive', 'Throughput', 'Quality']) {
      const entries = rank(s, level, weightsFor(s, mode))
      assert(entries.length >= 2)
      for (const [i, a] of entries.entries()) {
        assert(a.score > 0 && a.score <= 100.000001)
        assert(a.ratios.every((v) => v > 0 && v <= 1.000001))
        assert(a.runs.length === (level === 'all' ? levels.length : 1))
        if (i) assert(a.score <= entries[i - 1].score)
      }
    }
  }
}
const leader = rank(suites[0], 'all', [1, 1, 1, 1])[0]
assert.equal(leader.id, 'sglang')
assert.equal(leader.score.toFixed(1), '91.6')
assert.equal(rank(suites[0], 50, [1, 0, 0, 0])[0].id, 'vllm')
assert.equal(rank(suites[0], 1, [0, 1, 0, 0])[0].id, 'tensorrt-llm')
assert.throws(() => rank(suites[0], 1, [0, 0, 0, 0]))
const pts = [
  { ttft: 1, rate: 1 },
  { ttft: 2, rate: 3 },
  { ttft: 3, rate: 3 },
  { ttft: 2, rate: 2 },
]
assert.deepEqual(pareto(pts, 'ttft', 'rate'), pts.slice(0, 2))
for (const n of notes)
  assert(n.engines.every((id) => catalog[id]) && n.rows.every((r) => r.length === n.header.length))
assert.equal(new Set(hosted.rows.map((r) => r[0] + ' ' + r[1])).size, hosted.rows.length)
assert(hosted.rows.every((r) => r[2].startsWith('https://artificialanalysis.ai/') && r[3] > 0))
console.log(
  `${suites.length} suites, ${count} results, ${Object.keys(catalog).length} projects, ${hosted.rows.length} API model variants passed.`,
)
