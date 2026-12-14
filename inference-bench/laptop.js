const laptopStudy = '#benchmarks?study=4060'
const laptopMetrics = {
  windows: 'Verification at startup',
  loading: 'Startup by cache state',
  mixed: 'Mixed generation',
  cold_s: 'Cold reply',
  sampled: 'Sampled generation',
  edit: 'Repetitive edits',
  code: 'New code',
  prose: 'Prose',
  table: 'JSON inventory',
  short: 'Short answers',
  accept_pct: 'Draft acceptance',
  checks: 'Answer checks',
  error: 'Projection error',
}
const laptopNames = {
  refA: 'Control, first',
  costA: 'Cost-aware, depth 3',
  cost4A: 'Cost-aware, depth 4',
  refB2: 'Control, last',
  baseQ: 'Standard Q4, first',
  randQ: 'Random search',
  genQ: 'Genetic search',
  endQ: 'Standard Q4, last',
  gpuA: 'Parallel branches',
  gpuB: 'Fused kernels',
  gpuC: 'Draft pipeline',
  gpuEnd: 'Control, last',
}
const laptopGroups = ['Draft depth', 'Trained draft weights', 'GPU scheduling']
const laptopLink = () =>
  `<a class="localLink" href="${laptopStudy}"><span>Qwen4 35B on an RTX 4060 Laptop</span><span>24 starts · Draft weights and GPU settings ${icon('arrow-up-right', 16)}</span></a>`

function loaderChart(verification) {
  const { loader: t, launch } = laptopData
  const groups = verification ? [0, 4].map((start) => [
    start ? 'Reverse order · second series' : 'First series · empty expert cache',
    laptopData.windows.slice(start, start + 4).map((r) => {
      const control = r.profile === 'control'
      return [r.run.slice(-1) + ' · ' + (control ? 'Control' : 'On demand'), Number(r.reply_s), control]
    }),
  ]) : [
    ['Optional launcher · same server', [
      ['First request', launch[0], true],
      ['After unload', launch[1]],
    ]],
    ['Expert file fully evicted', [
      ['Control B', t.originalB, true],
      ['Control C', t.originalC, true],
      ['Buffered blocks', t.readB],
      ['Direct I/O', t.directB],
      ['Read 8 GiB early', t.front8],
      ['Read full file early', t.front17],
      ['Coupled sampling', t.coupledA],
    ]],
    ['Separate processes · same host memory', [
      ['Initial fill', t.fillA, true],
      ['Reuse 1', t.keep1],
      ['Reuse 2', t.keep2],
      ['Reuse 3', t.keep3],
    ]],
    ['Partly cached or unmeasured', [
      ['Per-layer pinning', t.layerA],
      ['Control A', t.standardA, true],
      ['Control D', t.controlD, true],
    ]],
  ]
  const max = Math.ceil(Math.max(10, ...groups.flatMap(([, rows]) => rows.map((r) => r[1]))))
  const note = verification
    ? 'Gray bars show the default. Blue bars defer speculative verification setup. All eight starts had zero expert-file bytes cached. CPU and disk load varied.'
    : 'The optional launcher keeps 16.88 GiB in host memory during an unload. Closing it discards that cache. The separate process test reused one shared file.'
  return (
    '<div class="labLegend"><span>Lower is better · Tick at 10 seconds</span><span>Full reply</span></div>' +
    groups.map(([title, rows]) =>
      `<section><h3>${title}</h3>${rows.map(([name, seconds, baseline]) =>
        `<div class="labRow"><span>${name}</span>
        <div aria-hidden="true" class="labTrack"><i class="${baseline ? 'labControl' : ''}" style="width:${100 * seconds / max}%"></i><b style="left:${1000 / max}%"></b></div>
        <strong>${seconds.toFixed(3)} s</strong></div>`
      ).join('')}</section>`
    ).join('') +
    `<p class="labNote">${note} Each request returned 63.</p>`
  )
}

function laptopChart(key) {
  if (key === 'loading' || key === 'windows') return loaderChart(key === 'windows')
  const rows = laptopData.runs
  const cold = key === 'cold_s'
  const lower = cold || key === 'error'
  const max = key === 'checks' ? 20 : Math.max(...rows.map((r) => r[key]))
  const label = (v) => {
    if (cold) return v.toFixed(3) + ' s'
    if (key === 'checks') return v + '/20'
    if (key === 'error') return (100 * v).toFixed(5) + '%'
    if (key === 'accept_pct') return v.toFixed(2) + '%'
    return v.toFixed(2) + ' tok/s'
  }
  return (
    `<div class="labLegend"><span>${lower ? 'Lower' : 'Higher'} is better${cold ? ' · Tick at 10 seconds' : ''}</span><span>In run order</span></div>` +
    laptopGroups
      .map((title, i) => {
        const group = rows.slice(4 * i, 4 * i + 4).filter((r) => r[key] != null)
        if (!group.length) return ''
        return (
          `<section><h3>${title}</h3>` +
          group
            .map((r) => {
              const baseline = ['refA', 'refB2', 'baseQ', 'endQ', 'gpuEnd'].includes(r.id)
              return `<div class="labRow"><span>${laptopNames[r.id]}</span>
          <div aria-hidden="true" class="labTrack"><i class="${baseline ? 'labControl' : ''}" style="width:${(100 * r[key]) / max}%"></i>${cold ? `<b style="left:${1000 / max}%"></b>` : ''}</div><strong>${label(r[key])}</strong></div>`
            })
            .join('') +
          '</section>'
        )
      })
      .join('') +
    `<p class="labNote">${
      key === 'error'
        ? 'Squared projection residual relative to Q8 output energy over 1,024 held-out token IDs.'
        : key === 'checks'
          ? 'Only the four draft-weight runs included the 20 answer checks. The unchanged production service also scored 17/20 in a separate check.'
          : cold
            ? 'The clock includes the complete reply after unloading weights. The server stays running and filesystem caches stay intact.'
            : key === 'accept_pct'
              ? 'Accepted draft tokens divided by all proposals during the five deterministic workloads.'
              : key === 'sampled'
                ? 'Eight sampled requests per run. The last control overlapped compilation.'
                : 'Timed tokens divided by decode seconds. Each run has three requests per workload and 15 in the mixed result.'
    }</p>`
  )
}

