'use strict'

// A single profile, lit and textured in its rest pose. All distances below
// are in the 627 px square at the bottom right of the portrait sheet.
const SIDE = 627
const EYE = {x:205, y:172, radius:22}

function ramp(from, to, t) {
  const f = Math.max(0, Math.min(1, (t - from) / (to - from)))
  return f * f * (3 - 2 * f)
}

// Orthographic head model. The bill sits in front of the neck, below the
// brow. The near cheek and eye have the longest lever arm about the spine.
// The joints taper off across the ruff, leaving the shoulders planted.
function vertexAt(u, v) {
  const x = u - 313, y = v - 221
  const dome = 180 - (x + 33) ** 2 / 548 - (y + 2) ** 2 / 224
  const cheek = ramp(104, 223, u) * ramp(86, 162, v)
  const bill = 52 + 47 * ramp(244, 347, v)
  const brow = ramp(85, 165, v) * ramp(214, 143, u) * ramp(367, 342, v)
  const neck = ramp(479, 287, v)
  const z = Math.max(0, dome + (bill - dome) * (1 - cheek) * brow)
  return {u, v, x, y, z, neck}
}

function project(p, yaw, pitch, roll) {
  const a = yaw * p.neck, b = pitch * p.neck, c = roll * p.neck
  const x = p.x * Math.cos(a) + p.z * Math.sin(a)
  const z = p.z * Math.cos(a) - p.x * Math.sin(a)
  const y = p.y * Math.cos(b) - z * Math.sin(b)
  p.sx = 313 + x * Math.cos(c) - y * Math.sin(c)
  p.sy = 221 + x * Math.sin(c) + y * Math.cos(c)
}

// Rasterize at the source resolution on both GPU and software-only browsers.
// Scan the projected triangles at pixel centers, carrying the original
// texture coordinates along each row. No intermediate poses are cached.
function rasterizer(input, output) {
  const rgb = new Uint32Array(input.data.buffer)
  const pixels = new Uint32Array(output.data.buffer)
  const rb = 0xff00ff, g = 0x00ff00
  function mix(a, b, t) {
    const r = (a & rb) * (256 - t) + (b & rb) * t
    const green = (a & g) * (256 - t) + (b & g) * t
    return ((r >>> 8) & rb) | ((green >>> 8) & g)
  }
  return (a, b, c) => {
    const bx = b.sx - a.sx, by = b.sy - a.sy
    const cx = c.sx - a.sx, cy = c.sy - a.sy
    const det = bx * cy - cx * by
    if (det <= 0) return
    const du = ((b.u - a.u) * cy - (c.u - a.u) * by) / det
    const dv = ((b.v - a.v) * cy - (c.v - a.v) * by) / det
    if (a.sy > b.sy) [a, b] = [b, a]
    if (b.sy > c.sy) [b, c] = [c, b]
    if (a.sy > b.sy) [a, b] = [b, a]
    const end = Math.min(SIDE, Math.ceil(c.sy - .5))
    for (let y = Math.max(0, Math.ceil(a.sy - .5)); y < end; y++) {
      const t = (y + .5 - a.sy) / (c.sy - a.sy)
      const x1 = a.sx + (c.sx - a.sx) * t
      const left = y + .5 < b.sy ? a : b, right = left === a ? b : c
      const x2 = left.sx + (right.sx - left.sx) * (y + .5 - left.sy) / (right.sy - left.sy)
      const start = Math.max(0, Math.ceil(Math.min(x1, x2) - .5))
      const stop = Math.min(SIDE, Math.ceil(Math.max(x1, x2) - .5))
      let u = a.u + (c.u - a.u) * t + du * (start + .5 - x1) - .5
      let v = a.v + (c.v - a.v) * t + dv * (start + .5 - x1) - .5
      for (let x = start; x < stop; x++, u += du, v += dv) {
        const i = (v | 0) * SIDE + (u | 0)
        const fx = (u - (u | 0)) * 256 | 0, fy = (v - (v | 0)) * 256 | 0
        const top = mix(rgb[i], rgb[i + 1], fx)
        const bottom = mix(rgb[i + SIDE], rgb[i + SIDE + 1], fx)
        pixels[y * SIDE + x] = mix(top, bottom, fy) | 0xff000000
      }
    }
  }
}

