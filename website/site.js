const phrase = document.querySelector('#name-phrase')
if (phrase) {
  const outputs = document.querySelectorAll('#name-preview b')
  const bytes = new TextEncoder()
  const show = () => {
    const raw = phrase.value.trim()
    const words = raw.split(/[ ._-]+/u).filter(Boolean).map(w => w.toLowerCase())
    const valid = words.length <= 24 && bytes.encode(raw).length <= 192 &&
      /^[\p{L}\p{N} ._-]+$/u.test(raw) && /\p{L}/u.test(raw)
    const camel = words.map((word, i) => {
      if (!i) return word
      const [first, ...tail] = [...word]
      return first.toUpperCase() + tail.join('')
    }).join('')
    const names = ['fix/' + words.join('-'), words.join('_') + '.md', camel]
    outputs.forEach((output, index) => {
      const name = names[index]
      if (!valid) output.textContent = raw ? 'Try a short phrase' : 'Type a phrase'
      else if (index === 2 && !/^\p{L}/u.test(name)) output.textContent = 'Start with a letter'
      else if (bytes.encode(name).length > 256 || !/^[\p{L}\p{N}_.\/-]+$/u.test(name))
        output.textContent = 'Try another phrase'
      else output.textContent = name
    })
  }
  phrase.addEventListener('input', show)
  show()
}

for (const kind of ['issue', 'title']) {
  const issuePhrase = document.querySelector('#' + kind + '-phrase')
  if (!issuePhrase) continue
  const output = document.querySelector('#' + kind + '-preview')
  const hint = document.querySelector('#' + kind + '-hint')
  const bytes = new TextEncoder()
  const format = raw => {
    const match = /^([A-Z][A-Z0-9]{1,11}-[0-9]{1,9}) +([\p{L}\p{N} ._-]+)$/u.exec(raw)
    if (!match || bytes.encode(raw).length > 192) return null
    const [, id, title] = match
    if (!/^[\p{L}\p{N}]/u.test(title) || !/[\p{L}\p{N}]$/u.test(title) || !/\p{L}/u.test(title)
      || /(?:^|[^a-z0-9])[a-z][a-z0-9]{1,11}-+[0-9]{1,9}(?![a-z0-9])/i.test(title)) return null
    const words = title.split(/[ ._-]+/u).map(word => word.toLowerCase())
    if (words.length > 22 || words.some(word => !/^[\p{L}\p{N}]+$/u.test(word))) return null
    if (kind === 'title') {
      if (/  |\.\.|\. | (?:then|also|and (?:write|create|push|publish|generate|send|run|make)) /i.test(raw)) return null
      const [initial, ...rest] = title
      const heading = initial.toUpperCase() + rest.join('')
      return [[heading + ' (', id, ')'], ['[', id, '] ' + heading]]
    }
    const rows = [['fix/', id, '-' + words.join('-')], ['work/' + words.join('_') + '/', id, '']]
    return rows.every(row => bytes.encode(row.join('')).length <= 256) ? rows : null
  }
  const show = () => {
    const rows = format(issuePhrase.value.trim())
    output.hidden = !rows
    hint.hidden = Boolean(rows)
    issuePhrase.setAttribute('aria-invalid', String(!rows))
    output.querySelectorAll('b').forEach((name, index) => {
      if (!rows) return name.replaceChildren()
      const [before, id, after] = rows[index]
      const key = document.createElement('mark')
      key.textContent = id
      name.replaceChildren(before, key, after)
    })
  }
  issuePhrase.addEventListener('input', show)
  show()
}

for (const panel of document.querySelectorAll('.phone-example')) {
  const reveal = () => { panel.closest('details').open = true }
  document.querySelector(`a[href="#${panel.id}"]`)?.addEventListener('click', reveal)
  if (location.hash === '#' + panel.id) reveal()
}

