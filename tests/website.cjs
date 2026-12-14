const fs = require('node:fs')
const {execFileSync} = require('node:child_process')
const path = require('node:path')
const {setTimeout: wait} = require('node:timers/promises')
const assert = require('node:assert/strict')
const [desk, site, folder, executablePath] = process.argv.slice(2)
const out = text => fs.appendFileSync(folder + '/run.log', text + '\n')
const ws = (action, argument) => execFileSync('agent-ws', [action, desk, argument], {timeout: 12000})

async function checkWidths(page) {
  await page.evaluate(() => { document.querySelectorAll('#upload-timing,#tool-timing,#sync-timing,#draft-timing,#naming-timing,#branch-timing,#retry-timing,#skill-timing,#countdown-timing,#editor-timing,#destination-timing,#delivery-timing,#agent-navigation').forEach(d => { d.open = true }) })
  for (const width of [320, 360, 375, 390, 428, 540, 551, 680, 766, 768, 900, 1024, 1200, 1440, 1600, 1920]) {
    await page.setViewportSize({width, height: 786})
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))))
    const result = await page.evaluate(() => {
      const section = document.querySelector('#speed')
      const elements = [section, ...section.querySelectorAll('.switch, select, .series, .plot, .trial-controls')]
      elements.push(...document.querySelectorAll('#upload-timing, .upload-samples, .upload-samples .series'))
      elements.push(...document.querySelectorAll('.phone-example, .phone-example button, .phone-example figure'))
      const bad = elements.filter(e => e.offsetWidth > 0 && e.scrollWidth > e.clientWidth + 1)
      for (const row of document.querySelectorAll('#naming-timing .series, #branch-timing .series, #retry-timing .series, #skill-timing .series, #countdown-timing .series, #editor-timing .series, #destination-timing .series, #delivery-timing .series, #composer-timing .series')) {
        const cells = [...row.children]
        if (cells.some(el => el.clientWidth && el.scrollWidth > el.clientWidth + 1)) bad.push(row)
        const boxes = cells.map(el => el.getBoundingClientRect())
        if (boxes.some((a, index) => boxes.slice(index + 1).some(b =>
          a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom))) bad.push(row)
      }
      return [document.documentElement.scrollWidth - document.documentElement.clientWidth, bad.map(e => [e.tagName, e.className, e.scrollWidth, e.clientWidth])]
    })
    assert.equal(result[0], 0, 'Overflow at page width ' + width)
    assert.deepEqual(result[1], [], 'Overflow at ' + width + ' ' + JSON.stringify(result))
  }
  await page.evaluate(() => { document.querySelectorAll('#upload-timing,#tool-timing,#sync-timing,#draft-timing,#naming-timing,#branch-timing,#retry-timing,#skill-timing,#countdown-timing,#editor-timing,#destination-timing,#delivery-timing,#agent-navigation').forEach(d => { d.open = false }) })
  out('16 widths passed')
}

