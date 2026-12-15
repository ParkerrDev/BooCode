'use strict'
// Boo turns his head between four photographs of him (images/boo.webp:
// front, three quarter, half and full profile). For each neighbouring pair,
// images/boo-turn.png stores a smooth correspondence field both ways: the
// front to three quarter field comes from hand placed landmarks (beak tip,
// cere, eyes, forehead, crown, cheeks), the others from optical flow. The
// shader moves both photographs toward the in-between pose and blends them
// late, so the beak, eye and crown travel along one path instead of fading.

// Field range in frame widths for each pair, matching how the PNG was written.
const TURN_RANGE = [119 / 627, 56 / 627, 97 / 627]
// Eye opening per photograph in source pixels: centre, height radius and
// width over height (the front view sees each eye edge on, so it is narrow).
// The far eye shows only in the front view and slides behind the beak.
const NEAR_EYE = [[414, 180, 20, .6], [338, 177, 22, .97], [293, 177, 23, 1.15], [205, 172, 23, 1.08]]
const FAR_EYE = [[224, 182, 21, .62], [188, 172, 12, .5], [188, 172, 0, .5], [188, 172, 0, .5]]

const TURN_SHADER = `
precision highp float;
varying vec2 v;
uniform sampler2D photo, field;
uniform float pair, s, w, range;
uniform vec4 nearEye, farEye;
uniform vec2 aspects;
vec2 shift(vec2 p, float row) {
  vec2 q = clamp(p, vec2(.006), vec2(.994));
  vec2 t = texture2D(field, vec2((pair + q.x) / 3., (row + q.y) / 2.)).rg;
  return (t * 255. - 127.5) / 127.5 * range;
}
vec2 solve(vec2 p, float row, float k) {
  vec2 x = p;
  for (int i = 0; i < 6; i++) x = p - k * shift(x, row);
  return x;
}
vec3 frame(float f, vec2 q) {
  vec2 cell = vec2(mod(f, 2.), floor(f / 2.));
  return texture2D(photo, (cell + clamp(q, vec2(.001), vec2(.999))) * .5).rgb;
}
vec3 pose(vec2 p) {
  vec3 a = frame(pair, solve(p, 0., s));
  vec3 b = frame(pair + 1., solve(p, 1., 1. - s));
  return mix(a, b, w);
}
float pale(vec3 c) {
  return dot(c, vec3(.3, .5, .2)) - 2. * (max(c.r, max(c.g, c.b)) - min(c.r, min(c.g, c.b)));
}
// Birds close mostly with the lower lid. The lid is the bare eye ring skin,
// so it is sampled from the ring just outside the iris, with a crease line.
vec3 lid(vec3 color, vec4 eye, float aspect) {
  if (eye.w <= 0. || eye.z <= 0.) return color;
  vec2 d = (v - eye.xy) / eye.z;
  d.x /= aspect;
  float r = length(d);
  if (r > 1.08) return color;
  float top = -1.1 + 1.38 * eye.w, bottom = 1.1 - .82 * eye.w;
  float px = 1.2 / (eye.z * 627.);
  float cover = max(smoothstep(top + px, top - px, d.y), smoothstep(bottom - px, bottom + px, d.y));
  cover *= smoothstep(1.08, .96, r);
  if (cover <= 0.) return color;
  // Skin tone from the bare ring beside the eye, shaded as a rounded lid
  // with a darker crease where the lids meet. The photo's own fine grain
  // under the lid keeps it from looking flat.
  // The ring is the palest thing around the eye: take the two palest of
  // eight samples just outside the iris, so feathers never tint the lid.
  vec3 best = vec3(0.), next = vec3(0.);
  for (int i = 0; i < 8; i++) {
    float a = float(i) * .785398;
    vec3 c = pose(eye.xy + vec2(cos(a) * aspect, sin(a)) * eye.z * 1.22);
    float l = pale(c);
    if (l > pale(best)) { next = best; best = c; }
    else if (l > pale(next)) next = c;
  }
  vec3 skin = (best + next) * .5;
  float meet = mix(top, bottom, .5);
  float edge = min(abs(d.y - top), abs(d.y - bottom));
  float shade = 1. - .18 * dot(d, d);
  float grain = dot(color, vec3(.3, .5, .2)) - .35;
  skin *= shade * (.8 + .2 * smoothstep(0., .28, edge)) * (1. + .12 * grain);
  skin *= 1. - .25 * (1. - smoothstep(0., .06, abs(d.y - meet))) * eye.w;
  return mix(color, skin, cover);
}
void main() {
  vec3 color = pose(v);
  color = lid(color, nearEye, aspects.x);
  color = lid(color, farEye, aspects.y);
  gl_FragColor = vec4(color, 1.);
}`

