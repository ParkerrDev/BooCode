const measures = {
  wall: ['Wall time', 's', -1, 'Elapsed batch time.'],
  prompt: ['Prompt', 'tokens', 0, 'Total prompt tokens in this batch.'],
  generated: ['Generated', 'tokens', 0, 'Total generated tokens in this batch.'],
  rate: ['Throughput', 'tok/s', 1, 'Total output tokens across all clients per second.'],
  ttft: [
    'First token',
    'ms',
    -1,
    'Median time to first token (TTFT), including queue time when measured by the client.',
  ],
  itl: ['Inter-token', 'ms', -1, 'Median delay between streamed output tokens.'],
  tail: [
    'P99 latency',
    'ms',
    -1,
    'End-to-end duration at the 99th percentile. One percent of requests may take longer.',
  ],
  latency: ['Latency', 'ms', -1, 'Median time to finish a request.'],
  p95: ['P95 latency', 'ms', -1, 'End-to-end duration at the 95th percentile.'],
  tt99: ['P99 first token', 'ms', -1, '99th percentile time to first token.'],
  tt95: ['P95 first token', 'ms', -1, '95th percentile time to first token.'],
  tpot: [
    'Time per token',
    'ms',
    -1,
    'Median generation time per output token, excluding the first token.',
  ],
  meanIT: ['Mean token gap', 'ms', -1, 'Mean time between generated tokens.'],
  meanTT: ['Mean first token', 'ms', -1, 'Mean time to first token.'],
  start: [
    'Startup',
    's',
    -1,
    'Launch to healthy service, with reused compilation caches and a three-second poll interval.',
  ],
  cost: [
    'GPU cost',
    '$/1M',
    -1,
    'US dollars per million output tokens at $3.49 per GPU hour. Excludes idle time and non-GPU costs.',
  ],
  rps: ['Requests', 'req/s', 1, 'Completed requests per second.'],
  gen: ['Decode', 'tok/s', 1, 'Tokens generated per second in the generation phase.'],
  pre: ['Prefill', 'tok/s', 1, 'Prompt tokens processed per second before generation.'],
  gsm: ['GSM8K', '%', 1, 'Arithmetic accuracy on a 250-question subset.'],
  human: ['HumanEval', '%', 1, 'Coding accuracy on 164 tasks with greedy decoding.'],
  ctx: ['Context', 'k tokens', 1, 'Context configured for serving, with 2 GB of display headroom.'],
  success: ['Success', '%', 1, 'Share of requests completed successfully.'],
  input: ['Mean input', 'tokens', 0, 'Average prompt length.'],
  output: ['Mean output', 'tokens', 0, 'Average output length.'],
  n: ['Samples', 'runs', 0, 'Successful runs included in this cell.'],
}
const colors = {
  rapid: '#4452ee',
  omlx: '#08ac9c',
  rapidstudio: '#9163ed',
  lightllm: '#fa9a27',
  mlc: '#de5280',
  exllama3: '#13a997',
  transformers: '#d049a3',
  lmdeploy: '#1388b1',
  vllm: '#8b54ed',
  sglang: '#3566f4',
  'tensorrt-llm': '#08ae97',
  'llama.cpp': '#f69927',
  ollama: '#eb5782',
  'mlx-lm': '#135ded',
  lemonade: '#15ae92',
  inkling: '#5255ee',
  'mlx-vlm': '#0db5a3',
  azllm: '#5255ee',
  openjet: '#ef922c',
  ninfer: '#0bb5a0',
}
const unique = (values) => Array.from(new Set(values))
const geo = (arr) => Math.exp(arr.reduce((sum, n) => sum + Math.log(n), 0) / arr.length)
const levelsOf = (s) => unique(s.rows.map((r) => r.level))
function weightsFor(s, mode) {
  const profile = {
    Balanced: {},
    Interactive: { ttft: 4, meanTT: 4, itl: 2, tpot: 2, meanIT: 2, latency: 3, pre: 4, gen: 2 },
    Throughput: { rate: 7, gen: 3, pre: 2 },
    Quality: { gsm: 4, human: 4 },
  }
  return s.metrics.map((k) => profile[mode]?.[k] || 1)
}
function rank(s, level, weights) {
  const levels = level === 'all' ? levelsOf(s) : [level]
  const rows = s.rows.filter((r) => levels.includes(r.level))
  const total = weights.reduce((a, b) => a + b, 0)
  if (!total) throw Error('At least one metric must have weight')
  const reference = levels.map((l) =>
    Object.fromEntries(
      s.metrics.map((key) => {
        const values = rows.filter((r) => r.level === l).map((r) => r[key])
        return [key, (measures[key][2] > 0 ? Math.max : Math.min)(...values)]
      }),
    ),
  )
  return unique(rows.map((r) => r.id))
    .map((id) => {
      const runs = levels.map((l) => rows.find((r) => r.id === id && r.level === l))
      const metrics = {}
      for (const key of Object.keys(measures)) {
        if (runs.every((r) => r[key] > 0)) metrics[key] = geo(runs.map((r) => r[key]))
        else if (runs.length === 1 && runs[0][key] != null) metrics[key] = runs[0][key]
      }
      const ratios = s.metrics.map((key) =>
        geo(runs.map((r, i) => (r[key] / reference[i][key]) ** measures[key][2])),
      )
      const score =
        100 * Math.exp(ratios.reduce((log, v, i) => log + (Math.log(v) * weights[i]) / total, 0))
      return {
        ...catalog[id],
        runs,
        ratios,
        metrics,
        score,
        version: runs[0].version,
        format: runs[0].format,
      }
    })
    .sort((a, b) => b.score - a.score)
    .map((item, i) => ({ ...item, rank: i + 1 }))
}
function pareto(rows, x, y) {
  const dx = measures[x][2],
    dy = measures[y][2]
  return rows
    .filter(
      (a) =>
        !rows.some(
          (b) => dx * (b[x] - a[x]) >= 0 && dy * (b[y] - a[y]) >= 0 && (a[x] !== b[x] || a[y] !== b[y]),
        ),
    )
    .sort((a, b) => a[x] - b[x])
}
