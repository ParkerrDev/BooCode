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

function portraitCamera(t, width, height, box, top, phone, distance) {
  // Give the head more travel before the camera enters the eye.
  const travel = t*(.78+.22*t)
  const pose = cameraPose(travel)
  const frame = cameraFrame(travel, box.width, Math.max(width,height), pose)
  let base = box.top-top
  if (phone && t > 0) {
    // Ease into the sticky position without stopping abruptly on touch.
    const pad = Math.min(80,box.width*.2)
    const left = box.width*.72-t*distance-(72-top)
    const glide = Math.abs(left) < pad ? (left+pad)**2/(4*pad) : Math.max(0,left)
    base = 72-top+glide+Math.max(0,box.top-top-box.width*.72)
  }
  const homeX = box.left+frame.x, homeY = base+frame.y
  const x = homeX + (width/2-homeX)*frame.center
  const y = homeY + (height/2-homeY)*frame.center
  return {pose,x,y,scale:frame.scale}
}

function bindPortrait() {
  const scene = document.querySelector('.scene')
  const reduce = matchMedia('(prefers-reduced-motion: reduce)')
  const portrait = scene.querySelector('.portrait')
  const plumage = portrait.querySelector('.plumage')
  const boo = plumage.querySelector('.boo')
  let canvas = plumage.querySelector('.lens')
  const hello = portrait.querySelector('.hello')
  const header = document.querySelector('header')
  const intro = document.querySelector('.intro')
  const demo = document.querySelector('#try')
  const compact = matchMedia('(max-width:740px)')
  let lens, pending = 0, motion, previous

  function render(now) {
    pending = 0
    const rect = scene.getBoundingClientRect()
    const box = portrait.getBoundingClientRect()
    const size = box.width
    const top = header.offsetHeight
    const width = document.documentElement.clientWidth
    const height = Math.max(1,innerHeight-top)
    const start = compact.matches ? top + size * .72 : scene.parentElement.offsetTop
    const distance = rect.height + start - top
    const active = scene.classList.contains('moving')
    // Stop the camera at its last visible frame. Scrolling back from
    // the editor then reveals the pupil on the very first wheel tick.
    const exit = Math.max(.71, 1 - height*.58/distance)
    const target = active ? Math.max(0, Math.min(exit, (start - rect.top)/distance)) : 0
    const snap = !active || rect.bottom <= 0 || rect.top >= innerHeight
    const t = motion(now, target, snap)
    if (t === previous && (t > 0 || !compact.matches)) return
    previous = t
    intro.style.setProperty('--copy', 1 - ramp(.16, .30, t))
    // The next section scrolls up through the dark pupil. On short
    // screens keep the eye in view until the section reaches the fold.
    const reveal = active ? ramp(exit-.16, exit, t) : 1
    demo.style.setProperty('--copy', reveal)
    intro.style.pointerEvents = t >= .30 ? 'none' : ''
    demo.style.pointerEvents = reveal < .5 ? 'none' : ''
    hello.style.opacity = 1 - ramp(0, .09, t)
    hello.hidden = t >= .09
    if (hello.hidden) hello.open = false

    boo.style.opacity = active ? '0' : ''
    plumage.hidden = t >= exit
    canvas.hidden = !active || plumage.hidden
    if (!canvas.hidden) {
      canvas.style.width = width + 'px'
      canvas.style.height = height + 'px'
      canvas.style.top = top + 'px'
      canvas.style.opacity = 1 - ramp(exit-.15, exit, t)
      // Leave room for the real editor as it rises below the pupil.
      const edge = rect.bottom-top+40
      canvas.style.maskImage = edge > height+160 ? '' :
        `linear-gradient(black ${edge-160}px, transparent ${edge}px)`
      const density = Math.min(2, devicePixelRatio, Math.sqrt(2350000/(width*height)))
      const w = Math.round(width*density), h = Math.round(height*density)
      const {pose,x,y,scale} = portraitCamera(t,width,height,box,top,compact.matches,distance)
      lens(pose,w,h,x*density,y*density,scale*density)
    }
  }
  function requestRender() {
    if (!pending) pending = requestAnimationFrame(render)
  }
  function refresh() {
    previous = undefined
    requestRender()
  }
  // Draw directly into the displayed canvas. A canvas that has owned
  // a WebGL context needs a new element to switch to software rendering.
  function software() {
    const replacement = canvas.cloneNode(false)
    canvas.replaceWith(replacement)
    canvas = replacement
    try {
      lens = canvasBird(canvas, photo, refresh)
    } catch (error) {
      console.warn('The browser blocked the model textures.', error)
      lens = null
    }
    configure()
  }
  function configure() {
    scene.classList.toggle('moving', !!lens && !reduce.matches)
    scene.classList.toggle('still', !lens)
    motion = cameraMotion(requestRender)
    refresh()
  }
  function start() {
    if (reduce.matches || lens) return configure()
    try {
      lens = createBird(canvas, photo, refresh)
    } catch (error) {
      console.warn('Drawing Boo without WebGL.', error)
    }
    if (!lens) return software()
    canvas.addEventListener('webglcontextlost',software,{once:true})
    configure()
  }
  const photo = new Image()
  photo.onerror = () => {
    scene.classList.add('still')
    plumage.hidden = hello.hidden = true
  }
  photo.onload = () => {
    reduce.addEventListener('change', start)
    const resize = new ResizeObserver(refresh)
    resize.observe(scene)
    resize.observe(portrait)
    window.addEventListener('scroll', requestRender, {passive:true})
    document.addEventListener('visibilitychange', refresh)
    window.addEventListener('resize', refresh)
    start()
  }
  photo.src = 'images/boo.webp'
}

bindPortrait()