function headTurner(boo) {
  const canvas = document.createElement('canvas')
  canvas.setAttribute('aria-hidden', 'true')
  const gl = canvas.getContext('webgl', {alpha: false, antialias: false, preserveDrawingBuffer: true})
  if (!gl) return null
  const program = gl.createProgram()
  for (const [type, text] of [[gl.VERTEX_SHADER,
    'attribute vec2 a;varying vec2 v;void main(){v=vec2(a.x+1.,1.-a.y)*.5;gl_Position=vec4(a,0.,1.);}'],
  [gl.FRAGMENT_SHADER, TURN_SHADER]]) {
    const shader = gl.createShader(type)
    gl.shaderSource(shader, text)
    gl.compileShader(shader)
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) return null
    gl.attachShader(program, shader)
  }
  gl.bindAttribLocation(program, 0, 'a')
  gl.linkProgram(program)
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return null
  gl.useProgram(program)
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer())
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW)
  gl.enableVertexAttribArray(0)
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0)
  const at = name => gl.getUniformLocation(program, name)
  const u = Object.fromEntries(['photo', 'field', 'pair', 's', 'w', 'range', 'nearEye', 'farEye', 'aspects'].map(n => [n, at(n)]))
  gl.pixelStorei(gl.UNPACK_COLORSPACE_CONVERSION_WEBGL, gl.NONE)
  gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false)

  function texture(unit, image) {
    gl.activeTexture(gl.TEXTURE0 + unit)
    gl.bindTexture(gl.TEXTURE_2D, gl.createTexture())
    for (const p of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, p, gl.CLAMP_TO_EDGE)
    for (const p of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, p, gl.LINEAR)
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGB, gl.RGB, gl.UNSIGNED_BYTE, image)
  }
  const load = src => new Promise((resolve, reject) => {
    const image = new Image()
    image.onload = () => resolve(image)
    image.onerror = reject
    image.src = src
  })
  let allowed = false, ready = false, turn = 3, closure = 0, blinkAt = 0, timer = 0, pending = 0
  const ease = (a, b, x) => {
    const t = Math.max(0, Math.min(1, (x - a) / (b - a)))
    return t * t * (3 - 2 * t)
  }
  const eye = (list, pair, s) => {
    const [a, b] = [list[pair], list[pair + 1]]
    return a.map((value, i) => (value + (b[i] - value) * s) / (i < 3 ? 627 : 1))
  }

  function draw() {
    pending = 0
    if (!ready) return
    const size = Math.min(1254, Math.round(boo.clientWidth * Math.min(2, devicePixelRatio || 1)))
    if (size && canvas.width !== size) canvas.width = canvas.height = size
    gl.viewport(0, 0, canvas.width, canvas.height)
    const pair = Math.min(2, Math.floor(turn)), s = turn - pair
    gl.uniform1f(u.pair, pair)
    gl.uniform1f(u.s, s)
    gl.uniform1f(u.w, ease(.3, .7, s))
    gl.uniform1f(u.range, TURN_RANGE[pair])
    const near = eye(NEAR_EYE, pair, s), far = eye(FAR_EYE, pair, s)
    gl.uniform4f(u.nearEye, near[0], near[1], near[2], closure)
    gl.uniform4f(u.farEye, far[0], far[1], far[2], pair === 0 ? closure * (1 - ease(.2, .6, s)) : 0)
    gl.uniform2f(u.aspects, near[3], far[3])
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4)
    boo.dataset.turn = turn.toFixed(3)
    boo.dataset.blink = closure.toFixed(2)
  }
  const request = () => { if (!pending) pending = requestAnimationFrame(draw) }

  // A blink lasts about 150 ms: the lid closes faster than it opens.
  function blink(now) {
    if (!allowed) {
      closure = blinkAt = 0
      return draw()
    }
    if (!blinkAt) blinkAt = now
    const t = (now - blinkAt) / 1000
    closure = t < .06 ? ease(0, .06, t) : 1 - ease(.09, .19, t)
    draw()
    if (t < .19) requestAnimationFrame(blink)
    else {
      closure = 0
      blinkAt = 0
      draw()
      schedule(Math.random() < .2 ? 260 : 2600 + Math.random() * 4200)
    }
  }
  function schedule(delay) {
    clearTimeout(timer)
    if (!allowed) return
    timer = setTimeout(() => {
      const box = boo.getBoundingClientRect()
      const seen = box.bottom > 0 && box.top < innerHeight && +getComputedStyle(boo).opacity > .1
      if (allowed && seen && !document.hidden) requestAnimationFrame(blink)
      else schedule(1500)
    }, delay)
  }

  // Without a context the photographs underneath (the CSS sprite) take over.
  canvas.addEventListener('webglcontextlost', () => {
    ready = allowed = false
    clearTimeout(timer)
    canvas.remove()
    boo.classList.remove('turning')
  })
  Promise.all([load('images/boo.webp'), load('images/boo-turn.png')]).then(([photo, field]) => {
    texture(0, photo)
    texture(1, field)
    gl.uniform1i(u.photo, 0)
    gl.uniform1i(u.field, 1)
    ready = true
    boo.prepend(canvas)
    draw()
    boo.classList.add('turning')
  }).catch(error => console.warn('Boo keeps the four still poses.', error))
  const api = {
    set(value) {
      if (value === turn) return
      turn = Math.max(0, Math.min(3, value))
      request()
    },
    blinking(on) {
      if (allowed === on) return
      allowed = on
      closure = 0
      if (on) schedule(1200)
      else clearTimeout(timer)
      request()
    },
    // For the site checks: draw one pose and lid position immediately.
    hold(value, lids) {
      turn = value
      closure = lids
      draw()
    }
  }
  boo.head = api
  return api
}