// A scripted reply keeps going independently of the follow-up and its grace period.
const undoExample = document.querySelector('#undo-example')
if (undoExample) {
  const method = undoExample.closest('details')
  const find = name => undoExample.querySelector('.undo-' + name)
  const draft = undoExample.querySelector('textarea')
  const next = find('next')
  const skip = find('skip')
  const answer = find('answer')
  const tip = find('tip')
  const first = answer.textContent
  const hint = [...tip.childNodes]
  const labels = {
    ready: ['Draft', 'Queue follow-up'],
    queued: ['Queued', 'Undo send'],
    held: ['Pending', 'Undo send'],
    restored: ['Draft', 'Send'],
    sent: ['Delivered', 'Rewind'],
    branch: ['New branch', 'Try again']
  }
  let phase = 'ready'
  let reply = 0
  let countdown = 0
  let deadline = 0

  function show(state, note) {
    phase = state
    undoExample.dataset.phase = state
    const [status, action] = labels[state]
    find('state').textContent = status
    next.textContent = action
    if (state === 'restored' && reply) next.textContent = 'Queue follow-up'
    draft.readOnly = !['ready', 'restored'].includes(state)
    draft.hidden = state === 'branch'
    skip.hidden = state !== 'held'
    if (note) tip.textContent = note
    else tip.replaceChildren(...hint)
    next.disabled = !draft.readOnly && !draft.value.trim()
  }

  function restore() {
    if (phase !== 'queued' && phase !== 'held') return
    clearTimeout(countdown)
    show('restored', reply ? 'Back in the composer. The original reply is still coming in.' :
      'Back in the composer. The agent never received the follow-up.')
    if (method.open && !document.hidden) draft.focus({preventScroll: true})
  }

  function deliver() {
    if (phase !== 'held') return
    if (!method.open || document.hidden) return restore()
    clearTimeout(countdown)
    if (document.activeElement === skip) next.focus({preventScroll: true})
    show('sent', 'Delivered in this demo. Rewind opens a branch just before your message.')
  }

  function tick() {
    if (phase !== 'held') return
    const left = deadline - performance.now()
    if (left <= 0) return deliver()
    const seconds = Math.ceil(left / 1000)
    find('state').textContent = 'Sending in ' + seconds + 's'
    countdown = setTimeout(tick, Math.max(1, left - (seconds - 1) * 1000))
  }

  function hold() {
    show('held', 'Your message stays here for three seconds. Press Esc or choose Undo send.')
    deadline = performance.now() + 3000
    tick()
  }

  function startReply() {
    reply = setTimeout(() => {
      answer.textContent += ' It overflows on small screens.'
      reply = setTimeout(() => {
        answer.textContent += ' Let the table scroll inside its panel.'
        reply = 0
        if (phase === 'queued') hold()
        else show('restored', 'The original reply finished. Your follow-up is still a draft.')
      }, 1400)
    }, 1100)
  }

  function advance() {
    if (phase === 'queued' || phase === 'held') return restore()
    if (phase === 'sent') return show('branch', 'This branch ends before your follow-up. The original chat and any file changes remain.')
    if (phase === 'branch') {
      answer.textContent = first
      return show('ready')
    }
    if (!draft.value.trim()) return
    if (phase === 'ready') startReply()
    if (!reply) return hold()
    show('queued', 'The reply is still coming in. Choose Undo send or press Esc to take back your follow-up.')
  }

  undoExample.addEventListener('keydown', event => {
    if (event.isComposing) return
    if (event.repeat && (event.key === 'Enter' || event.key === ' ') &&
        (event.target.tagName === 'BUTTON' || (event.key === 'Enter' && !event.shiftKey))) {
      event.preventDefault()
      return
    }
    if (event.key === 'Escape') restore()
    if (event.key === 'Enter' && !event.shiftKey && event.target === draft) {
      event.preventDefault()
      if (!draft.readOnly && !event.repeat) next.click()
    }
  })
  draft.addEventListener('input', () => { next.disabled = !draft.value.trim() })
  // Releasing Undo just after delivery must not activate Rewind.
  let pressed
  next.addEventListener('pointerdown', () => { pressed = next.textContent })
  next.addEventListener('click', event => {
    if (!event.detail || !pressed || pressed === next.textContent) advance()
    pressed = null
  })
  skip.addEventListener('click', deliver)
  method.addEventListener('toggle', () => { if (!method.open) restore() })
  document.addEventListener('visibilitychange', () => { if (document.hidden) restore() })
  document.querySelector('a[href="#undo-example"]').addEventListener('click', () => { method.open = true })
  show('ready')
  find('chat').hidden = false
  if (location.hash === '#undo-example') method.open = true
}

const hello = document.querySelector('.hello')
if (hello) {
  document.addEventListener('click', event => {
    if (!hello.contains(event.target)) hello.open = false
  })
  document.addEventListener('keydown', event => {
    if (event.key === 'Escape' && hello.open) {
      hello.open = false
      hello.querySelector('summary').focus()
    }
  })
}

