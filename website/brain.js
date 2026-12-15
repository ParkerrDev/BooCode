// Render a stable, screen-sized sample of a continuous particle field.
const vertex = `#version 300 es
precision highp float;
precision highp int;
uniform sampler2D scan;
uniform vec2 angles;
uniform vec3 pointer, wave;
uniform float time, size, exposure;
out vec3 glow;

uint mixBits(uint x) {
  x ^= x >> 16;
  x *= 0x7feb352du;
  x ^= x >> 15;
  x *= 0x846ca68bu;
  return x ^ (x >> 16);
}
mat2 turn(float angle) {
  float c = cos(angle), s = sin(angle);
  return mat2(c, s, -s, c);
}
void main() {
  ivec2 grid = textureSize(scan, 0);
  // A low-discrepancy sequence keeps nearby dots evenly distributed at
  // each detail level without allocating a buffer for the full volume.
  uint index = uint(gl_VertexID);
  vec2 uv = vec2(index * 3242174889u, index * 2447445397u) / 4294967296.;
  vec3 color = textureLod(scan, uv, 0.).rgb;
  if (color.r < 0.065) {
    gl_Position = vec4(2., 2., 2., 1.);
    gl_PointSize = 1.;
    return;
  }

  // Use independent depths across folds so rotating or lighting the field
  // never exposes a stack of parallel slices.
  float ridge = textureLod(scan, uv, 4.5).r;
  float mass = textureLod(scan, uv, 7.2).r;
  float aspect = float(grid.y) / float(grid.x);
  vec2 xy = (uv - .5) * vec2(2., -2. * aspect);
  float radius = length((xy + vec2(.02, -.102)) * vec2(1., 1.46));
  float depth = .37 * (1. - smoothstep(.18, 1.16, radius)) + .19 * mass + .08 * ridge;
  uint seed = mixBits(index);
  float noise = float(seed & 65535u) / 65535.;
  float z = float(seed >> 16) / 65535.;
  float inner = z * z;
  vec3 point = vec3(xy, depth * (1. - inner * .32) - .24);
  point.xz = turn(angles.x) * point.xz;
  point.yz = turn(angles.y) * point.yz;
  point.xy *= 1. + point.z * .06;

  vec2 d = point.xy - pointer.xy;
  float r = length(d);
  float influence = pointer.z * exp(-14. * r * r);
  vec2 radial = point.xy - wave.xy;
  float ring = (length(radial) - wave.z * 1.45) * 8.;
  float pulse = exp(-ring * ring) * max(0., 1. - .74 * wave.z);
  vec2 grain = vec2(noise, z) - .5;
  float flicker = sin(time * 1.6 + xy.x * 6. - xy.y * 3. + noise * 9.);
  float spark = step(.991, noise) * (.6 + .4 * flicker);
  point.xy += influence * (.25 * d + .06 * grain + .45 * spark * grain);
  point.xy += pulse * (.021 * radial + .046 * grain);
  float drift = .001 + .058 * spark;
  point.xy += drift * vec2(flicker, cos(time * 1.2 + 42. * noise));
  gl_Position = vec4(point.x, point.y / aspect, 0., 1.);
  gl_PointSize = size * (.82 + noise * .33 + spark * .64 + influence * .11 + pulse * .13);
  vec3 light = color + vec3(.12, .21, .15) * color.r * (influence + pulse);
  glow = light * exposure * (1.12 - inner * .41) * (1. + .1 * flicker + .45 * pulse + spark);
}`

const fragment = `#version 300 es
precision mediump float;
in vec3 glow;
out vec4 outputColor;
void main() {
  vec2 p = gl_PointCoord * 2. - 1.;
  outputColor = vec4(glow * (1. - smoothstep(.05, 1., dot(p, p))), 1.);
}`