// Keep the optical center at the near pupil as the camera changes lenses.
// The pupil moves with the head until it settles in the three-quarter pose.
const EYE = {x: 338 / 627, y: 177 / 627, radius: 22 / 627}

function ramp(from, to, t) {
  const f = Math.max(0, Math.min(1, (t - from) / (to - from)))
  return f * f * (3 - 2 * f)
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

// Cut a soft edge once per source texture. Only the visible viewport is
// redrawn on scroll, even when the virtual image is many screens across.
function detail(src, x, y, radius, refresh) {
  const image = new Image()
  const tile = document.createElement('canvas')
  let ready = false
  image.onload = () => {
    const side = image.naturalWidth
    tile.width = tile.height = side
    const ctx = tile.getContext('2d')
    if (!ctx) return
    ctx.drawImage(image, 0, 0)
    const mask = ctx.createRadialGradient(x, y, side * .26, x, y, side * .45)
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

function eyeLens(canvas, refresh) {
  const ctx = canvas.getContext('2d')
  if (!ctx) return null
  const flight = starlight()
  const crown = detail('images/boo-crown.webp', 648, 573, 97, refresh)
  const eye = detail('images/boo-eye.webp', 618, 623, 241, refresh)
  return (t, width, height, x, y, irisRadius, tilt) => {
    const span = Math.max(width, height)
    const density = Math.min(2, devicePixelRatio, Math.sqrt(2350000 / (width * height)))
    const w = Math.round(width * density), h = Math.round(height * density)
    if (w !== canvas.width || h !== canvas.height) {
      canvas.width = w
      canvas.height = h
    }
    ctx.setTransform(density, 0, 0, density, 0, 0)
    ctx.clearRect(0, 0, width, height)
    const reach = irisRadius * (98 / 241)
    ctx.translate(x, y)
    ctx.save()
    ctx.rotate(tilt)
    crown(ctx, irisRadius)
    ctx.globalAlpha = ramp(.32, .466, t)
    eye(ctx, irisRadius)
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