const menu = document.querySelector('#menu')
const toggle = document.querySelector('.hamburger')
function setMenu(open) {
  menu.classList.toggle('visible', open)
  toggle.setAttribute('aria-expanded', String(open))
  toggle.querySelector('use').setAttribute('href', open ? 'icons.svg#close' : 'icons.svg#menu')
}
if (toggle) {
  toggle.addEventListener('click', () => setMenu(!menu.classList.contains('visible')))
  document.addEventListener('click', event => {
    if (!toggle.contains(event.target)) setMenu(false)
  })
  document.addEventListener('keydown', event => {
    if (event.key === 'Escape' && menu.classList.contains('visible')) {
      setMenu(false)
      toggle.focus()
    }
  })
  document.addEventListener('focusin', event => {
    if (!event.target.closest('header')) setMenu(false)
  })
}
if (menu) {
  const links = Array.from(menu.querySelectorAll('a[href^="#"]'), link => ({
    link, section: document.getElementById(link.hash.slice(1))
  })).filter(item => item.section)
  let previous = menu.querySelector('[aria-current]')
  function markSection() {
    const end = window.innerHeight + window.scrollY >= document.documentElement.scrollHeight - 2
    const current = links.findLast(item => end || item.section.getBoundingClientRect().top < 130)?.link
    if (previous === current) return
    previous?.removeAttribute('aria-current')
    current?.setAttribute('aria-current', 'location')
    previous = current
  }
  window.addEventListener('scroll', markSection, {passive:true})
  markSection()
}

const viewer = document.querySelector('dialog')
for (const button of document.querySelectorAll('[data-view]')) {
  button.addEventListener('click', () => {
    const image = button.querySelector('img')
    const zoom = viewer.querySelector('img')
    zoom.src = image.src
    zoom.alt = image.alt
    viewer.showModal()
  })
}
viewer?.addEventListener('click', event => {
  if (event.target === viewer || event.target.closest('.close')) viewer.close()
})

for (const button of document.querySelectorAll('.copy')) {
  button.addEventListener('click', async () => {
    const block = button.parentElement.querySelector('code')
    const status = button.querySelector('span')
    try {
      await navigator.clipboard.writeText(block.textContent)
      status.textContent = 'Copied'
    } catch {
      const range = document.createRange()
      range.selectNodeContents(block)
      const selection = window.getSelection()
      selection.removeAllRanges()
      selection.addRange(range)
      status.textContent = 'Text selected'
    }
    clearTimeout(button.reset)
    button.reset = setTimeout(() => { status.textContent = 'Copy' }, 2000)
  })
}
const loop = document.querySelector('#demo')
if (loop) {
  const note = document.querySelector('#note')
  const answer = document.querySelector('output[for=note]')
  const count = document.querySelector('#count')
  function recount() {
    // Match Rust str::split_whitespace, including Unicode spaces.
    const value = note.value.match(/\P{White_Space}+/gu)?.length ?? 0
    count.textContent = answer.value = value === 1 ? '1 word' : `${value} words`
  }
  const repeat = document.querySelector('#repeat')
  const drafts = [note.value, 'Boo learned a new trick today.', 'Four panes now share one prompt catalog.']
  let index = 0
  repeat.hidden = false
  repeat.addEventListener('click', () => {
    drafts[index] = note.value
    index = (index + 1) % drafts.length
    note.value = drafts[index]
    repeat.lastChild.textContent = index === drafts.length - 1 ? 'Back to first note' : 'Try another note'
    recount()
  })
  note.addEventListener('input', recount)
  window.addEventListener('pageshow', recount)
  recount()
  const caption = document.querySelector('#loop-caption')
  const initial = caption.textContent
  loop.querySelector('button').addEventListener('click', () => {
    const revised = loop.classList.toggle('revised')
    caption.textContent = revised
      ? 'A new word counter must clear all three checks. Otherwise the original stays active.'
      : initial
  })
}

// All routes share the same library. Only the chosen path changes.
const routes = {
  exact: ['Direct match', 'A learned phrase matches directly. The saved steps run locally, so the selector and coding model both stay idle.'],
  near: ['Shortlist', 'The selector sees the request and a few command names. Here, 2 runs the tests locally. A reply of 0 hands the job to the agent.'],
  miss: ['No safe match', 'Without a reliable match, the agent gets the request. You can verify its work to teach a new Action.']
}