function pointCloud(canvas, image) {
  const gl = canvas.getContext('webgl2', {alpha:false, depth:false, antialias:false})
  if (!gl) return softCloud(canvas, image)
  const program = gl.createProgram()
  for (const [type, source] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]]) {
    const shader = gl.createShader(type)
    gl.shaderSource(shader, source)
    gl.compileShader(shader)
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw Error(gl.getShaderInfoLog(shader))
    gl.attachShader(program, shader)
    gl.deleteShader(shader)
  }
  gl.linkProgram(program)
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw Error(gl.getProgramInfoLog(program))
  gl.useProgram(program)
  gl.bindTexture(gl.TEXTURE_2D, gl.createTexture())
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, image)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE)
  gl.generateMipmap(gl.TEXTURE_2D)
  gl.enable(gl.BLEND)
  gl.blendFunc(gl.ONE, gl.ONE)
  const uniform = name => gl.getUniformLocation(program, name)
  const angle = uniform('angles'), mouse = uniform('pointer'), wave = uniform('wave'), time = uniform('time')
  const size = uniform('size'), exposure = uniform('exposure')
  let count
  return {
    resize(quality) {
      const density = Math.min(2, Math.max(1.6, devicePixelRatio))
      canvas.width = Math.round(canvas.clientWidth * density)
      canvas.height = Math.round(canvas.clientHeight * density)
      const area = canvas.width * canvas.height
      count = Math.round(Math.min(1300000, area * 1.12) * quality)
      const diameter = Math.sqrt(area / count) * 2.05
      gl.uniform1f(size, diameter)
      gl.uniform1f(exposure, .6)
      gl.viewport(0, 0, canvas.width, canvas.height)
    },
    draw(t, x, y, hover, origin, age) {
      gl.uniform2f(angle, .027 * Math.sin(t * .48) - x * .16 * hover, .017 * Math.cos(t * .61) - y * .15 * hover)
      gl.uniform3f(mouse, x, y, hover)
      gl.uniform3f(wave, origin.x, origin.y, age)
      gl.uniform1f(time, t)
      gl.clear(gl.COLOR_BUFFER_BIT)
      gl.drawArrays(gl.POINTS, 0, count)
    }
  }
}

