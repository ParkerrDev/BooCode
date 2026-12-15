'use strict'

// Exact critical damping at the display's frame interval. Keep velocity
// across changes of direction and bound the distance after a stalled frame.
function spring(position, speed, target, dt, rate, limit) {
  const error = position-target
  const impulse = speed+rate*error
  const decay = Math.exp(-rate*dt)
  const advance = (error+impulse*dt)*decay-error
  return {
    position: position+Math.max(-limit*dt,Math.min(limit*dt,advance)),
    speed: Math.max(-limit,Math.min(limit,(speed-rate*impulse*dt)*decay))
  }
}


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
    const dt = speed === 0 && elapsed > 64 ? 1 / 60 : Math.min(32, elapsed) / 1000
    const limit = .58 + 2.8 * ramp(.15,.72,Math.abs(position-target))
    const next = spring(position,speed,target,dt,15,limit)
    position = next.position
    speed = next.speed
    if (Math.abs(target - position) < .00008 && Math.abs(speed) < .002) {
      position = target
      speed = 0
    } else requestRender()
    return Math.max(0, Math.min(1, position))
  }
}

// A detented wheel can move an entire paragraph in one event. Spread
// those steps across frames, leaving precise deltas and touch to the OS.
function wheelMotion(requestRender, reduce) {
  let position, destination, speed, previous, lastScroll
  const cancel = () => { position = undefined }
  function wheel(event) {
    const {deltaY, deltaMode, target} = event
    const notches = Math.abs(event.wheelDeltaY || 0)
    const discrete = deltaMode === 1 || (deltaMode === 0 && Math.abs(deltaY) >= 40 &&
      (notches ? notches % 120 === 0 && notches !== 3*Math.abs(deltaY) : deltaY % 100 === 0))
    if (!discrete || event.defaultPrevented || !event.cancelable || event.deltaX ||
        event.ctrlKey || event.metaKey || event.altKey || event.shiftKey ||
        !(target instanceof Element) || target.closest('dialog, header nav.visible, textarea, input, select, pre, [contenteditable]')) return cancel()
    const end = Math.max(0,document.documentElement.scrollHeight - innerHeight)
    if (position === undefined || lastScroll !== scrollY) {
      position = destination = lastScroll = scrollY
      speed = 0
      previous = performance.now()
    }
    const step = deltaY * (deltaMode === 1 ? 32 : 1)
    destination = Math.max(0,Math.min(end,destination+step))
    if (position === destination && !speed) {
      if (deltaY < 0 && position > 0 || deltaY > 0 && position < end) event.preventDefault()
      return cancel()
    }
    event.preventDefault()
    requestRender()
  }

  function listen() {
    cancel()
    window.removeEventListener('wheel',wheel)
    if (!reduce.matches) window.addEventListener('wheel',wheel,{passive:false})
  }
  listen()
  reduce.addEventListener('change',listen)
  for (const input of ['touchstart','pointerdown','keydown','hashchange']) {
    window.addEventListener(input,cancel,{passive:true})
  }
  return now => {
    if (position === undefined || lastScroll !== scrollY) return cancel()
    const dt = Math.min(.032,Math.max(0,now-previous)/1000)
    previous = now
    // A burst of notches should still leave intermediate poses visible.
    const limit = Math.max(1050,innerHeight*1.45) + 3*Math.abs(position-destination)
    const next = spring(position,speed,destination,dt,17,limit)
    position = next.position
    speed = next.speed
    if (Math.abs(position-destination) < .1 && Math.abs(speed) < 2) position = destination
    scrollTo({top:position,behavior:'instant'})
    lastScroll = scrollY
    const fraction = position-lastScroll
    if (position === destination && Math.abs(speed) < 2) cancel()
    else requestRender()
    return fraction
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

// Both renderers share this exposure. Project each star twice so the
// closest lights stretch into trails as the camera passes them.
function starlight(canvas) {
  const ctx = canvas.getContext('2d')
  if (!ctx) return
  const stars = []
  let seed = 3784
  const random = () => {
    seed = Math.imul(seed, 16807) >>> 0
    return seed / 4294967296
  }
  for (let i = 0; i < 5400; i++) {
    const a = random() * Math.PI * 2
    const r = .12 + .7 * random() ** 2
    stars.push({x:r*Math.cos(a), y:r*Math.sin(a), r, z:random()*6, shine:random()**5})
  }

  return (t, width, height, density, x, y, reach) => {
    const span = Math.max(width, height)
    const corner = Math.hypot(width/2, height/2)
    const burst = ramp(.5, .68, t) * (1 - ramp(.76, .86, t))
    const distance = ramp(.47, .91, t) * 3.9
    const focus = span * (.23 + .28 * ramp(.54, .81, t))
    const tint = ramp(.59, .75, t)
    const colors = [
      `rgb(${255-122*tint} ${151+32*tint} ${59+196*tint})`,
      `rgb(${255-64*tint} ${210+12*tint} ${135+120*tint})`,
      '#fff6ec'
    ]
    ctx.resetTransform()
    ctx.clearRect(0,0,canvas.width,canvas.height)
    ctx.scale(density,density)
    ctx.translate(x,y)
    ctx.save()
    ctx.globalCompositeOperation = 'lighter'
    ctx.lineCap = 'round'
    ctx.rotate(.55 * tint)
    for (const star of stars) {
      const z = star.z + .86 - distance
      if (z >= 4) continue
      const tail = z + .23 * burst * (.12 + star.shine)
      if (tail <= 0 || star.r * focus > Math.min(reach,corner) * tail) continue
      const near = Math.min(focus / Math.max(.001,z), (corner+4) / star.r)
      const far = focus / tail
      ctx.globalAlpha = burst * (1-ramp(2,4,z)) * (.34 + .65*star.shine)
      ctx.strokeStyle = colors[star.shine > .86 ? 2 : star.shine > .25 ? 1 : 0]
      ctx.lineWidth = Math.min(2.4, .45 + star.shine / Math.max(.1,z))
      ctx.beginPath()
      ctx.moveTo(star.x*far, star.y*far)
      ctx.lineTo(star.x*near, star.y*near)
      ctx.stroke()
    }
    ctx.restore()

    // Only the circular edge of the pupil can obscure the trails.
    if (reach*.78 < corner) {
      const pupil = ctx.createRadialGradient(0,0,reach*.78,0,0,reach)
      pupil.addColorStop(0,'black')
      pupil.addColorStop(1,'transparent')
      ctx.globalCompositeOperation = 'destination-in'
      ctx.fillStyle = pupil
      ctx.fillRect(-x,-y,width,height)
      ctx.globalCompositeOperation = 'source-over'
    }
    const flare = ramp(.46,.63,t) * (1-ramp(.66,.75,t))
    if (flare > 0) {
      const glow = ctx.createRadialGradient(0,0,0,0,0,reach*1.65)
      glow.addColorStop(0,'#ffe7a800')
      glow.addColorStop(.39,'#ffc45110')
      glow.addColorStop(.59,'#ffa2334a')
      glow.addColorStop(.61,'#ffc96873')
      glow.addColorStop(.68,'#f4af451a')
      glow.addColorStop(1,'transparent')
      ctx.globalAlpha = flare
      ctx.fillStyle = glow
      ctx.fillRect(-x,-y,width,height)
      ctx.globalAlpha = 1
    }
  }
}

function bindPortrait() {
  const scene = document.querySelector('.scene')
  const reduce = matchMedia('(prefers-reduced-motion: reduce)')
  const portrait = scene.querySelector('.portrait')
  const plumage = portrait.querySelector('.plumage')
  const boo = plumage.querySelector('.boo')
  let canvas = plumage.querySelector('.lens')
  const detail = plumage.querySelector('.detail')
  const sky = plumage.querySelector('.starlight')
  const hello = portrait.querySelector('.hello')
  const header = document.querySelector('header')
  const intro = document.querySelector('.intro')
  const demo = document.querySelector('#try')
  const compact = matchMedia('(max-width:740px)')
  let lens, macro, lights, mesh, pending = 0, motion = cameraMotion(requestRender), previous

  const wheel = wheelMotion(requestRender, reduce)
  function render(now) {
    pending = 0
    const subpixel = wheel(now)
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
    // the editor then reveals the trails on the very first wheel tick.
    const exit = .88
    // A wheel frame has already been eased. Use its fractional position
    // directly, otherwise the camera lags behind the copy by a second spring.
    const progress = (start - rect.top + (subpixel ?? 0))/distance
    const target = active ? Math.max(0, Math.min(exit, progress)) : 0
    const snap = !active || subpixel !== undefined || rect.bottom <= 0 || rect.top >= innerHeight
    const t = motion(now, target, snap)
    if (t === previous && (t > 0 || !compact.matches)) return
    previous = t
    intro.style.setProperty('--copy', 1 - ramp(.16, .30, t))
    const reveal = active ? ramp(.78, exit, t) : 1
    demo.style.setProperty('--copy', reveal)
    intro.style.pointerEvents = t >= .30 ? 'none' : ''
    demo.style.pointerEvents = reveal < .5 ? 'none' : ''
    hello.style.opacity = 1 - ramp(0, .09, t)
    hello.hidden = t >= .09
    if (hello.hidden) hello.open = false

    boo.style.opacity = active ? '0' : ''
    plumage.hidden = t >= exit
    canvas.hidden = !active || t >= .76
    sky.hidden = !active || t <= .46 || plumage.hidden
    detail.hidden = canvas.hidden
    if (canvas.hidden && sky.hidden) return
    const density = Math.min(2, devicePixelRatio, Math.sqrt(2350000/(width*height)))
    const w = Math.round(width*density), h = Math.round(height*density)
    const {pose,x,y,scale} = portraitCamera(t,width,height,box,top,compact.matches,distance)
    detail.hidden = detail.hidden || !pose.macroMix || !macro
    if (!detail.hidden) canvas.hidden = macro(pose,w,h,x*density,y*density,scale*density)
    for (const layer of [canvas,detail,sky]) {
      if (layer.hidden) continue
      layer.style.width = width + 'px'
      layer.style.height = height + 'px'
      layer.style.top = top + 'px'
    }
    if (!canvas.hidden) {
      // Once the atlas texels are enlarged, more fragments cannot
      // reveal more barbs. The two close-ups keep their full density.
      const level = Math.max(0,Math.floor(Math.log2(scale*density)))
      const ratio = density / (2 ** level)
      lens(pose,Math.round(width*ratio),Math.round(height*ratio),x*ratio,y*ratio,scale*ratio)
    }
    if (!sky.hidden) {
      if (sky.width !== w) sky.width = w
      if (sky.height !== h) sky.height = h
      sky.style.backgroundColor = `rgba(0,0,0,${ramp(.69,.76,t)})`
      sky.style.opacity = 1 - reveal
      lights ??= starlight(sky)
      lights?.(t,width,height,density,x,y,BooModel.iris*scale*(98/241))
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
      lens = canvasBird(canvas, photo, mesh)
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
  async function start() {
    if (reduce.matches || lens) return configure()
    mesh = await (prepared ??= BooModel.prepare())
    if (reduce.matches || lens) return configure()
    macro = eyeDetail(detail,refresh)
    try {
      lens = createBird(canvas, photo, mesh)
    } catch (error) {
      console.warn('Drawing Boo without WebGL.', error)
    }
    if (!lens) return software()
    canvas.addEventListener('webglcontextlost',software,{once:true})
    configure()
  }
  let prepared = reduce.matches ? null : BooModel.prepare()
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