function headModel(photo) {
  const surface = document.createElement('canvas')
  surface.width = surface.height = SIDE
  const ctx = surface.getContext('2d', {willReadFrequently:true})
  if (!ctx) return null
  ctx.drawImage(photo, -SIDE, -SIDE)
  const edge = ctx.createLinearGradient(0, SIDE * .73, 0, SIDE * .99)
  edge.addColorStop(0, '#000')
  edge.addColorStop(1, 'transparent')
  ctx.globalCompositeOperation = 'destination-in'
  ctx.fillStyle = edge
  let input
  try {
    input = ctx.getImageData(0, 0, SIDE, SIDE)
  } catch (error) {
    // Some browsers prohibit reading pixels when opening index.html from disk.
    // Keep the camera and head tilt available on the unmodified profile.
    if (error.name !== 'SecurityError') throw error
    ctx.fillRect(0, 0, SIDE, SIDE)
    return turn => ({surface, x:EYE.x, y:EYE.y, roll:0, tilt:-.16 * Math.sin(turn * Math.PI)})
  }
  const output = ctx.createImageData(SIDE, SIDE)
  const draw = rasterizer(input, output)
  const grid = []
  const stride = 12, columns = (SIDE - 3) / stride + 1
  for (let v = 1; v < SIDE - 1; v += stride) {
    for (let u = 1; u < SIDE - 1; u += stride) grid.push(vertexAt(u, v))
  }
  const pupil = vertexAt(EYE.x, EYE.y)
  let lastTurn
  return turn => {
    const nod = Math.sin(Math.PI * turn)
    const yaw = turn * .561
    const pitch = .076 * nod + .033 * turn
    const roll = -.16 * nod - .055 * turn
    if (turn !== lastTurn) {
      project(pupil, yaw, pitch, roll)
      for (const p of grid) project(p, yaw, pitch, roll)
      output.data.fill(0)
      for (let i = columns + 1; i < grid.length; i++) {
        if (i % columns === 0) continue
        draw(grid[i - columns - 1], grid[i - columns], grid[i])
        draw(grid[i - columns - 1], grid[i], grid[i - 1])
      }
      ctx.putImageData(output, 0, 0)
      ctx.fillRect(0, 0, SIDE, SIDE)
      lastTurn = turn
    }
    return {surface, x:pupil.sx, y:pupil.sy, roll, tilt:0}
  }
}

// A short flight through the pupil. Every light has a position in space.
// Project both ends of its exposure so nearby lights leave longer trails.
function starlight() {
  const stars = []
  let seed = 3784
  const random = () => {
    seed = Math.imul(seed, 16807) >>> 0
    return seed / 4294967296
  }
  for (let i = 0; i < 5400; i++) {
    const a = random() * Math.PI * 2
    const r = .12 + .7 * random() ** 2
    const z = random() * 6
    stars.push({x: r * Math.cos(a), y: r * Math.sin(a), z, shine: random() ** 5})
  }
  const colors = ['#ff973b', '#ffd287', '#ff8156', '#ff427d', '#c197ff', '#fff1dd']
  return (ctx, t, reach, span) => {
    const burst = ramp(.5, .67, t) * (1 - ramp(.69, .88, t))
    if (!burst) return
    const distance = ramp(.47, .91, t) * 6.5
    const focus = span * (.23 + .28 * ramp(.54, .81, t))
    const tint = ramp(.57, .75, t)
    ctx.save()
    ctx.globalCompositeOperation = 'lighter'
    ctx.lineCap = 'round'
    ctx.rotate(.55 * tint)
    for (const star of stars) {
      const z = star.z + 1.4 - distance
      if (z < .06 || z > 4) continue
      const size = focus / z
      const x = star.x * size, y = star.y * size, r = Math.hypot(x, y)
      if (r > reach) continue
      const light = (1 - ramp(2, 4, z)) * (1 - ramp(reach * .76, reach, r))
      const band = star.shine > .86 ? 5 : Math.floor(2.3 * star.shine + 2.6 * tint)
      const tail = z / (z + .09 * burst * (.1 + star.shine))
      ctx.globalAlpha = light * burst * (.28 + .65 * star.shine)
      ctx.strokeStyle = colors[band]
      ctx.lineWidth = Math.min(2, .35 + star.shine * .9 / z)
      ctx.beginPath()
      ctx.moveTo(x, y)
      ctx.lineTo(x * tail, y * tail)
      ctx.stroke()
    }
    ctx.restore()
  }
}