for (const group of document.querySelectorAll('[data-switch]')) {
  const options = group.querySelectorAll('.switch button')
  function show(selected) {
    for (const option of options) {
      const active = option === selected
      const id = option.getAttribute('aria-controls')
      option.setAttribute('aria-pressed', String(active))
      document.getElementById(id).hidden = !active
      if (active && routes[id]) {
        const [label, caption] = routes[id]
        group.dataset.route = id
        group.querySelector('#route-label').textContent = label
        group.querySelector('#route-caption').textContent = caption
      }
    }
  }
  for (const [i, button] of options.entries()) {
    const panel = button.getAttribute('aria-controls')
    for (const link of document.querySelectorAll(`[data-chart="${panel}"]`)) {
      link.addEventListener('click', () => show(button))
    }
    button.addEventListener('click', () => show(button))
    button.addEventListener('keydown', event => {
      if (!['ArrowLeft', 'ArrowRight'].includes(event.key)) return
      event.preventDefault()
      const step = event.key === 'ArrowRight' ? 1 : -1
      const next = options[(i + step + options.length) % options.length]
      next.focus()
      show(next)
    })
  }
  const followLink = () => {
    const linked = [...options].find(button => button.getAttribute('aria-controls') === location.hash.slice(1))
    if (linked) show(linked)
  }
  show(group.querySelector('[aria-pressed="true"]'))
  if (group.matches('.name-studio, .tour')) {
    followLink()
    window.addEventListener('hashchange', followLink)
  }
}

const requestData = document.querySelector('#request-data')
if (requestData) {
  const groups = JSON.parse(requestData.textContent)
  const filter = document.querySelector('#request-filter')
  const back = document.querySelector('#request-back')
  const forward = document.querySelector('#request-next')
  const show = (id, value) => { document.querySelector('#request-' + id).textContent = value }
  let position = 0
  function renderRequest(index) {
    const requests = groups[filter.value]
    position = Math.max(0, Math.min(index, requests.length - 1))
    const [question, previous, current] = requests[position]
    show('number', (position + 1) + ' / ' + requests.length)
    show('question', question)
    show('old', previous ?? 'Skipped')
    show('now', current ?? 'Skipped')
    back.disabled = position === 0
    forward.disabled = position === requests.length - 1
  }
  filter.addEventListener('change', () => renderRequest(0))
  back.addEventListener('click', () => renderRequest(position - 1))
  forward.addEventListener('click', () => renderRequest(position + 1))
  renderRequest(0)
}

const composerChoice = document.querySelector('#composer-choice')
if (composerChoice) {
  const showComparison = () => {
    for (const panel of document.querySelectorAll('#composer-timing [data-composer]')) {
      panel.hidden = panel.id !== composerChoice.value
    }
  }
  composerChoice.addEventListener('change', showComparison)
  showComparison()
}

function editDelta(current, reference) {
  if (current === reference) return 'Equal'
  if (!reference) return 'Unavailable'
  const change = Math.abs(current - reference) / reference * 100
  const rounded = Math.round(change)
  const amount = rounded === 0 ? '<1' : rounded === 100 && change < 100 ? '>99' : rounded
  return amount + '% ' + (current < reference ? 'less' : 'more')
}

for (const timing of document.querySelectorAll('[data-timing]')) {
  const cohort = timing.querySelector('[id$="-group"]')
  const statistic = timing.querySelector('[id$="-stat"]')
  const formats = new Map([1, 3].map(digits => [digits, new Intl.NumberFormat('en-US', {
    minimumFractionDigits: digits, maximumFractionDigits: digits
  })]))
  function updateTimings() {
    const column = 2 * Number(cohort.value) + Number(statistic.value)
    for (const plot of timing.querySelectorAll('.plot')) {
      const bars = Array.from(plot.querySelectorAll('progress'))
      const values = bars.map(bar => Number(bar.dataset.trials.split(',')[column]))
      const scale = Math.max(...values) || 1
      if (plot.dataset.metric && values.length === 2) {
        const parent = plot.closest('[data-composer]')
        const delta = parent.querySelector('[data-delta="' + plot.dataset.metric + '"]')
        if (delta) {
          delta.textContent = editDelta(...values)
          delta.classList.toggle('lower', values[0] < values[1])
        }
      }
      for (const [index, bar] of bars.entries()) {
        bar.max = scale
        bar.value = values[index]
        const format = formats.get(Number(bar.dataset.digits))
        const label = format.format(values[index]) + bar.dataset.unit
        bar.previousElementSibling.textContent = label
        bar.setAttribute('aria-valuetext', label)
      }
    }
  }
  cohort.addEventListener('change', updateTimings)
  statistic.addEventListener('change', updateTimings)
  updateTimings()
}