// Without WebGL, draw the same field in software: the vertex shader's
// motion for a fixed sample of points, summed into one image per frame.
function softCloud(canvas, image) {
  const ctx = canvas.getContext('2d')
  if (!ctx) return null
  const aspect = image.naturalHeight / image.naturalWidth
  const sample = width => {
    const tile = document.createElement('canvas')
    tile.width = width
    tile.height = Math.max(2, Math.round(width * aspect))
    const pen = tile.getContext('2d', {willReadFrequently:true})
    pen.imageSmoothingQuality = 'high'
    pen.drawImage(image, 0, 0, tile.width, tile.height)
    const data = pen.getImageData(0, 0, tile.width, tile.height).data
    // Red at a point of the image, blended between the four nearest samples.
    return (u, v) => {
      const x = Math.min(tile.width - 1.001, Math.max(0, u * tile.width - .5))
      const y = Math.min(tile.height - 1.001, Math.max(0, v * tile.height - .5))
      const i = (Math.floor(y) * tile.width + Math.floor(x)) * 4, fx = x % 1, fy = y % 1
      const top = data[i] * (1 - fx) + data[i + 4] * fx
      const low = data[i + tile.width * 4] * (1 - fx) + data[i + tile.width * 4 + 4] * fx
      return (top * (1 - fy) + low * fy) / 255
    }
  }
  const scan = document.createElement('canvas')
  scan.width = 706
  scan.height = Math.round(706 * aspect)
  const pen = scan.getContext('2d', {willReadFrequently:true})
  pen.drawImage(image, 0, 0, scan.width, scan.height)
  const color = pen.getImageData(0, 0, scan.width, scan.height).data
  const ridge = sample(62), mass = sample(10)

  // The same low-discrepancy walk as the shader, kept where the scan is lit.
  // Any prefix of it is evenly spread, so a slow device draws a shorter one.
  const most = 230000, fields = 9
  const dots = new Float32Array(most * fields)
  let kept = 0, tried = 0
  for (; kept < most && tried < 1200000; tried++) {
    const u = tried * .7548776662466927 % 1, v = tried * .5698402909980532 % 1
    const at = (Math.floor(v * scan.height) * scan.width + Math.floor(u * scan.width)) * 4
    if (color[at] < 17) continue
    const x = 2 * u - 1, y = aspect * (1 - 2 * v)
    const radius = Math.hypot(x + .02, (y - .102) * 1.46)
    const fade = Math.min(1, Math.max(0, (radius - .18) / .98))
    const depth = .37 * (1 - fade * fade * (3 - 2 * fade)) + .19 * mass(u, v) + .08 * ridge(u, v)
    const noise = Math.random(), inner = Math.random() ** 2
    dots.set([x, y, depth * (1 - inner * .32) - .24, noise, inner, color[at], color[at + 1], color[at + 2],
      noise > .991 ? 1 : 0], kept++ * fields)
  }
  const lit = kept / tried
  const waves = new Float32Array(1024).map((_, i) => Math.sin(i * Math.PI / 512))
  const wave = angle => waves[Math.floor(angle * 162.97466) & 1023]
  let frame, black, count, gain

  return {
    resize(quality) {
      const width = canvas.clientWidth, height = canvas.clientHeight
      const scale = Math.min(1.5, devicePixelRatio, Math.sqrt(440000 / (width * height)))
      canvas.width = Math.max(2, Math.round(width * scale))
      canvas.height = Math.max(2, Math.round(height * scale))
      frame = ctx.createImageData(canvas.width, canvas.height)
      black = new Uint32Array(frame.data.buffer)
      const area = canvas.width * canvas.height
      count = Math.min(kept, Math.round(area * .66 * quality))
      // Each lit pixel receives the scan's color once, whatever the count.
      gain = 1.5 * lit * area / count
    },
    draw(t, px, py, hover, origin, age) {
      const w = canvas.width, h = canvas.height, out = frame.data
      black.fill(0xff000000)
      const ax = .027 * Math.sin(t * .48) - px * .16 * hover, ay = .017 * Math.cos(t * .61) - py * .15 * hover
      const cx = Math.cos(ax), sx = Math.sin(ax), cy = Math.cos(ay), sy = Math.sin(ay)
      const fading = Math.max(0, 1 - .74 * age), pulsing = age < 1.4, near = hover > .004
      for (let n = 0, i = 0; n < count; n++, i += fields) {
        const x0 = dots[i], y0 = dots[i + 1], z0 = dots[i + 2], noise = dots[i + 3], inner = dots[i + 4]
        let x = cx * x0 - sx * z0, z = sx * x0 + cx * z0
        let y = cy * y0 - sy * z
        z = sy * y0 + cy * z
        x *= 1 + z * .06
        y *= 1 + z * .06
        const flicker = wave(t * 1.6 + x0 * 6 - y0 * 3 + noise * 9)
        const spark = dots[i + 8] * (.6 + .4 * flicker)
        const gx = noise - .5, gy = Math.sqrt(inner) - .5
        let influence = 0, pulse = 0
        if (near) {
          const dx = x - px, dy = y - py, r = dx * dx + dy * dy
          if (r < .5) {
            influence = hover * Math.exp(-14 * r)
            x += influence * (.25 * dx + .06 * gx + .45 * spark * gx)
            y += influence * (.25 * dy + .06 * gy + .45 * spark * gy)
          }
        }
        if (pulsing) {
          const rx = x - origin.x, ry = y - origin.y
          const ring = (Math.hypot(rx, ry) - age * 1.45) * 8
          if (ring > -3 && ring < 3) {
            pulse = Math.exp(-ring * ring) * fading
            x += pulse * (.021 * rx + .046 * gx)
            y += pulse * (.021 * ry + .046 * gy)
          }
        }
        const drift = .001 + .058 * spark
        x += drift * flicker
        y += drift * wave(t * 1.2 + 42 * noise + 1.5708)
        const fx = (x + 1) * .5 * w - .5, fy = (1 - y / aspect) * .5 * h - .5
        const col = Math.floor(fx), row = Math.floor(fy)
        if (col < 0 || row < 0 || col >= w - 1 || row >= h - 1) continue
        const heat = dots[i + 5] * (influence + pulse)
        const power = gain * (1.12 - inner * .41) * (1 + .1 * flicker + .45 * pulse + 3 * spark)
        const r = (dots[i + 5] + .12 * heat) * power, g = (dots[i + 6] + .21 * heat) * power
        const b = (dots[i + 7] + .15 * heat) * power
        const u = fx - col, v = fy - row
        const at = (row * w + col) * 4, under = at + w * 4
        const a = (1 - u) * (1 - v), c = u * (1 - v), d = (1 - u) * v, e = u * v
        out[at] += r * a; out[at + 1] += g * a; out[at + 2] += b * a
        out[at + 4] += r * c; out[at + 5] += g * c; out[at + 6] += b * c
        out[under] += r * d; out[under + 1] += g * d; out[under + 2] += b * d
        out[under + 4] += r * e; out[under + 5] += g * e; out[under + 6] += b * e
      }
      ctx.putImageData(frame, 0, 0)
    }
  }
}