async function checkTimings(page) {
  const times = JSON.parse(fs.readFileSync(path.join(path.dirname(site), 'measurements.json'))).checks.transfer.ms
  const {hosts, before} = JSON.parse(fs.readFileSync(path.join(path.dirname(site), 'tool-review.json')))
  await checkSamples(page, 'upload', times)
  await checkSamples(page, 'tool', ['linux', 'mac'].flatMap(k => [before[k].median_observed_ms, hosts[k].median_observed_ms]))
  const {runs} = JSON.parse(fs.readFileSync(path.join(path.dirname(site), 'sync.json')))
  await checkSamples(page, 'sync', runs.map(run => run.recovery_ms))
  const drafts = JSON.parse(fs.readFileSync(path.join(path.dirname(site), 'drafts.json')))
  const draftKeys = ['reconnect_ms', 'remove_ms', 'undo_ms', 'race_ms']
  const gateway = drafts.gateway_comparison.median_ms
  const draftMs = draftKeys.flatMap(k =>
    ['concurrent','sequential'].map(mode => drafts[mode].map(x => x[k]).sort((a,b) => a-b)[1]))
  const gatewayMs = ['primary','fallback','retry'].flatMap(k => [gateway.previous[k],gateway.current[k]])
  await checkSamples(page, 'draft', [...draftMs,...gatewayMs])
  const lessons = JSON.parse(fs.readFileSync(path.join(path.dirname(site), 'learning.json'))).runs
  const phases = ['approve_ms','second_turn_ms','replay_ms']
  await checkSamples(page, 'learning', phases.flatMap(key => ['linux','mac'].map(host => {
    const times = [...lessons[host][key]].sort((a,b) => a-b)
    return (times[9] + times[10])/2
  })))
  const naming = JSON.parse(fs.readFileSync(path.join(path.dirname(site), 'naming.json')))
  const costs = ['model','consult','suggest','direct'].map(method =>
    naming.live.comparison.map(r => r[method].ms).sort((a,b) => a-b)[4])
  const nameTrials = ['selection_ms','dispatch_ms'].flatMap(k => ['linux','mac'].map(host => {
    const times = [...naming.runs[host].samples[k]].sort((a,b) => a-b)
    return (times[89] + times[90])/2
  }))
  await checkSamples(page, 'naming', [...costs, ...nameTrials])
  const branches = JSON.parse(fs.readFileSync(path.join(path.dirname(site), 'branches.json')))
  const rows = branches.runs.flatMap(r => r.phases.flatMap(p => p.results))
  const timesFor = column => {
    const samples = rows.map(column).sort((a,b) => a-b)
    return (samples[11]+samples[12])/2
  }
  await checkSamples(page, 'branch', [
    rows.filter(row => row.model.text === row.expected).length,
    rows.filter(row => row.action.text === row.expected).length,
    timesFor(row => row.model.ms), timesFor(row => row.action.reviewed_ms),
    timesFor(row => row.action.ms)
  ])
  const skillScores = ['skill-transfer-first.json', 'skill-transfer.json', 'skill-transfer-third.json', 'skill-transfer-fourth.json', 'skill-transfer-fifth.json'].flatMap(file => {
    const skills = JSON.parse(fs.readFileSync(path.join(path.dirname(site), file)))
    const heldOut = skills.runs.flatMap(run => run.phases.flatMap(phase => phase.trials))
    assert.equal(heldOut.length, 18)
    return ['plain','written','learned'].map(key =>
      heldOut.filter(trial => trial[key].text === trial.expected).length)
  })
  const comparison = JSON.parse(fs.readFileSync(path.join(path.dirname(site), 'skill-comparison.json')))
  const byBuild = ['before', 'release'].map(stage => comparison.filter(r => r.stage === stage)
    .flatMap(r => [r.skill_transfer, r.skill_changes])
    .flatMap(suite => suite.runs.flatMap(run => run.phases.flatMap(p => p.trials))))
  const answers = byBuild.flatMap(trials => {
    assert.equal(trials.length, 72)
    return ['plain', 'written', 'learned'].map(k => trials.filter(t => t[k].text === t.expected).length)
  })
  const inputs = byBuild.map(trials => trials.reduce((sum, t) => sum + t.learned.input_tokens, 0))
  await checkSamples(page, 'skill', [...answers, ...inputs, ...skillScores])
  const interrupted = JSON.parse(fs.readFileSync(path.join(path.dirname(site), 'countdown.json')))
  const escape = JSON.parse(fs.readFileSync(path.join(path.dirname(site), 'escape-draft.json')))
  const editors = JSON.parse(fs.readFileSync(path.join(path.dirname(site), 'draft-restarts.json')))
  await checkSamples(page, 'countdown', [
    ...['before', 'release'].map(key => Object.values(escape[key]).filter(trial => trial.finished).length),
    ...['before', 'release'].map(key => interrupted[key].filter(trial => trial.recovered).length)
  ])
  await checkSamples(page, 'editor', ['before', 'release', 'retry'].map(key =>
    Object.values(editors[key]).filter(t => t.cleared && t.saved && t.editable).length))
  const changed = JSON.parse(fs.readFileSync(path.join(path.dirname(site), 'first-send.json')))
  await checkSamples(page, 'destination', ['before', 'release'].map(stage =>
    Object.values(changed[stage]).flatMap(host => Object.values(host))
      .filter(test => test.draft_restored && !test.messages && !test.prompts && !test.provider_calls).length))
  const {clients} = JSON.parse(fs.readFileSync(path.join(path.dirname(site), 'phone-delivery.json')))
  await checkSamples(page, 'delivery', ['ack_us', 'rejected_us'].flatMap(metric =>
    ['linux', 'mac'].map(host => {
      const times = clients[host].trials.map(row => row[metric]).sort((a,b) => a-b)
      assert.equal(times.length, 20)
      return (times[9] + times[10]) / 2000
    })))
  const paired = JSON.parse(fs.readFileSync(path.join(path.dirname(site), 'retry-paired.json')))
  const retryRuns = ['before', 'linux'].map(key =>
    paired.groups.flat().map(row => row[key][2]).filter(ms => ms !== null).sort((a,b) => a-b))
  assert.ok(retryRuns.every(series => series.length === 492))
  await checkSamples(page, 'retry', [
    ...retryRuns.map(series => (series[245] + series[246]) / 2000),
    ...retryRuns.map(series => series[Math.ceil(0.95 * series.length) - 1] / 1000)
  ])
}

async function checkSamples(page, name, samples) {
  const panel = page.locator('#' + name + '-timing')
  for (const width of [390, 1390]) {
    await page.setViewportSize({width, height: 786})
    const summary = panel.locator('summary')
    await summary.focus()
    ws('key', 'Return')
    await panel.locator('progress').first().waitFor({timeout: 3000})
    const rows = await panel.locator('progress').evaluateAll(items =>
      items.map(item => [item.value, item.getBoundingClientRect().width > 60]))
    assert.deepEqual(rows, samples.map(t => [t, true]))
    await panel.evaluate(node => node.scrollIntoView({block:'center', behavior:'instant'}))
    await wait(200)
    ws('shot', folder + '/' + name + '-' + width + '.png')
    ws('key', 'Return')
    await panel.locator('progress').first().waitFor({state: 'hidden', timeout: 3000})
  }
  out(name + ' chart values, keyboard and layout passed on mobile and desktop')
}

