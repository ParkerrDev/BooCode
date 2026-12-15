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

// A point keeps its feather's color and position as the scan reaches it.
// Sample only the final profile. The cut through the crown starts after
// the turn has settled. All motion is a function of scroll, including depth.
function featherCloud(canvas, photo) {
  const side = 224
  const ctx = canvas.getContext('2d', {alpha: false})
  if (!ctx) return
  canvas.width = canvas.height = side
  const half = photo.naturalWidth / 2
  ctx.drawImage(photo, half, half, half, half, 0, 0, side, side)
  const rgba = ctx.getImageData(0, 0, side, side).data
  const points = []
  for (let i = 0; i < side * side; i++) {
    const u = (i % side + (i * .754877666) % 1) / side
    const v = (Math.floor(i / side) + (i * .56984029) % 1) / side
    const x = u - .55, y = v - .22
    const r = Math.hypot(x, y)
    const red = rgba[i * 4], green = rgba[i * 4 + 1], blue = rgba[i * 4 + 2]
    if (r > .42 || red + green + blue < 55) continue
    const depth = Math.sqrt(Math.max(0, 1 - (x / .37) ** 2 - (y / .39) ** 2))
    const seed = (i * .61803398875) % 1
    const angle = i * 2.4
    points.push({x, y, r, red, green, blue, seed, depth, dx:Math.sin(angle), dy:Math.cos(angle)})
  }
  let frame
  return (radius, scale, cx, cy) => {
    const size = Math.min(900, Math.round(canvas.clientWidth * Math.min(1.5, devicePixelRatio)))
    if (!size) return
    if (!frame || frame.width !== size) {
      canvas.width = canvas.height = size
      frame = ctx.createImageData(size, size)
    }
    const pixels = frame.data
    pixels.fill(0)
    for (const p of points) {
      const age = (radius - p.r * scale + .09 * p.seed) / .36
      if (age <= 0 || age >= 1) continue
      const travel = age * age
      const z = travel * (p.depth * .5 + p.seed - .8)
      const projection = size / (1 - z)
      const drift = travel * (.12 + p.seed * .25)
      const x = Math.floor(cx * size + (p.x * scale + p.dx * drift - p.y * age) * projection)
      const y = Math.floor(cy * size + (p.y * scale + p.dy * drift + p.x * age - travel * .16) * projection)
      if (x < 0 || y < 0 || x >= size - 1 || y >= size - 1) continue
      const energy = (1 - age) * (.9 + p.seed * 1.6)
      const tint = Math.min(1, age * 2)
      const red = energy * (p.red + (255 - p.red) * tint)
      const green = energy * (p.green + (84 - p.green) * tint)
      const blue = energy * (p.blue + (184 - p.blue) * tint)
      const at = (y * size + x) * 4
      pixels[at] += red
      pixels[at + 1] += green
      pixels[at + 2] += blue
      if (p.seed < .78) continue
      const next = at + size * 4
      pixels[next] += red * .6
      pixels[next + 1] += green * .6
      pixels[next + 2] += blue * .6
      pixels[at + 4] += red * .6
      pixels[at + 5] += green * .6
      pixels[at + 6] += blue * .6
    }
    ctx.putImageData(frame, 0, 0)
  }
}