function bindPortrait(art, reduce, setExposed) {
  const scene = art.closest('.scene')
  const portrait = scene.querySelector('.portrait')
  const plumage = portrait.querySelector('.plumage')
  const boo = plumage.querySelector('.boo')
  const feathers = plumage.querySelector('.feathers')
  const hello = portrait.querySelector('.hello')
  const image = art.querySelector('img')
  const aspect = image.naturalHeight / image.naturalWidth
  const compact = matchMedia('(max-width:740px)')
  const frames = ['0% 0%', '100% 0%', '0% 100%', '100% 100%']
  const clamp = value => Math.max(0, Math.min(1, value))
  function ease(start, end, value) {
    const t = clamp((value - start) / (end - start))
    return t * t * (3 - 2 * t)
  }
  const photo = new Image()
  let head, scatter, pending = 0, previous, width
  function render() {
    pending = 0
    const box = scene.getBoundingClientRect()
    const size = portrait.offsetWidth
    const start = compact.matches ? 72 + size * .72 : scene.parentElement.offsetTop
    const distance = compact.matches ? box.height - size + start - 72 : box.height / 2
    const progress = reduce.matches ? 0 : clamp((start - box.top) / Math.max(1, distance))
    if (progress === previous && width === size) return
    previous = progress
    width = size

    // Hold eye contact briefly, then follow the crown back to profile.
    const glance = ease(0, .30, progress) - ease(.34, .57, progress)
    const pose = 3 * (1 - glance)
    boo.style.backgroundPosition = frames[Math.round(pose)]
    head?.set(pose)
    hello.hidden = progress > .1
    if (hello.hidden) hello.open = false

    const approach = ease(.015, .62, progress)
    const pass = ease(.58, .94, progress)
    const scale = 1 + .55 * approach + .78 * pass
    const pan = .07 * ease(.34, .56, progress) - .12 * ease(.56, .81, progress)
    const cx = .55 + .05 * (scale - 1) * glance + pan
    const cy = .22 + .17 * approach
    boo.style.transform = `translate(${(cx - .55) * 100}%,${(cy - .22) * 100}%) scale(${scale})`
    plumage.style.setProperty('--edge', (95 - 43 * approach) + '%')
    plumage.style.setProperty('--tall', (95 - 39 * approach) + '%')

    // The mask, loose feathers and brain share the same point in the skull.
    const radius = .85 * ease(.565, .925, progress)
    const edge = radius * size / scale
    boo.style.maskImage = radius ? `radial-gradient(circle at 55% 22%,transparent ${edge * .68}px,#000 ${edge}px)` : ''
    plumage.hidden = radius >= .85
    feathers.hidden = radius === 0 || plumage.hidden
    if (!feathers.hidden) {
      if (scatter === undefined) {
        try {
          scatter = typeof featherCloud === 'function' && featherCloud(feathers, photo)
        } catch (error) {
          // Some browsers block reading image pixels from a local file.
          console.warn('Revealing the scan without feather particles.', error)
        }
        scatter = scatter || null
      }
      feathers.hidden = !scatter
      scatter?.(radius, scale, cx, cy)
    }
    const alpha = ease(.58, .71, progress)
    const expand = ease(.63, .94, progress)
    const dx = (cx - .5) * (1 - expand)
    const dy = (cy - .5) * (1 - expand) / aspect
    art.style.transform = `translate(${dx * 100}%,${dy * 100}%) scale(${.37 + .63 * expand})`
    portrait.style.setProperty('--scan', alpha)
    art.inert = alpha < .5
    setExposed(alpha > 0)
  }
  function requestRender() {
    if (!pending) pending = requestAnimationFrame(render)
  }
  function configure() {
    scene.classList.toggle('moving', !reduce.matches)
    if (!reduce.matches && typeof headTurner === 'function') head ??= headTurner(boo)
    head?.blinking(!reduce.matches)
    requestRender()
  }
  photo.onerror = () => {
    portrait.classList.add('open')
    boo.hidden = hello.hidden = true
    setExposed(true)
  }
  photo.onload = () => {
    reduce.addEventListener('change', configure)
    const resize = new ResizeObserver(requestRender)
    resize.observe(scene)
    resize.observe(portrait)
    window.addEventListener('scroll', requestRender, {passive:true})
    configure()
  }
  photo.src = 'images/boo.webp'
}