async function checkBars(page, group, stat, selector = '#speed [data-timing]:not([hidden])', expected = 12) {
  const count = await page.evaluate(([g, s, query]) => {
    const panel = document.querySelector(query)
    const controls = panel.closest('[data-timing]')
    for (const [id, value] of [['trial-group', g], ['trial-stat', s]]) {
      const control = controls.querySelector('[id$="' + id + '"]')
      control.value = String(value)
      control.dispatchEvent(new Event('change', {bubbles: true}))
    }
    const deltas = panel.querySelectorAll('[data-delta]')
    if (panel.hasAttribute('data-composer') && deltas.length !== 4) throw Error('Expected four comparisons')
    for (const label of deltas) {
      const plot = panel.querySelector('[data-metric="' + label.dataset.delta + '"]')
      const [p3, reference] = [...plot.querySelectorAll('progress')].map(bar => bar.value)
      const difference = 100 * (p3 / reference - 1)
      const value = label.textContent
      let amount = String(Math.round(Math.abs(difference)))
      if (amount === '0') amount = '<1'
      if (amount === '100' && Math.abs(difference) < 100) amount = '>99'
      const text = p3 === reference ? 'Equal' : !reference ? 'Unavailable'
        : amount + (p3 < reference ? '% less' : '% more')
      if (text !== value || label.classList.contains('lower') !== (p3 < reference)) {
        throw Error('Incorrect comparison for ' + label.dataset.delta + ' ' + difference + ' ' + value)
      }
    }
    const panels = panel.querySelectorAll('.plot')
    let count = 0
    for (const panel of panels) {
      const bars = [...panel.querySelectorAll('progress')]
      const wanted = bars.map(bar => Number(bar.dataset.trials.split(',')[g * 2 + s]))
      for (const [i, bar] of bars.entries()) {
        if (bar.max !== (Math.max(...wanted) || 1) || bar.value !== wanted[i]) {
          throw Error('Incorrect scale or value for ' + bar.outerHTML)
        }
        const label = bar.previousElementSibling.textContent
        const value = Number(label.replaceAll(',', '').replace(/[^0-9.]+/g, ''))
        if (Math.abs(value - wanted[i]) > .5001 / (10 ** Number(bar.dataset.digits)) || bar.getAttribute('aria-valuetext') !== label) {
          throw Error('Incorrect label ' + label)
        }
        count++
      }
    }
    return count
  }, [group, stat, selector])
  assert.equal(count, expected)
}

async function checkRequests(page) {
  await page.locator('[aria-controls=selector]').click()
  const review = page.locator('#request-review')
  await review.locator('summary').click()
  const results = JSON.parse(fs.readFileSync(path.join(path.dirname(site), 'action-requests.json')))
  const all = key => Object.values(results[key].trials).flat()
  const before = all('before')
  const cases = all('linux').map((row, i) => [row.prompt, before[i].result, row.result])
  const options = ['added', 'kept', 'skipped']
  const grouped = [cases.filter(([,a,b]) => !a && b), cases.filter(([,a]) => a), cases.filter(([,a,b]) => !a && !b)]
  assert.deepEqual(grouped.map(rows => rows.length), [34,48,82])
  for (const width of [320,1390]) {
    await page.setViewportSize({width, height: 790})
    for (const [i, option] of options.entries()) {
      await review.locator('select').selectOption(option)
      const displayed = await review.evaluate(root => {
        const button = root.querySelector('#request-next')
        const back = root.querySelector('#request-back')
        const value = id => root.querySelector('#request-' + id).textContent
        if (!back.disabled) throw Error('First question should start with Back disabled')
        const rows = []
        for (let j = 0; j < 164; j++) {
          rows.push([value('question'), value('old'), value('now')])
          if (root.scrollWidth > root.clientWidth + 1) throw Error('Request overflow')
          if (button.disabled) break
          button.click()
        }
        back.click()
        return [rows, value('number')]
      })
      assert.deepEqual(displayed[0], grouped[i].map(row => row.map(cell => cell ?? 'Skipped')))
      assert.equal(displayed[1], (grouped[i].length - 1) + ' / ' + grouped[i].length)
    }
    await review.locator('select').selectOption('added')
    await review.locator('#request-next').focus()
    ws('key', 'Return')
    await page.waitForFunction(() => document.querySelector('#request-number').textContent === '2 / 34', null, {timeout:2500})
    await review.locator('.request-view').evaluate(el => el.scrollIntoView({block:'center', behavior:'instant'}))
    await wait(300)
    ws('shot', folder + '/requests-' + width + '.png')
  }
  await review.locator('summary').click()
  out('All 164 requests matched saved answers at two widths, including skips and keyboard controls')
}

async function checkComposers(page) {
  const timing = page.locator('#composer-timing')
  await page.locator('[aria-controls=composer-timing]').click()
  await checkWidths(page)
  const choices = timing.locator('#composer-choice')
  const panels = await timing.locator('[data-composer]').evaluateAll(items => items.map(panel => panel.id))
  assert.ok(panels.length)
  for (const width of [320, 1390]) {
    await page.setViewportSize({width, height: 790})
    for (const id of panels) {
      if (panels.length > 1) await choices.selectOption(id)
      const current = timing.locator('[data-composer]:not([hidden])')
      assert.equal(await current.count(), 1)
      assert.equal(await current.getAttribute('id'), id)
      assert.ok(await current.isVisible())
      for (const group of [0, 1, 2]) {
        for (const stat of [0, 1]) await checkBars(page, group, stat, '#' + id, 20)
      }
      const clipped = await current.evaluate(panel => [panel, ...panel.querySelectorAll('.series, select, .plot, .edit-deltas, dd')]
        .some(element => element.scrollWidth > element.clientWidth + 1))
      assert.equal(clipped, false, id + ' at ' + width)
    }
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))))
    await timing.evaluate(element => {
      element.scrollIntoView({behavior: 'instant', block: 'start'})
      window.scrollBy({top: -100, behavior: 'instant'})
    })
    await wait(450)
    const location = await timing.locator('.trial-controls').boundingBox()
    assert.ok(location.y >= 65 && location.y < 325, 'Editing controls outside the capture')
    ws('shot', folder + '/editing-' + width + '.png')
  }
  await page.locator('[aria-controls=desktop-input]').click()
  out(panels.length + ' desktop comparisons verified at 320 and 1390 px')
}

