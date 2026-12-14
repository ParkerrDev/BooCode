'use strict'
// Boo turns his head between four photographs of him (images/boo.webp:
// front, three quarter, half and full profile). For each neighbouring pair,
// images/boo-turn.png stores where every point of one photograph goes in the
// other, both ways (assets/boo/build.py writes it from hand placed landmarks
// and optical flow). Each photograph is drawn as a fine mesh moved part way
// along its field. Where the mesh folds over itself, the part that moves left
// fastest is nearest the camera (the beak passing the far cheek) and covers
// the rest, so nothing shows through twice. The two moved photographs are
// then blended, each point taking more from the one that is stretched less.

// Field range in frame widths for each pair, matching how the PNG was written.
const TURN_RANGE = [144 / 627, 57 / 627, 97 / 627]
// Mesh vertices per side of each field tile.
const TILE = 128
// Eye opening per photograph in source pixels: centre, height radius and
// width over height (the front view sees each eye edge on, so it is narrow).
// The far eye shows only in the front view and slides behind the beak.
const NEAR_EYE = [[414, 180, 20, .6], [338, 177, 22, .97], [293, 177, 23, 1.15], [205, 172, 23, 1.08]]
const FAR_EYE = [[224, 182, 21, .62], [188, 172, 12, .5], [188, 172, 0, .5], [188, 172, 0, .5]]

// One photograph moved a share k of the way along its field. The depth is
// how far a point has moved left: nearer points travel further in a turn.
const MESH_VERTEX = `
attribute vec2 base, flow, bend;
uniform float k, side, cell;
varying vec2 uv;
varying float q;
void main() {
  vec2 p = base + k * flow;
  float area = 1. + k * bend.x + k * k * bend.y;
  q = step(0., area) / max(area * area, 1.);
  uv = (vec2(mod(cell, 2.), floor(cell / 2.)) + base) * .5;
  gl_Position = vec4(p.x * 2. - 1., 1. - p.y * 2., clamp(side * k * flow.x * 2., -1., 1.), 1.);
}`
const MESH_FRAGMENT = `
precision mediump float;
uniform sampler2D photo;
varying vec2 uv;
varying float q;
void main() { gl_FragColor = vec4(texture2D(photo, uv).rgb, q); }`