async function animateBrain() {
  const art = document.querySelector('.art')
  const image = art.querySelector('img')
  let canvas = art.querySelector('canvas')
  const cloud = art.querySelector('.cloud')
  const reduce = matchMedia('(prefers-reduced-motion: reduce)')
  await image.decode()
  let view, frame, last, t = 0, age = 2, paused = reduce.matches
  let visible = true, exposed = false, quality = 1, slow = 0
  const target = {x:0, y:0, hover:0}
  let x = 0, y = 0, hover = 0, origin = target

  function tick(now) {
    // No new idle frame faster than the eye needs. Allow 60 Hz for input.
    const limit = age < 1.4 || target.hover || hover > .01 ? 15 : 31
    if (last && now - last < limit) {
      frame = requestAnimationFrame(tick)
      return
    }
    const dt = last ? Math.min((now - last) / 1000, .1) : 0
    last = now
    t += dt
    age = Math.min(2, age + dt)
    const ease = 1 - Math.exp(-12 * dt)
    x += (target.x - x) * ease
    y += (target.y - y) * ease
    hover += (target.hover - hover) * ease
    if (dt > limit * .001 + .022) slow++
    else slow = Math.max(0, slow - 1)
    if (slow > 10 && quality > .3) {
      quality *= .6
      view.resize(quality)
      slow = 0
    }
    view.draw(t, x, y, hover, origin, age)
    if (!art.classList.contains('live')) art.classList.add('live')
    frame = requestAnimationFrame(tick)
  }
  function update() {
    cancelAnimationFrame(frame)
    last = null
    const active = !paused && !!view
    cloud.disabled = !active
    if (active && visible && exposed && !document.hidden) frame = requestAnimationFrame(tick)
    else if (!active) art.classList.remove('live')
  }
  function software() {
    // A canvas that already gave out a WebGL context cannot draw in 2D.
    const fallback = canvas.cloneNode()
    canvas.replaceWith(fallback)
    canvas = fallback
    try {
      return softCloud(canvas, image)
    } catch (error) {
      console.warn('Using the still brain illustration.', error)
      return null
    }
  }
  function init() {
    if (!paused && !view) {
      try {
        view = pointCloud(canvas, image)
      } catch (error) {
        console.warn('Drawing the brain without WebGL.', error)
        view = software()
      }
      view?.resize(quality)
    }
    update()
  }
  function position(event) {
    const box = cloud.getBoundingClientRect()
    return {
      x: 2 * (event.clientX - box.left) / box.width - 1,
      y: (box.height - 2 * (event.clientY - box.top)) / box.width
    }
  }
  cloud.addEventListener('pointermove', event => {
    if (event.pointerType !== 'touch') Object.assign(target, position(event), {hover:1})
  })
  cloud.addEventListener('pointerleave', () => {target.hover = 0})
  cloud.addEventListener('click', event => {
    origin = event.detail ? position(event) : {x:0, y:0}
    age = 0
  })
  reduce.addEventListener('change', () => {paused = reduce.matches; init()})
  document.addEventListener('visibilitychange', update)
  new IntersectionObserver(([entry]) => {visible = entry.isIntersecting; update()}).observe(art)
  new ResizeObserver(() => view?.resize(quality)).observe(art)
  canvas.addEventListener('webglcontextlost', event => {
    event.preventDefault()
    view = null
    update()
    view = software()
    view?.resize(quality)
    update()
  }, {once:true})
  bindPortrait(art, reduce, showing => {
    if (exposed === showing) return
    exposed = showing
    update()
  })
  init()
}
animateBrain().catch(error => console.warn('Using the still brain illustration.', error))