function showLaptopStudy() {
  const { url, starts, mixed, sampled, runs } = laptopData
  main.innerHTML = `<a class="external" href="#benchmarks">Benchmark library</a>
    <div class="intro"><div><h1>Qwen4 35B on an RTX 4060 Laptop</h1>
    <p>Strata · Geode q4i · Core i9-14900HX · 64 GB RAM · 8 GB VRAM · 55 W · Dec 12, 2026</p></div>
    ${external(url + 'WINDOWS.md', 'Verification study')}</div>
    <div class="labFacts">
    <div><strong>${mixed.toFixed(2)} tok/s</strong><p>165 mixed requests · 11 runs</p></div>
    <div><strong>${sampled.toFixed(2)} tok/s</strong><p>88 sampled requests</p></div>
    <div><strong>${starts.filter((t) => t <= 10).length} of ${starts.length}</strong><p>Control replies within 10 s</p></div></div>
    <section class="card"><div class="tabletop"><h2>Compare runs</h2>
    ${select('labMetric', 'Measurement', Object.entries(laptopMetrics), 'windows')}</div>
    <div id="labChart" aria-live="polite">${laptopChart('windows')}</div></section>
    <article class="card prose archive"><h2>Did deferring setup just move the wait?</h2>
    <p>On demand, two of four replies met the 10-second target. The default missed all four. Both settings passed the same 17 checks. Mixed speed averaged 125.91 tok/s on demand and 126.34 tok/s by default.</p>
    <p>The first three replies cover a multiplication, a list of primes and a file edit. Each row also includes 15 mixed and eight sampled prompts. Run D overlapped compilation during sampling. The last two rows add 20 answer checks.</p>
    ${simpleTable(
      ['Run', 'First reply', 'First three', 'Mixed', 'Sampled', 'Checks'],
      laptopData.windows.filter((r) => r.first_three_s).map((r) => [
        external(url + 'results/windows/' + r.run + '.jsonl', r.run.slice(-1) + ' · ' + (r.profile === 'control' ? 'Control' : 'On demand')),
        Number(r.reply_s).toFixed(3) + ' s', Number(r.first_three_s).toFixed(3) + ' s',
        r.mixed + ' tok/s', r.sampled + ' tok/s', r.checks || 'Untested',
      ]),
    )}
    ${external(url + 'results/windows/runs.csv', 'Verification measurements in CSV')}
    <h2>What did the laptop keep in memory?</h2>
    <p>In the earlier storage study, the two controls with the expert file fully evicted both missed ten seconds. Keeping 16.88 GiB of weights in RAM let the launcher answer in ${laptopData.launch[1].toFixed(3)} seconds after unloading. This option stays off by default.</p>
    <p>The totals above include all eleven control runs, including one at 64.25 tok/s during heavy CPU activity. The first seven pooled to 127.06 mixed and 108.14 sampled tok/s. The fastest full run reached 132.86 tok/s.</p>
    ${external(url + 'LOADING.md', 'Storage study')} · ${external(url + 'results/loader/runs.csv', 'Loader measurements in CSV')}
    <h2>Does a stricter draft threshold help?</h2>
    <p>On 12 fresh prompts, each setting returned the faster answer six times. On 12 separate answer checks, three results changed. All three favored the higher threshold. The sample is too small to establish an accuracy gain.</p>
    ${simpleTable(
      ['Threshold', 'Decode', 'Generation time', 'Checks', 'Check time'],
      laptopData.validation.map((r) => [r.value, r.tok_s + ' tok/s', r.wall_s + ' s', r.checks, r.checks_wall_s + ' s']),
    )}
    ${external(url + 'results/loader/paired.csv', 'Paired checks in CSV')}</article>
    <article class="card prose archive"><h2>What changed in the draft model?</h2>
    <p>Training one Q4 projection reduced its error by about 22%. Both trained drafts took longer than 10 seconds to return a cold reply. The unchanged head kept its place. Each trained version ran once between two control runs on the same test binary.</p>
    ${simpleTable(
      ['Draft projection', 'Error', 'Acceptance', 'Passed', 'Missed checks'],
      runs
        .filter((r) => r.checks != null)
        .map((r) => [
          external(url + 'results/policy/' + r.id + '.jsonl', laptopNames[r.id]),
          (100 * r.error).toFixed(5) + '%',
          r.accept_pct.toFixed(2) + '%',
          r.checks + '/20',
          escapeHTML(r.misses.split(',').join(', ')),
        ]),
    )}
    <p>The headline counts pool all unmodified runs. The 21 starts include ten standalone tests. Gray bars show controls and initial fills. The lab compares settings within one engine, so its results stay separate from cross-engine scores.</p>
    ${external(url + 'DRAFTS.md', 'Draft study')} · ${external(url + 'results/policy/runs.csv', '12 draft and GPU runs in CSV')}</article>`
  $('#labMetric').addEventListener('change', (e) => {
    const k = e.target.value
    e.target.parentElement.querySelector('span').textContent = laptopMetrics[k]
    $('#labChart').innerHTML = laptopChart(k)
  })
}