async function capture(page, name, width) {
  await page.setViewportSize({width, height: 790})
  await page.evaluate(() => {
    document.querySelector('#speed > .switch').scrollIntoView({block: 'start'})
    window.scrollBy(0, -84)
  })
  await wait(450)
  ws('shot', folder + '/' + name + '.png')
}

async function checkPicks(page) {
  const example = page.locator('#pick-example')
  const yes = page.locator('#pick-yes')
  const rate = () => page.locator('#pick-rate').textContent()
  const stats = () => page.locator('#pick-stats').textContent()
  assert.equal(await rate(), '71%')
  for (const width of [320, 1390]) {
    await page.setViewportSize({width, height: 790})
    await page.locator('#pick-reset').click()
    assert.equal(await rate(), '0 / 5')
    await page.locator('#pick-no').click()
    await yes.focus()
    for (let i = 0; i < 3; ++i) await page.keyboard.press('Enter')
    assert.equal(await rate(), '4 / 5')
    await page.keyboard.press('Space')
    assert.equal(await rate(), '71%')
    assert.equal(await stats(), '4 picks · 1 skip')
    await example.evaluate(element => element.scrollIntoView({behavior: 'instant', block: 'center'}))
    await wait(300)
    ws('shot', folder + '/picks-' + width + '.png')
    await page.locator('#pick-no').click()
    assert.equal(await rate(), '63%')
    await example.evaluate(el => {
      const skip = el.querySelector('#pick-no')
      for (let i = 0; i < 64; ++i) skip.click()
    })
    assert.equal(await rate(), '2%')
    assert.equal(await stats(), '0 picks · 64 skips')
    assert.equal(await example.locator('i.skipped').count(), 64)
    assert.equal(await example.evaluate(el => el.scrollWidth > el.clientWidth + 1), false)
    await yes.click()
    assert.equal(await stats(), '1 pick · 63 skips')
    assert.equal(await example.locator('i.picked').count(), 1)
  }
  out('Action choices matched the CLI at five picks or skips, ties and the 64-choice limit')
  const study = page.locator('#pick-study')
  await study.locator('summary').click()
  const series = JSON.parse(await page.locator('#pick-data').textContent())
  for (const width of [320, 1390]) {
    await page.setViewportSize({width, height: 790})
    for (const [name, [current, recent, scores]] of Object.entries(series)) {
      await study.locator('select').selectOption(name)
      const shown = await study.locator('dd').allTextContents()
      assert.deepEqual(shown, [0,2,1,3].map(i => scores[i].toFixed(4)))
      const paths = await study.locator('polyline').evaluateAll(nodes => nodes.map(line =>
        Array.from(line.points, p => Math.round(100 - p.y / 1.56))))
      assert.deepEqual(paths, [recent, current])
      // A vertical path has zero width even with a visible stroke.
      const marker = await study.locator('#pick-shift').evaluate(line =>
        getComputedStyle(line).stroke !== 'none' && line.getBoundingClientRect().height > 0)
      assert.equal(marker, name === 'switch')
      assert.equal(await study.evaluate(el => el.scrollWidth > el.clientWidth + 1), false)
    }
    await study.evaluate(el => el.scrollIntoView({behavior: 'instant', block: 'center'}))
    await wait(300)
    ws('shot', folder + '/predictions-' + width + '.png')
  }
  await study.locator('summary').click()
  out('Pick error scores and both lines verified for all five patterns at two widths')
}