for (const grid of document.querySelectorAll('.cells, .library, .wall')) {
  const bank = grid.classList.contains('library')
  const wall = grid.classList.contains('wall')
  const cols = bank ? 9 : wall ? 20 : 40
  const count = bank ? 63 : wall ? Number(document.querySelector('#test-count').textContent) : 1000
  const rows = Math.ceil(count / cols)
  const image = document.createElementNS('http://www.w3.org/2000/svg', 'svg')
  image.setAttribute('viewBox', '0 0 ' + cols * 10 + ' ' + rows * 10)
  for (let i = 0; i < count; i++) {
    const mark = document.createElementNS(image.namespaceURI, 'rect')
    const side = bank ? 6.8 : wall ? 6.4 : 5.8
    mark.setAttribute('x', (i % cols) * 10 + (10 - side) / 2)
    mark.setAttribute('y', Math.floor(i / cols) * 10 + (10 - side) / 2)
    mark.setAttribute('rx', bank ? 1.8 : wall ? 2 : 2.9)
    mark.setAttribute('width', side)
    mark.setAttribute('height', side)
    if (bank && [12, 32, 43].includes(i)) mark.classList.add('match')
    if (bank && i === 32) mark.classList.add('best')
    image.append(mark)
  }
  grid.append(image)
}

const arrivals = new IntersectionObserver(entries => {
  for (const entry of entries) {
    if (entry.isIntersecting) {
      entry.target.classList.add('arrived')
      arrivals.unobserve(entry.target)
    }
  }
}, {threshold:.25})
for (const node of document.querySelectorAll('.diagram,.window-test,.outcome-map,.plots,.scores,.wall')) arrivals.observe(node)

// The guide uses editable examples. No workspace access or model requests.
const lesson = document.querySelector('#lesson')
if (lesson) {
  const files = [
    ['first.md', 'Added offline support.', 3],
    ['second.md', 'Fixed a login bug.', 4],
    ['release.md', 'Drafts now survive a restart.']
  ]
  const input = lesson.querySelector('input')
  const next = lesson.querySelector('#lesson-next')
  const reset = lesson.querySelector('#lesson-reset')
  const result = lesson.querySelector('#lesson-result')
  const rename = lesson.querySelector('#lesson-rename')
  const request = lesson.querySelector('#lesson-request')
  const undo = lesson.querySelector('#lesson-undo')
  let step = 0
  let filename, draft, failed, previous

  function renderRequest() {
    rename.hidden = request.hidden = step !== 2
    if (step !== 2) return
    lesson.querySelector('label').textContent = filename
    lesson.querySelector('.lesson-steps span:last-child').textContent = filename
    rename.textContent = filename === files[2][0] ? 'Rename file' : 'Restore name'
    request.querySelector('b').textContent = draft
    request.classList.toggle('missing', draft !== filename)
    undo.hidden = !previous
    const retry = draft === failed
    next.textContent = retry ? (draft === filename ? 'Retry locally' : 'Update draft') : 'Run locally'
  }

  rename.addEventListener('click', () => {
    filename = filename === files[2][0] ? 'notes.md' : files[2][0]
    renderRequest()
    result.textContent = filename === draft
      ? 'The file matches the draft. Run it when you’re ready.'
      : 'File renamed. The draft still asks for ' + draft + '.'
  })

  undo.addEventListener('click', () => {
    if (!previous) return
    const restored = previous
    previous = draft
    draft = restored
    undo.textContent = undo.textContent === 'Undo' ? 'Redo' : 'Undo'
    renderRequest()
    result.textContent = 'Draft restored. No count ran.'
  })
  function showFile(index) {
    step = index
    const [file, body, answer] = files[index]
    filename = draft = files[2][0]
    failed = previous = null
    undo.textContent = 'Undo'
    lesson.querySelector('.lesson-steps span:last-child').textContent = filename
    renderRequest()
    lesson.querySelector('label').textContent = file
    input.value = body
    next.textContent = ['Learn until ready', 'Check next reply', 'Run locally'][index]
    reset.textContent = index === 1 ? 'Stop learning' : 'Reset'
    lesson.querySelectorAll('.lesson-steps span').forEach((token, i) => {
      token.classList.toggle('done', i < index)
      if (i === index) token.setAttribute('aria-current', 'step')
      else token.removeAttribute('aria-current')
    })
    result.textContent = index === 2
      ? 'Ready. Edit the note or rename the file to try a missing input.'
      : (index ? 'First count verified. ' : '') + 'The agent counted ' + answer + ' words. Edit the file to test the check.'
  }
  next.addEventListener('click', () => {
    if (step === 2 && draft !== filename) {
      if (failed === draft) {
        previous = draft
        draft = filename
        undo.textContent = 'Undo'
        result.textContent = 'Draft updated. Check the new file name before running.'
      } else {
        failed = draft
        result.textContent = draft + ' was missing. Update the draft or restore the file name.'
      }
      renderRequest()
      return
    }
    const words = input.value.match(/\P{White_Space}+/gu)?.length ?? 0
    const label = words === 1 ? '1 word' : words + ' words'
    if (step === 2) {
      if (draft === failed) failed = null
      renderRequest()
      result.textContent = label + ' · Counted locally · 0 model tokens'
    } else if (words !== files[step][2]) {
      result.textContent = 'Learning stopped. The file has ' + label + '. The answer was ' + files[step][2] + '.'
      next.textContent = 'Review again'
      reset.textContent = 'Reset'
    } else {
      showFile(step + 1)
    }
  })
  reset.addEventListener('click', () => {
    const stopped = reset.textContent === 'Stop learning'
    showFile(0)
    if (stopped) result.textContent = 'Automatic checks stopped. This example has reset.'
  })
  showFile(0)
  lesson.hidden = false
}