function detail(src, x, y, radius, inner, outer, refresh) {
  const image = new Image()
  const tile = document.createElement('canvas')
  let ready = false
  image.onload = () => {
    const side = image.naturalWidth
    tile.width = tile.height = side
    const ctx = tile.getContext('2d')
    if (!ctx) return
    ctx.drawImage(image, 0, 0)
    const mask = ctx.createRadialGradient(x, y, inner, x, y, outer)
    mask.addColorStop(0, '#000')
    mask.addColorStop(1, 'transparent')
    ctx.globalCompositeOperation = 'destination-in'
    ctx.fillStyle = mask
    ctx.fillRect(0, 0, side, side)
    ready = true
    refresh()
  }
  image.src = src
  return (ctx, irisRadius) => {
    if (!ready) return
    const ratio = irisRadius / radius
    const size = tile.width * ratio
    ctx.drawImage(tile, -x * ratio, -y * ratio, size, size)
  }
}

// The feathers, eyelids, iris and catchlight share one optical axis from
// the first frame. Their edges are feathered in space, never in time.
function eyeLens(canvas, photo, refresh) {
  const ctx = canvas.getContext('2d')
  if (!ctx) return null
  const head = headModel(photo)
  if (!head) return null
  const flight = starlight()
  const crown = detail('images/boo-crown.webp', 648, 573, 97, 184, 397, refresh)
  const eye = detail('images/boo-eye.webp', 618, 623, 241, 299, 544, refresh)
  return (t, width, height, x, y, scale, turn, tilt, blink) => {
    const span = Math.max(width, height)
    const density = Math.min(2, devicePixelRatio, Math.sqrt(2350000 / (width * height)))
    const w = Math.round(width * density), h = Math.round(height * density)
    if (w !== canvas.width || h !== canvas.height) {
      canvas.width = w
      canvas.height = h
    }
    const pose = head(turn)
    const irisRadius = EYE.radius * scale
    const reach = irisRadius * (98 / 241)
    ctx.setTransform(density, 0, 0, density, 0, 0)
    ctx.clearRect(0, 0, width, height)
    ctx.translate(x, y)
    ctx.save()
    ctx.imageSmoothingQuality = 'medium'
    ctx.rotate(tilt + pose.tilt)
    ctx.scale(scale, scale)
    ctx.drawImage(pose.surface, -pose.x, -pose.y)
    ctx.rotate(pose.roll)
    ctx.scale(1 - .062 * (1 - turn), 1)
    crown(ctx, EYE.radius)
    eye(ctx, EYE.radius)
    if (blink > 0) eyelids(ctx, blink)
    ctx.restore()
    const flare = ramp(.46, .63, t) * (1 - ramp(.66, .78, t))
    if (flare > 0) {
      ctx.save()
      const glow = ctx.createRadialGradient(0, 0, 0, 0, 0, reach * 1.65)
      glow.addColorStop(0, '#ff386615')
      glow.addColorStop(.39, '#ff63301a')
      glow.addColorStop(.59, '#ff75335c')
      glow.addColorStop(.61, '#ffc96873')
      glow.addColorStop(.68, '#fe79221a')
      glow.addColorStop(1, 'transparent')
      ctx.globalCompositeOperation = 'lighter'
      ctx.globalAlpha = flare
      ctx.fillStyle = glow
      ctx.fillRect(-width, -height, width * 2, height * 2)
      ctx.restore()
    }
    flight(ctx, t, reach, span)
  }
}

// Keep blinks on the resting portrait. The lower lid travels farther.
function eyelids(ctx, closure) {
  const r = EYE.radius
  ctx.save()
  ctx.beginPath()
  ctx.arc(0, 0, r * 1.06, 0, 2 * Math.PI)
  ctx.clip()
  const skin = ctx.createRadialGradient(-4, -6, 0, 0, 0, r * 1.2)
  skin.addColorStop(0, '#cdaa83')
  skin.addColorStop(.8, '#9c7358')
  skin.addColorStop(1, '#473124')
  ctx.fillStyle = skin
  ctx.strokeStyle = '#493324'
  for (const side of [-1, 1]) {
    const edge = side * r * 1.08 * (1 - closure) - 4 * closure
    ctx.beginPath()
    ctx.moveTo(-r * 1.1, edge)
    ctx.quadraticCurveTo(0, edge + 5 * closure, r * 1.1, edge)
    ctx.lineTo(r * 1.1, side * r * 1.1)
    ctx.lineTo(-r * 1.1, side * r * 1.1)
    ctx.fill()
    ctx.stroke()
  }
  ctx.restore()
}