async function checkAction(page) {
  await page.evaluate(() => document.querySelector('#note').focus())
  ws('key', 'ctrl+a')
  ws('type', 'Boo can count again')
  await page.waitForFunction(() => document.querySelector('#note').value === 'Boo can count again',
    null, {timeout: 2500})
  const counts = await page.evaluate(() => {
    const note = document.querySelector('#note')
    return [note.value, 'one', '   ', 'a\u2002b\u00a0c'].map(text => {
      note.value = text
      note.dispatchEvent(new Event('input', {bubbles: true}))
      return [document.querySelector('output[for=note]').value, document.querySelector('#count').textContent]
    })
  })
  assert.deepEqual(counts, ['4 words', '1 word', '0 words', '3 words'].map(label => [label, label]))
  out('Note and learning diagram match for typing, empty input and Unicode spaces')
  const phrase = page.locator('#name-phrase')
  const names = page.locator('#name-preview b')
  await phrase.fill('Save Café 2')
  assert.deepEqual(await names.allTextContents(), ['fix/save-café-2','save_café_2.md','saveCafé2'])
  await phrase.fill('2 Versions')
  assert.equal(await names.last().textContent(), 'Start with a letter')
  await phrase.fill('../home')
  assert.deepEqual(await names.allTextContents(), Array(3).fill('Try a short phrase'))
  await phrase.fill('Improve Search')
  for (const width of [320, 390, 1390]) {
    await page.setViewportSize({width, height: 786})
    const block = page.locator('#name-demo')
    await block.evaluate(el => el.scrollIntoView({block:'center',behavior:'instant'}))
    await wait(220)
    assert(await block.evaluate(el => el.clientWidth >= el.scrollWidth))
    ws('shot', folder + '/convention-' + width + '.png')
  }
  out('Naming examples handle accents, numbers and invalid input')
  const examples = JSON.parse(fs.readFileSync(path.join(path.dirname(site), 'branches.json')))
  const [original, revised] = examples.runs[0].phases
  await page.locator('button[aria-controls="name-demo"]').focus()
  ws('key', 'Right')
  const field = page.locator('#issue-phrase')
  await field.waitFor({timeout: 2000})
  const preview = page.locator('#issue-preview b')
  for (const [i, row] of original.results.entries()) {
    await field.fill(row.phrase)
    assert.deepEqual(await preview.allTextContents(), [row.expected, revised.results[i].expected])
    assert.deepEqual(await preview.locator('mark').allTextContents(), Array(2).fill(row.phrase.split(' ')[0]))
  }
  for (const row of original.skipped) {
    await field.fill(row.phrase)
    assert(await page.locator('#issue-hint').isVisible(), row.phrase)
    assert.deepEqual(await preview.allTextContents(), ['', ''])
  }
  await field.fill('P3-007 Retry API')
  for (const width of [320, 390, 1390]) {
    await page.setViewportSize({width, height: 786})
    const studio = page.locator('.name-studio')
    await studio.evaluate(el => el.scrollIntoView({block:'center',behavior:'instant'}))
    await wait(180)
    assert(await studio.evaluate(el => el.clientWidth >= el.scrollWidth))
    ws('shot', folder + '/issue-' + width + '.png')
  }
  await page.locator('button[aria-controls="issue-demo"]').focus()
  ws('key', 'Right')
  const title = page.locator('#title-phrase')
  await title.waitFor({timeout: 2000})
  const titles = JSON.parse(fs.readFileSync(path.join(path.dirname(site), 'titles.json')))
  const [first, second] = titles.runs[0].phases
  const lines = page.locator('#title-preview b')
  for (const [i, row] of first.results.entries()) {
    await title.fill(row.phrase)
    assert.deepEqual(await lines.allTextContents(), [row.expected, second.results[i].expected])
    assert.deepEqual(await lines.locator('mark').allTextContents(), Array(2).fill(row.phrase.split(' ')[0]))
  }
  for (const prompt of first.skipped) {
    await title.fill(prompt)
    assert(await page.locator('#title-hint').isVisible(), prompt)
    assert.deepEqual(await lines.allTextContents(), ['', ''])
  }
  await title.fill('P3-007 retry API')
  for (const width of [320, 390, 1390]) {
    await page.setViewportSize({width, height: 786})
    const studio = page.locator('.name-studio')
    await studio.evaluate(el => el.scrollIntoView({block:'center',behavior:'instant'}))
    await wait(180)
    assert(await studio.evaluate(el => el.clientWidth >= el.scrollWidth))
    ws('shot', folder + '/title-' + width + '.png')
  }
  await page.locator('button[aria-controls="title-demo"]').focus()
  ws('key', 'Left')
  await field.waitFor({timeout: 2000})
  assert.equal(await field.inputValue(), 'P3-007 Retry API')
  out('Release title examples matched both rules and rejected ambiguous inputs')
  ws('key', 'Left')
  await phrase.waitFor({timeout: 2000})
  assert.equal(await phrase.inputValue(), 'Improve Search')
  out('Issue branch previews matched both learned formats and cleared every skipped case')
}

async function checkPhoneExample(page, id, prefix, states, position) {
  const panel = page.locator('#' + id)
  await page.locator(`a[href="#${id}"]`).click()
  await panel.waitFor({state: 'visible'})
  const restart = panel.locator(`button[aria-controls="${prefix}-${states.at(-1)}"]`)
  assert.equal(await restart.getAttribute('aria-pressed'), 'true')
  for (const width of [320, 390, 1390]) {
    await page.setViewportSize({width, height: 790})
    await restart.click()
    for (const expected of states) {
      await page.keyboard.press('ArrowLeft')
      const selected = panel.locator('button[aria-pressed=true]')
      assert.equal(await selected.getAttribute('aria-controls'), prefix + '-' + expected)
      assert.ok(await selected.evaluate(el => el === document.activeElement && el.clientHeight >= 44))
      const shot = panel.locator('figure:visible img')
      assert.equal(await shot.getAttribute('src'), 'images/' + prefix + '-' + expected + '.png')
      await panel.evaluate(el => el.scrollIntoView({block: 'center'}))
      await shot.evaluate(el => el.decode())
      assert.ok(await shot.evaluate((el, pos) => el.naturalWidth === 1320 && el.naturalHeight === 2868
        && getComputedStyle(el).objectPosition === pos && el.clientWidth <= 440, position))
      if (expected === 'photos' || expected === 'stopped') {
        await wait(160)
        ws('shot', folder + '/' + id + '-' + width + '.png')
      }
    }
  }
  await panel.locator('..').locator('summary').click()
  out(id + ' screenshots, feature link and keyboard navigation at 320, 390 and 1390')
}