// This single-Action example starts with the first five decisions in the CLI test.
const pickExample = document.querySelector('#pick-example')
if (pickExample) {
  const strip = pickExample.querySelector('.pick-strip')
  const slots = Array.from({length: 64}, () => strip.appendChild(document.createElement('i')))
  const decisions = [false, true, true, true, true]
  const clear = document.querySelector('#pick-reset')
  const display = () => {
    const total = decisions.length
    const picked = decisions.filter(Boolean).length
    const skipped = total - picked
    const estimate = Math.round(100 * (picked + 1) / (total + 2))
    document.querySelector('#pick-rate').textContent = total < 5 ? total + ' / 5' : estimate + '%'
    document.querySelector('#pick-stats').textContent = picked + (picked === 1 ? ' pick' : ' picks') +
      ' · ' + skipped + (skipped === 1 ? ' skip' : ' skips')
    document.querySelector('#pick-detail').textContent = total < 5
      ? 'Make five choices to get an estimate. This example stays in your browser.'
      : 'BooCode counts up to 64 choices in this thread and adds one of each to estimate your next pick. You still decide whether to run it.'
    slots.forEach((cell, i) => {
      cell.className = i >= total ? '' : decisions[i] ? 'picked' : 'skipped'
    })
  }
  function record(pick) {
    decisions.push(pick)
    if (decisions.length > slots.length) decisions.shift()
    display()
  }
  document.querySelector('#pick-yes').addEventListener('click', () => record(true))
  document.querySelector('#pick-no').addEventListener('click', () => record(false))
  clear.addEventListener('click', () => {
    decisions.length = 0
    display()
  })
  display()
  pickExample.hidden = false
}

const pattern = document.querySelector('#pick-pattern')
if (pattern) {
  const series = JSON.parse(document.querySelector('#pick-data').textContent)
  const notes = {
    switch: 'The script switches at choice 65. The shorter history adapts faster.',
    frequent: 'When picks stay frequent, keeping the full history gives the lowest error here.',
    rare: 'When picks stay rare, the two longer histories have almost the same error.',
    even: 'At even odds, reacting to short streaks adds error. A fixed 50% does best here.',
    alternating: 'A pick always follows a skip. Counting choices misses this pattern.'
  }
  const points = rates => rates.map((rate, i) =>
    (640 * i / (rates.length - 1)).toFixed(2) + ',' + ((100 - rate) * 1.56).toFixed(2)
  ).join(' ')
  function drawPicks() {
    const [current, recent, scores] = series[pattern.value]
    document.querySelector('#pick-current').setAttribute('points', points(current))
    document.querySelector('#pick-short').setAttribute('points', points(recent))
    document.querySelector('#pick-shift').style.display = pattern.value === 'switch' ? '' : 'none'
    const values = [scores[0], scores[2], scores[1], scores[3]]
    document.querySelectorAll('#pick-comparison dd').forEach((cell, i) => {
      cell.textContent = values[i].toFixed(4)
    })
    document.querySelector('#pick-comparison p').textContent = notes[pattern.value]
  }
  pattern.addEventListener('change', drawPicks)
  drawPicks()
}