const TURN_SHADER = `
precision highp float;
varying vec2 v;
uniform sampler2D before, after;
uniform float w;
uniform vec4 nearEye, farEye;
uniform vec2 aspects;
// Both moved photographs, each weighted by how little it was stretched.
vec3 pose(vec2 p) {
  vec2 at = vec2(p.x, 1. - p.y);
  vec4 a = texture2D(before, at), b = texture2D(after, at);
  float qa = (1. - w) * a.a, qb = w * b.a;
  return (a.rgb * qa + b.rgb * qb) / max(qa + qb, 1e-4);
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
  // Shaded as a rounded lid with a darker crease where the lids meet; the
  // photo's own fine grain under the lid keeps it from looking flat.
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

// Bird timing: the head rests on each photograph and moves between them
// quickly, still following the page. Positions are a pure function of the
// scroll, so the same place on the page always shows the same pose.
function birdTiming(value) {
  const whole = Math.max(0, Math.min(3, value))
  const pose = Math.min(2, Math.floor(whole))
  const t = Math.max(0, Math.min(1, (whole - pose - .18) / .64))
  return pose + t * t * t * (t * (6 * t - 15) + 10)
}

function compile(gl, vertex, fragment, names) {
  const program = gl.createProgram()
  for (const [type, text] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]]) {
    const shader = gl.createShader(type)
    gl.shaderSource(shader, text)
    gl.compileShader(shader)
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) return null
    gl.attachShader(program, shader)
  }
  names.attributes.forEach((name, i) => gl.bindAttribLocation(program, i, name))
  gl.linkProgram(program)
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return null
  const u = Object.fromEntries(names.uniforms.map(n => [n, gl.getUniformLocation(program, n)]))
  return {program, u}
}

// The field tile for one pair and direction as mesh vertices: position,
// motion and the two terms of how the local area changes along the motion.
function meshFrom(pixels, width, pair, row) {
  const data = new Float32Array(TILE * TILE * 6)
  const range = TURN_RANGE[pair], step = 1 / (TILE - 1)
  const motion = (i, j) => {
    const x = Math.max(0, Math.min(TILE - 1, i)), y = Math.max(0, Math.min(TILE - 1, j))
    const at = ((row * TILE + y) * width + pair * TILE + x) * 4
    return [(pixels[at] - 127.5) / 127.5 * range, (pixels[at + 1] - 127.5) / 127.5 * range]
  }
  for (let j = 0; j < TILE; j++) {
    for (let i = 0; i < TILE; i++) {
      const [fx, fy] = motion(i, j)
      const [lx, ly] = motion(i - 1, j), [rx, ry] = motion(i + 1, j)
      const [ux, uy] = motion(i, j - 1), [dx, dy] = motion(i, j + 1)
      const across = (i > 0 && i < TILE - 1 ? 2 : 1) * step, down = (j > 0 && j < TILE - 1 ? 2 : 1) * step
      const xx = (rx - lx) / across, yx = (ry - ly) / across, xy = (dx - ux) / down, yy = (dy - uy) / down
      data.set([i * step, j * step, fx, fy, xx + yy, xx * yy - xy * yx], (j * TILE + i) * 6)
    }
  }
  return data
}

function meshIndices() {
  const index = new Uint16Array((TILE - 1) * (TILE - 1) * 6)
  let n = 0
  for (let j = 0; j < TILE - 1; j++) {
    for (let i = 0; i < TILE - 1; i++) {
      const a = j * TILE + i
      index.set([a, a + 1, a + TILE, a + 1, a + TILE + 1, a + TILE], n)
      n += 6
    }
  }
  return index
}

// An offscreen colour and depth target the size of the canvas.
function target(gl, unit) {
  const texture = gl.createTexture(), depth = gl.createRenderbuffer(), frame = gl.createFramebuffer()
  let size = 0
  return {
    texture,
    bind(next) {
      gl.bindFramebuffer(gl.FRAMEBUFFER, frame)
      if (size === next) return
      size = next
      gl.activeTexture(gl.TEXTURE0 + unit)
      gl.bindTexture(gl.TEXTURE_2D, texture)
      for (const p of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, p, gl.CLAMP_TO_EDGE)
      for (const p of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, p, gl.LINEAR)
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, size, size, 0, gl.RGBA, gl.UNSIGNED_BYTE, null)
      gl.bindRenderbuffer(gl.RENDERBUFFER, depth)
      gl.renderbufferStorage(gl.RENDERBUFFER, gl.DEPTH_COMPONENT16, size, size)
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, texture, 0)
      gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER, depth)
    }
  }
}

function headTurner(boo) {
  const canvas = document.createElement('canvas')
  canvas.setAttribute('aria-hidden', 'true')
  const gl = canvas.getContext('webgl', {alpha: false, antialias: false, depth: false, preserveDrawingBuffer: true})
  if (!gl) return null
  const mesh = compile(gl, MESH_VERTEX, MESH_FRAGMENT, {attributes: ['base', 'flow', 'bend'], uniforms: ['photo', 'k', 'side', 'cell']})
  const blend = compile(gl, 'attribute vec2 a;varying vec2 v;void main(){v=vec2(a.x+1.,1.-a.y)*.5;gl_Position=vec4(a,0.,1.);}',
    TURN_SHADER, {attributes: ['a'], uniforms: ['before', 'after', 'w', 'nearEye', 'farEye', 'aspects']})
  if (!mesh || !blend) return null
  const quad = gl.createBuffer()
  gl.bindBuffer(gl.ARRAY_BUFFER, quad)
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW)
  const indices = gl.createBuffer()
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, indices)
  gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, meshIndices(), gl.STATIC_DRAW)
  const count = (TILE - 1) * (TILE - 1) * 6
  const before = target(gl, 2), after = target(gl, 3)
  gl.pixelStorei(gl.UNPACK_COLORSPACE_CONVERSION_WEBGL, gl.NONE)
  gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false)
  gl.useProgram(blend.program)
  gl.uniform1i(blend.u.before, 2)
  gl.uniform1i(blend.u.after, 3)
  gl.useProgram(mesh.program)
  gl.uniform1i(mesh.u.photo, 0)
  gl.depthFunc(gl.LESS)

  const load = src => new Promise((resolve, reject) => {
    const image = new Image()
    image.onload = () => resolve(image)
    image.onerror = reject
    image.src = src
  })
  const meshes = []
  let allowed = false, ready = false, turn = 3, closure = 0, blinkAt = 0, timer = 0, pending = 0
  const ease = (a, b, x) => {
    const t = Math.max(0, Math.min(1, (x - a) / (b - a)))
    return t * t * (3 - 2 * t)
  }
  const eye = (list, pair, s) => {
    const [a, b] = [list[pair], list[pair + 1]]
    return a.map((value, i) => (value + (b[i] - value) * s) / (i < 3 ? 627 : 1))
  }

  // Draw one photograph moved a share k along a field into an offscreen target.
  function moved(into, size, buffer, k, side, cell) {
    into.bind(size)
    gl.viewport(0, 0, size, size)
    gl.clearColor(0, 0, 0, 0)
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT)
    gl.enable(gl.DEPTH_TEST)
    gl.useProgram(mesh.program)
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer)
    for (let i = 0; i < 3; i++) {
      gl.enableVertexAttribArray(i)
      gl.vertexAttribPointer(i, 2, gl.FLOAT, false, 24, i * 8)
    }
    gl.uniform1f(mesh.u.k, k)
    gl.uniform1f(mesh.u.side, side)
    gl.uniform1f(mesh.u.cell, cell)
    gl.drawElements(gl.TRIANGLES, count, gl.UNSIGNED_SHORT, 0)
  }

  function draw() {
    pending = 0
    if (!ready) return
    const size = Math.min(1254, Math.round(boo.clientWidth * Math.min(2, devicePixelRatio || 1)))
    if (!size) return
    if (canvas.width !== size) canvas.width = canvas.height = size
    const pair = Math.min(2, Math.floor(turn)), s = turn - pair, w = ease(.3, .7, s)
    if (w < 1) moved(before, size, meshes[pair][0], s, 1, pair)
    if (w > 0) moved(after, size, meshes[pair][1], 1 - s, -1, pair + 1)
    gl.bindFramebuffer(gl.FRAMEBUFFER, null)
    gl.viewport(0, 0, size, size)
    gl.disable(gl.DEPTH_TEST)
    gl.useProgram(blend.program)
    gl.bindBuffer(gl.ARRAY_BUFFER, quad)
    gl.disableVertexAttribArray(1)
    gl.disableVertexAttribArray(2)
    gl.enableVertexAttribArray(0)
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0)
    gl.activeTexture(gl.TEXTURE2)
    gl.bindTexture(gl.TEXTURE_2D, before.texture)
    gl.activeTexture(gl.TEXTURE3)
    gl.bindTexture(gl.TEXTURE_2D, after.texture)
    gl.uniform1f(blend.u.w, w)
    const near = eye(NEAR_EYE, pair, s), far = eye(FAR_EYE, pair, s)
    gl.uniform4f(blend.u.nearEye, near[0], near[1], near[2], closure)
    gl.uniform4f(blend.u.farEye, far[0], far[1], far[2], pair === 0 ? closure * (1 - ease(.2, .6, s)) : 0)
    gl.uniform2f(blend.u.aspects, near[3], far[3])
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
    const reader = document.createElement('canvas')
    reader.width = field.naturalWidth
    reader.height = field.naturalHeight
    const pen = reader.getContext('2d', {willReadFrequently: true})
    pen.drawImage(field, 0, 0)
    const pixels = pen.getImageData(0, 0, reader.width, reader.height).data
    for (let pair = 0; pair < 3; pair++) {
      meshes.push([0, 1].map(row => {
        const buffer = gl.createBuffer()
        gl.bindBuffer(gl.ARRAY_BUFFER, buffer)
        gl.bufferData(gl.ARRAY_BUFFER, meshFrom(pixels, reader.width, pair, row), gl.STATIC_DRAW)
        return buffer
      }))
    }
    gl.activeTexture(gl.TEXTURE0)
    gl.bindTexture(gl.TEXTURE_2D, gl.createTexture())
    for (const p of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, p, gl.CLAMP_TO_EDGE)
    for (const p of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, p, gl.LINEAR)
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGB, gl.RGB, gl.UNSIGNED_BYTE, photo)
    ready = true
    boo.prepend(canvas)
    draw()
    boo.classList.add('turning')
  }).catch(error => console.warn('Boo keeps the four still poses.', error))
  const api = {
    // The page's head position, 0 facing the reader to 3 in profile.
    set(value) {
      const next = birdTiming(value)
      if (next === turn) return
      turn = next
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
      turn = Math.max(0, Math.min(3, value))
      closure = lids
      draw()
    }
  }
  boo.head = api
  return api
}