async function checkUndo(page) {
  const panel = page.locator('#undo-example')
  const next = panel.locator('.undo-next')
  const draft = panel.locator('textarea')
  const phase = () => panel.getAttribute('data-phase')
  const sample = '  Desk lights 👋\nWrong thread  '
  await page.locator('a[href="#undo-example"]').click()
  await draft.fill(sample)
  await draft.press('Enter')
  assert.equal(await phase(), 'queued')
  await draft.press('Escape')
  assert.equal(await phase(), 'restored')
  await draft.press('Escape')
  assert.equal(await phase(), 'restored')
  assert.equal(await draft.inputValue(), sample)
  assert.ok(await draft.evaluate(el => el === document.activeElement && !el.readOnly))
  await panel.locator('.undo-answer').filter({hasText: 'scroll inside'}).waitFor({timeout: 5000})
  assert.equal(await phase(), 'restored')
  for (const width of [320, 390, 1390]) {
    await page.setViewportSize({width, height: 790})
    await next.click()
    assert.equal(await phase(), 'held')
    await panel.locator('.undo-chat').evaluate(el => el.scrollIntoView({block: 'center'}))
    await wait(180)
    assert.ok(await panel.evaluate(el => [...el.querySelectorAll('button, .undo-controls, .undo-chat')]
      .every(node => node.scrollWidth <= node.clientWidth + 1)))
    ws('shot', folder + '/undo-' + width + '.png')
    await next.click()
    assert.equal(await phase(), 'restored')
    assert.equal(await draft.inputValue(), sample)
  }
  await next.click()
  await page.locator('#countdown-timing summary').click()
  await page.locator('#undo-example[data-phase=restored]').waitFor({state:'attached', timeout: 2000})
  await page.locator('#countdown-timing summary').click()
  await next.click()
  await panel.locator('.undo-skip').click()
  assert.equal(await phase(), 'sent')
  await next.click()
  assert.equal(await phase(), 'branch')
  assert.ok(await draft.isHidden())
  await next.click()
  assert.equal(await draft.inputValue(), sample)
  await next.click()
  await page.locator('#undo-example[data-phase=held]').waitFor({timeout: 5000})
  await next.evaluate(button => button.dispatchEvent(new PointerEvent('pointerdown')))
  await page.locator('#undo-example[data-phase=sent]').waitFor({timeout: 5000})
  await next.evaluate(button => button.dispatchEvent(new MouseEvent('click', {detail:1})))
  assert.equal(await phase(), 'sent')
  await page.locator('#countdown-timing summary').click()
  out('Undo kept the draft during the reply, countdown, collapse and replay at 320, 390 and 1390')
}

async function checkLesson(page, origin) {
  await page.goto(origin + '/docs.html#example', {waitUntil: 'load'})
  const lesson = page.locator('#lesson')
  const next = lesson.locator('#lesson-next')
  const reset = lesson.locator('#lesson-reset')
  const input = lesson.locator('input')
  const read = () => lesson.locator('[role=status]').textContent()
  const rename = lesson.locator('#lesson-rename')
  const undo = lesson.locator('#lesson-undo')
  const draft = () => lesson.locator('#lesson-request b').textContent()
  for (const width of [320, 390, 1390]) {
    await page.setViewportSize({width, height: 796})
    await reset.click()
    await input.fill('Wrong count')
    await next.click()
    assert.match(await read(), /Learning stopped/)
    await reset.click()
    await next.click()
    await reset.click()
    assert.match(await read(), /Automatic checks stopped/)
    await next.click()
    assert.equal(await reset.textContent(), 'Stop learning')
    await next.focus()
    ws('key', 'Return')
    await page.waitForSelector('#lesson-next:text("Run locally")', {timeout: 3000})
    await next.click()
    assert.match(await read(), /^5 words .*0 model tokens/)
    await input.fill('Boo\u2002learned')
    await next.click()
    assert.match(await read(), /^2 words .*0 model tokens/)
    await rename.click()
    assert.equal(await draft(), 'release.md')
    await next.click()
    assert.match(await read(), /release.md was missing/)
    assert.equal(await next.textContent(), 'Update draft')
    await rename.click()
    assert.equal(await next.textContent(), 'Retry locally')
    await next.click()
    assert.match(await read(), /^2 words .*0 model tokens/)
    await rename.click()
    assert.equal(await next.textContent(), 'Run locally')
    await next.click()
    await next.click()
    assert.match(await read(), /^Draft updated/)
    assert.equal(await draft(), 'notes.md')
    await undo.click()
    assert.equal(await draft(), 'release.md')
    assert.equal(await next.textContent(), 'Update draft')
    await undo.focus()
    await page.keyboard.press('Enter')
    assert.equal(await draft(), 'notes.md')
    assert.equal(await next.textContent(), 'Run locally')
    assert.match(await read(), /No count ran/)
    await next.click()
    assert.match(await read(), /^2 words .*0 model tokens/)
    assert.ok(await lesson.evaluate(el => el.scrollWidth <= el.clientWidth && el.getBoundingClientRect().right <= innerWidth))
    await lesson.evaluate(el => el.scrollIntoView({block: 'center', behavior: 'instant'}))
    await wait(240)
    ws('shot', folder + '/lesson-' + width + '.png')
  }
  await reset.click()
  assert.ok(await rename.isHidden() && await undo.isHidden())
  out('Interactive lesson, refusal, stop, missing file, retry, undo, redo and local replay at 320, 390 and 1390')
}

