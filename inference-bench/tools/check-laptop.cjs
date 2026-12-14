// Route the offline study in a small document stub. Exercise every chart selection.
const vm = require('node:vm')
const assert = require('node:assert/strict')
const fs = require('node:fs')
const elements = {}
const el = (key) =>
  (elements[key] ||= {
    innerHTML: '',
    dataset: {},
    close() {},
    addEventListener(name, fn) {
      this[name] = fn
    },
  })
const env = {
  document: {
    querySelector: el,
    querySelectorAll: () => [],
    documentElement: el('html'),
    addEventListener() {},
  },
  window: el('window'),
  ResizeObserver: class {
    disconnect() {}
    observe() {}
  },
  location: { hash: '#benchmarks?study=4060' },
  URLSearchParams,
  scrollTo() {},
}
const file = fs.readFileSync('InferBench.html', 'utf8')
const code = file.split('<script>').at(-1).split('</script>')[0]
vm.runInNewContext(code + '\nObject.assign(globalThis, {laptopMetrics,laptopData,laptopChart})', env)
const content = el('#main').innerHTML
for (const s of [
  'Qwen4 35B',
  '116.10 tok/s',
  '108.13 tok/s',
  '11 of 21',
  '6.209 s',
  '9.742 s',
  '12.770 s',
  '10/12',
  '100.44 tok/s',
  '132.86 tok/s',
  '0.50993%',
  '17/20',
]) {
  assert(content.includes(s), s)
}
const label = {}
for (const [key, title] of Object.entries(env.laptopMetrics)) {
  el('#labMetric').change({ target: { value: key, parentElement: { querySelector: () => label } } })
  assert.equal(label.textContent, title)
  const html = el('#labChart').innerHTML
  assert(!/undefined|NaN|Infinity|\bnull\b/.test(html))
  if (key === 'loading') assert(html.includes('10.326 s'))
  const count = key === 'windows' ? 8 : key === 'loading' ? 16 : ['error', 'checks'].includes(key) ? 4 : 12
  assert.equal(html.match(/class="labRow"/g).length, count)
  assert.equal(html.match(/<b style=/g)?.length || 0, ['windows', 'loading', 'cold_s'].includes(key) ? count : 0)
}
env.location.hash = '#benchmarks'
env.window.hashchange()
assert(el('#main').innerHTML.includes('#benchmarks?study=4060'))
assert(el('#studyList').innerHTML.includes('Balanced winner'))
console.log('Verified the portable 4060 study, 13 measurements and the return to the benchmark library.')
