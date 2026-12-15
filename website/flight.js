'use strict'

// A critically damped camera carries its velocity across wheel ticks and
// reversals. A tick after a pause gets one frame, never the whole idle time.
function cameraMotion(requestRender) {
  let position, speed = 0, previousTime
  return (now, target, snap) => {
    const elapsed = now - previousTime
    previousTime = now
    if (snap || position === undefined || (position === target && !speed)) {
      position = target
      speed = 0
      return target
    }
    const dt = elapsed > 64 ? 1 / 60 : Math.min(32, elapsed) / 1000
    const error = position - target
    const damping = 17
    const impulse = speed + damping * error
    const decay = Math.exp(-damping * dt)
    // Give the head enough frames to turn on a coarse wheel. Longer flings
    // and keyboard navigation can catch up faster.
    const limit = .58 + 2.8 * ramp(.15, .72, Math.abs(error))
    const advance = (error + impulse * dt) * decay - error
    position += Math.max(-limit * dt, Math.min(limit * dt, advance))
    speed = Math.max(-limit, Math.min(limit, (speed - damping * impulse * dt) * decay))
    if (Math.abs(target - position) < .00008 && Math.abs(speed) < .002) {
      position = target
      speed = 0
    } else requestRender()
    return Math.max(0, Math.min(1, position))
  }
}

function bindPortrait() {
  const scene = document.querySelector('.scene')
  const river = scene.querySelector('.river')
  const landscape = river.querySelector('img')
  const reduce = matchMedia('(prefers-reduced-motion: reduce)')
  const portrait = scene.querySelector('.portrait')
  const plumage = portrait.querySelector('.plumage')
  const boo = plumage.querySelector('.boo')
  const canvas = plumage.querySelector('.lens')
  const hello = portrait.querySelector('.hello')
  const header = document.querySelector('header')
  const intro = document.querySelector('.intro')
  const demo = document.querySelector('#try')
  const compact = matchMedia('(max-width:740px)')
  let lens, pending = 0, motion, previous
  let blinkAt = 0, blinkTimer = 0

  function blink(now, resting) {
    if (!resting || document.hidden) {
      clearTimeout(blinkTimer)
      blinkTimer = blinkAt = 0
      return 0
    }
    if (blinkAt && now - blinkAt >= 185) blinkAt = 0
    if (!blinkAt && !blinkTimer) {
      blinkTimer = setTimeout(() => {
        blinkTimer = 0
        blinkAt = performance.now()
        requestRender()
      }, 2800 + Math.random() * 4200)
    }
    if (!blinkAt) return 0
    const age = now - blinkAt
    requestRender()
    return ramp(0, 64, age) * (1 - ramp(82, 185, age))
  }

  function render(now) {
    pending = 0
    const rect = scene.getBoundingClientRect()
    const box = portrait.getBoundingClientRect()
    const size = box.width
    const top = header.offsetHeight
    const width = document.documentElement.clientWidth
    const height = innerHeight - top
    const start = compact.matches ? top + size * .72 : scene.parentElement.offsetTop
    const distance = compact.matches ? rect.height - size + start - 72 : demo.offsetTop - height * .05
    const active = scene.classList.contains('moving')
    const target = !active ? 0 : Math.max(0, Math.min(1, (start - rect.top) / distance))
    const snap = !active || rect.bottom <= 0 || rect.top >= innerHeight
    const t = motion(now, target, snap)
    if (t === previous && !blinkAt && (t > 0 || !compact.matches)) return
    previous = t
    const lids = blink(now, active && t === 0 && box.bottom > top && box.top < innerHeight)
    intro.style.setProperty('--copy', 1 - ramp(.16, .30, t))
    demo.style.setProperty('--copy', active ? ramp(.885, .97, t) : 1)
    intro.style.pointerEvents = t >= .30 ? 'none' : ''
    demo.style.pointerEvents = active && t <= .885 ? 'none' : ''
    hello.style.opacity = 1 - ramp(0, .09, t)
    hello.hidden = t >= .09
    if (hello.hidden) hello.open = false

    const pose = cameraPose(t)
    const frame = cameraFrame(t, size, Math.max(width,height), pose)
    const homeX = box.left + frame.x
    const homeY = box.top - top + frame.y
    const eyeX = homeX + (width / 2 - homeX) * frame.center
    const eyeY = homeY + (height / 2 - homeY) * frame.center
    boo.style.opacity = active ? '0' : ''
    plumage.hidden = t >= .88
    canvas.hidden = !active || plumage.hidden
    if (!canvas.hidden) {
      canvas.style.width = width + 'px'
      canvas.style.height = height + 'px'
      canvas.style.transform = `translate(${-box.left}px,${top - box.top}px)`
      canvas.style.opacity = 1 - ramp(.68, .88, t)
      lens(t, width, height, eyeX, eyeY, frame.scale, pose, lids)
    }

    // The river first appears as a reflection inside the dark pupil.
    // Keep it centered on the eye until the view opens across the screen.
    plumage.style.setProperty('--leaves', 1 - ramp(.04, .31, t))
    const alpha = ramp(.53, .735, t)
    const enter = ramp(.57, .80, t)
    const settle = ramp(.79, .985, t)
    const full = Math.max(width / 1.2, height) / size
    const reflection = BooModel.iris * frame.scale * .72 / size
    const scale = reflection + (full - reflection) * enter
    const x = (width / 2 - box.left - size / 2) * (1 - settle)
    const y = (top + height / 2 - box.top - size / 2) * (1 - settle)
    river.style.transform = `translate(${x}px,${y}px) scale(${scale + (1 - scale) * settle})`
    river.style.setProperty('--panorama', ramp(.69, .81, t))
    river.style.opacity = alpha
    river.inert = t < .96
  }
  function requestRender() {
    if (!pending) pending = requestAnimationFrame(render)
  }
  function refresh() {
    previous = undefined
    requestRender()
  }
  function configure() {
    const failed = landscape.complete && !landscape.naturalWidth
    if (!reduce.matches && !failed) lens ??= eyeLens(canvas, photo, refresh)
    scene.classList.toggle('moving', !!lens && !reduce.matches && !failed)
    scene.classList.toggle('still', !lens || failed)
    motion = cameraMotion(requestRender)
    refresh()
  }
  const photo = new Image()
  photo.onerror = () => {
    scene.classList.add('still')
    plumage.hidden = hello.hidden = true
    river.style.opacity = 1
    river.inert = false
  }
  photo.onload = () => {
    landscape.addEventListener('error', configure)
    reduce.addEventListener('change', configure)
    const resize = new ResizeObserver(refresh)
    resize.observe(scene)
    resize.observe(portrait)
    window.addEventListener('scroll', requestRender, {passive:true})
    document.addEventListener('visibilitychange', refresh)
    window.addEventListener('resize', refresh)
    configure()
  }
  photo.src = 'images/boo.webp'
}

bindPortrait()