async function checkPortrait(page, width) {
  await page.setViewportSize({width, height: 790})
  await page.evaluate(() => window.scrollTo({top: 0, behavior: 'instant'}))
  await page.waitForSelector('.boo[style]', {timeout: 3000})
  await page.emulateMedia({reducedMotion: 'no-preference'})
  await page.waitForSelector('.art.live .cloud:enabled', {timeout: 4000})
  const result = await page.evaluate(async () => {
    const scene = document.querySelector('.scene')
    const boo = scene.querySelector('.boo')
    const art = scene.querySelector('.art')
    const poses = new Set(), turns = new Set()
    const start = scene.getBoundingClientRect().top + scrollY
    const bottom = start + scene.offsetHeight
    for (let top = Math.max(0, start - innerHeight); top < bottom; top += 12) {
      window.scrollTo({top, behavior: 'instant'})
      await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))
      if (+boo.style.opacity > .9) poses.add(boo.style.backgroundPosition)
      if (+boo.style.opacity > .9 && boo.dataset.turn) turns.add(+boo.dataset.turn)
      if (boo.style.opacity === '0' && !art.inert) break
    }
    const turn = [...turns]
    return {poses: poses.size, exposed: boo.style.opacity === '0' && art.style.opacity === '1',
      smooth: turn.filter(t => Math.abs(t - Math.round(t)) > .1).length >= 4, front: Math.min(...turn) < .05, profile: Math.max(...turn) === 3}
  })
  assert.deepEqual(result, {poses: 4, exposed: true, smooth: true, front: true, profile: true},
    'Portrait at ' + width + ' ' + JSON.stringify(result))
  // The lids cover the eye: the eye region changes and turns paler when held shut.
  const lids = await page.evaluate(() => {
    const boo = document.querySelector('.boo')
    const canvas = boo.querySelector('canvas')
    const probe = document.createElement('canvas')
    probe.width = probe.height = 64
    const ctx = probe.getContext('2d', {willReadFrequently: true})
    const eye = () => {
      ctx.drawImage(canvas, canvas.width * 190 / 627, canvas.height * 157 / 627,
        canvas.width * 30 / 627, canvas.height * 30 / 627, 0, 0, 64, 64)
      const data = ctx.getImageData(16, 16, 32, 32).data
      let sum = 0
      for (let i = 0; i < data.length; i += 4) sum += data[i] + data[i + 1] + data[i + 2]
      return sum / (data.length / 4) / 3
    }
    boo.head.blinking(false)
    boo.head.hold(3, 0)
    const open = eye()
    boo.head.hold(3, 1)
    const shut = eye()
    boo.head.hold(3, 0)
    boo.head.blinking(true)
    return {open, shut}
  })
  assert.ok(lids.shut > lids.open + 25, 'Blink at ' + width + ' ' + JSON.stringify(lids))
  await page.evaluate(() => document.querySelector('.cloud').focus())
  ws('key', 'Return')
  await wait(250)
  ws('shot', folder + '/brain-' + width + '.png')
  await page.emulateMedia({reducedMotion: 'reduce'})
  await page.waitForSelector('.art:not(.live) .cloud:disabled', {timeout: 3000})
  await page.waitForFunction(() => document.querySelector('.boo').style.opacity === '1', null, {timeout: 2000})
  await page.waitForFunction(() => document.querySelector('.boo').dataset.turn === '3.000', null, {timeout: 2000})
  await wait(1500)
  assert.equal(await page.evaluate(() => document.querySelector('.boo').dataset.blink), '0.00')
  out('Continuous head turn, blink, reveal, keyboard activation and reduced motion at ' + width)
}

async function checkVersus(page) {
  const data = JSON.parse(fs.readFileSync(path.join(path.dirname(site), 'comparison.json')))
  const expected = []
  for (const [metric, tools] of Object.entries(data.results)) {
    for (const [tool, entry] of Object.entries(tools)) {
      if (typeof entry === 'number') expected.push([metric, tool, entry / 2 ** 20])
      else if ('median' in entry) expected.push([metric, tool, metric.endsWith('_kib') ? entry.median / 1024 : entry.median])
      else expected.push([metric, tool, entry.status])
    }
  }
  for (const width of [390, 1390]) {
    await page.setViewportSize({width, height: 786})
    const rows = await page.evaluate(() => [...document.querySelectorAll('#versus .plot .series')].map(row => {
      const plot = row.closest('.plot')
      const bar = row.querySelector('i')
      return {metric: plot.dataset.metric, tool: row.dataset.tool, value: row.dataset.value,
        label: row.querySelector('b').textContent,
        bar: bar ? getComputedStyle(bar, '::before').width : null, track: bar ? bar.clientWidth : 0,
        fits: row.scrollWidth <= row.clientWidth + 1}
    }))
    const shown = new Map(rows.map(row => [row.metric + ' ' + row.tool, row]))
    for (const [metric, tool, value] of expected) {
      if (metric === 'first_token_ms') continue
      const row = shown.get(metric + ' ' + tool)
      assert.ok(row, 'Missing comparison row ' + metric + ' ' + tool)
      assert.ok(row.fits, 'Comparison row overflows at ' + width + ' ' + metric + ' ' + tool)
      if (typeof value === 'string') {
        assert.equal(row.value, undefined, metric + ' ' + tool + ' must not show a number')
        assert.equal(row.label, value === 'not measured' ? 'Not measured' : row.label)
        assert.match(row.label, /^(Not measured|No terminal app|No desktop app)$/)
      } else {
        assert.ok(Math.abs(+row.value - value) < .001, metric + ' ' + tool + ' shows ' + row.value + ', data gives ' + value)
        const top = Math.max(...expected.filter(e => e[0] === metric && typeof e[2] === 'number').map(e => e[2]))
        assert.ok(Math.abs(parseFloat(row.bar) - Math.max(3, row.track * value / top)) < 1.5, 'Bar length ' + metric + ' ' + tool)
      }
    }
    assert.equal(rows.length, expected.filter(e => e[0] !== 'first_token_ms').length)
    assert.ok(expected.filter(e => e[0] === 'first_token_ms').every(e => e[2] === 'not measured'))
    assert.match(await page.locator('#versus .scope').textContent(), /first token .* not measured/)
    assert.equal(await page.locator('#versus a[href="comparison.json"]').count(), 1)
    await page.locator('#versus').scrollIntoViewIfNeeded()
    await wait(150)
    ws('shot', folder + '/versus-' + width + '.png')
  }
  const text = JSON.stringify(data)
  assert.ok(!/\/home\/|aphunt|strixy/.test(text), 'Comparison data names a private path or host')
  out('Four-tool comparison matches comparison.json at 390 and 1390')
}

async function checkSoftware(page) {
  const backend = await page.evaluate(() => {
    const canvas = document.querySelector('.cloud canvas')
    const gl = canvas.getContext('webgl2')
    if (gl) return 'WebGL'
    return canvas.getContext('2d') ? 'software' : 'none'
  })
  assert.notEqual(backend, 'none')
  await page.evaluate(() => {
    window.scrollTo({top: 0, behavior: 'instant'})
    const canvas = document.querySelector('.cloud canvas')
    if (canvas.getContext('webgl2')) {
      canvas.dispatchEvent(new Event('webglcontextlost', {cancelable: true}))
    }
  })
  await page.emulateMedia({reducedMotion: 'no-preference'})
  await page.waitForSelector('.art.live .cloud:enabled', {timeout: 4000})
  await page.waitForFunction(() => {
    const canvas = document.querySelector('.cloud canvas')
    const pixels = canvas.getContext('2d')?.getImageData(0, 0, canvas.width, canvas.height).data
    return pixels?.some((byte, i) => i % 4 === 0 && byte > 64)
  }, null, {timeout: 3500})
  out(backend + ' initially, visible software rendering verified')
}

async function check() {
  const {chromium} = require(require.resolve('playwright-core', {
    paths: [__dirname, '/usr/lib/node_modules/@playwright/cli']
  }))
  const display = JSON.parse(execFileSync('agent-ws', ['desks', '--json'], {encoding: 'utf8'}))
    .find(d => d.name === desk)?.wayland_display
  assert.ok(display && display === process.env.WAYLAND_DISPLAY, 'Expected an isolated agent desk')
  const browser = await chromium.launch({executablePath, headless: false, args: [
    '--ozone-platform=wayland', '--disable-background-networking', '--disable-sync', '--no-first-run'
  ]})
  try {
    const errors = []
    const page = await browser.newPage({viewport: {width: 1400, height: 788}, reducedMotion: 'reduce'})
    page.on('pageerror', e => errors.push(e.message))
    const root = path.dirname(site)
    const origin = 'https://p3.test'
    await page.route('**/*', route => {
      const url = new URL(route.request().url())
      const file = path.join(root, url.pathname)
      if (url.origin !== origin || !file.startsWith(root + path.sep) || !fs.existsSync(file)) {
        return route.abort()
      }
      return route.fulfill({path: file})
    })
    await page.goto(origin + '/index.html#speed', {waitUntil: 'load'})
    await page.evaluate(() => document.fonts.ready)
    await page.waitForSelector('#desktop-input progress')
    const total = Number(await page.locator('#test-count').textContent())
    assert.equal(await page.locator('.wall svg rect').count(), total)
    await checkWidths(page)
    await page.setViewportSize({width: 1390, height: 790})
    for (const group of [0, 1, 2]) {
      for (const stat of [0, 1]) await checkBars(page, group, stat)
    }
    out('72 desktop chart values verified')
    await page.evaluate(() => {
      const button = document.querySelector('[aria-controls=desktop-input]')
      button.focus()
      button.scrollIntoView({block: 'center'})
    })
    await wait(250)
    ws('key', 'Right')
    await page.waitForSelector('#e3:not([hidden])', {timeout: 3000})
    for (const group of [0, 1, 2]) {
      for (const stat of [0, 1]) await checkBars(page, group, stat)
    }
    await checkWidths(page)
    await capture(page, 'terminal', 1390)
    out('72 E3 chart values verified')
    ws('key', 'Right')
    await page.waitForSelector('#desktop:not([hidden])', {timeout: 3000})
    ws('key', 'Left')
    await page.waitForSelector('#e3:not([hidden])', {timeout: 3000})
    ws('key', 'Left')
    await page.waitForSelector('#desktop-input:not([hidden])', {timeout: 3000})
    out('Keyboard navigation passed')
    await capture(page, 'desktop', 1390)
    await checkBars(page, 0, 0)
    await capture(page, 'phone', 390)
    await checkComposers(page)
    await checkRequests(page)
    await checkPicks(page)
    await checkAction(page)
    await checkTimings(page)
    await checkPhoneExample(page, 'phone-queue', 'queue', ['before', 'photos', 'restart'], '50% 100%')
    await checkPhoneExample(page, 'phone-agents', 'agent', ['stopped', 'folded', 'family'], '50% 21.5%')
    await checkUndo(page)
    await checkVersus(page)
    await checkPortrait(page, 390)
    await checkPortrait(page, 1390)
    await checkSoftware(page)
    await checkLesson(page, origin)
    await page.locator('a[href="index.html#issue-demo"]').click()
    await page.locator('#issue-phrase').waitFor({timeout:3000})
    assert.equal(await page.locator('button[aria-controls="issue-demo"]').getAttribute('aria-pressed'), 'true')
    assert.deepEqual(errors, [])
  } finally {
    await browser.close()
  }
}

check().then(() => out('PASS')).catch(error => {
  out(error.stack)
  process.exitCode = 1
}).finally(() => fs.writeFileSync(folder + '/done', ''))
