'use strict'

// Right, down and forward basis vectors for the neck joint and shoulders.
function orientation(yaw, pitch, roll) {
  const a = Math.sin(yaw), b = Math.cos(yaw), c = Math.sin(pitch)
  const d = Math.cos(pitch), e = Math.sin(roll), f = Math.cos(roll)
  return [f*b+e*c*a, e*b-f*c*a, d*a, -e*d, f*d, c, -f*a+e*c*b, -e*a-f*c*b, d*b]
}

function poseBoo(yaw, pitch, roll, body) {
  const head = orientation(yaw, pitch, roll)
  const shoulders = orientation(body, 0, 0)
  const [x,y,z] = BooModel.pupil
  const focus = [0,1,2].map(i => head[i]*x + head[i+3]*(y-232) + head[i+6]*z)
  return {head, shoulders, focus}
}

function cameraPose(t) {
  const turn = ramp(.004, .197, t)
  const orbit = ramp(.195, .463, t)
  const cock = Math.sin(Math.PI * turn)
  const yaw = 1.48 - 1.165 * turn + (BooModel.gaze - .315) * orbit
  const pitch = (.069 * cock - .031 * turn) * (1 - orbit)
  const roll = -.122 * cock - .085 * turn + .05 * orbit
  return poseBoo(yaw, pitch, roll, .31 - .086 * turn + (BooModel.gaze - .315) * orbit)
}

const plumageVertex = `#version 300 es
precision highp float;
layout(location=0) in vec3 point;
layout(location=1) in vec3 normal;
layout(location=2) in vec2 uv;
layout(location=3) in float joint;
layout(location=4) in float layer;
layout(location=5) in vec2 local;
layout(location=6) in float shade;
uniform mat3 head, shoulders;
uniform vec3 focus;
uniform vec2 offset, extent;
uniform float scale, distanceToEye;
out vec3 n;
out vec2 tex, q;
out float value, height, lateral;
flat out int part;
void main() {
  mat3 rotation = shoulders * (1. - joint) + head * joint;
  rotation[0] = normalize(rotation[0]);
  rotation[2] = normalize(rotation[2]);
  vec3 p = rotation * (point - vec3(0.,232.,0.)) - focus;
  float w = distanceToEye - p.z;
  vec2 xy = (offset + p.xy * scale * distanceToEye / w) / extent;
  gl_Position = vec4((xy * vec2(2., -2.) + vec2(-1.,1.)) * w, w*1.03-140., w);
  n = rotation * normal;
  tex = uv / 1254.;
  height = point.y;
  lateral = point.x;
  value = shade;
  part = int(layer);
  q = local;
}`

const plumageFragment = `#version 300 es
precision highp float;
in vec3 n;
in vec2 tex, q;
in float value, height, lateral;
flat in int part;
uniform sampler2D portrait, crown, macro;
uniform bool detailed, sculpt;
uniform float blink;
uniform mat3 head;
out vec4 frag;
vec3 plumage(vec3 base) {
  float r = length(q);
  float angle = q.x/178. + 1.038;
  if (angle < .97) {
    vec2 uv = vec2(320.+lateral*.81, height-4.);
    vec3 front = texture(portrait,uv/1254.).rgb;
    vec2 cheekUV = vec2(627.+316.+abs(lateral)*.65,244.+(height-192.)*.77);
    vec3 cheek = texture(portrait,cheekUV/1254.).rgb;
    front = mix(front,cheek,smoothstep(167.,182.,height));
    float extent = mix(.97, .69, smoothstep(104.,160.,height));
    base = mix(front,base,smoothstep(extent-.36,extent,angle));
  }
  if (height > 266.) {
    float center = 1.-smoothstep(0.,.64,angle);
    float u = 127.*sin(angle*.94);
    vec2 uv = vec2(313.+u, min(596.,height*.87+74.+center*18.));
    vec3 ruff = texture(portrait, uv/1254.).rgb;
    base = mix(base, ruff, smoothstep(276.,353.,height));
  }
  if (!detailed || r > 99.) return base;
  vec3 feather = texture(crown, (vec2(648.,573.) + q * (97./22.))/1254.).rgb;
  return mix(base, feather, 1.-smoothstep(53.,99.,r));
}
vec3 eye() {
  float r = length(q);
  vec2 p = q;
  // The reflection is lit in view space on the convex cornea.
  vec3 iris = texture(macro, (vec2(618.,623.) + p * (241./22.))/1254.).rgb;
  float region = 1.-smoothstep(2.4,4.2,length(p-vec2(-6.3,-6.4)));
  if (region > 0.) {
    vec3 opposite = texture(macro,(vec2(618.,623.) - p * (241./22.))/1254.).rgb;
    iris = mix(iris,opposite,region);
  }
  vec3 c = iris;
  if (r > 31.) {
    vec3 ring = texture(crown, (vec2(648.,573.) + q * (97./22.))/1254.).rgb;
    c = mix(iris, ring, smoothstep(31.,45.,r));
  }
  if (blink > 0. && r < 23.) {
    float seam = -3.5 + .009*q.x*q.x;
    float lid = mix(-24., seam, blink);
    float lower = mix(24., seam, blink);
    float gap = min(q.y-lid, lower-q.y);
    vec2 skin = normalize(q+vec2(.01)) * (25. + .09*r);
    vec3 cover = texture(macro,(vec2(618.,623.) + skin * (241./22.))/1254.).rgb;
    c = mix(cover*(.72+.28*smoothstep(0.,2.,abs(gap))), c, smoothstep(-.35,.35,gap));
  }
  return c;
}
void main() {
  vec3 N = normalize(n);
  vec3 L = normalize(vec3(-.53,-.73,.53));
  float key = max(0.,dot(N,L));
  float rim = smoothstep(.44,1.,dot(N,normalize(vec3(.54,-.68,-.44))));
  vec3 c = texture(portrait,tex).rgb;
  if (part == 1) c = plumage(c);
  if (part == 5) {
    float rim = length(q/vec2(6.9,8.2));
    vec3 skin = detailed ? texture(crown,tex).rgb * .85 : vec3(.78,.64,.53);
    c = mix(vec3(.21,.085,.053),skin,smoothstep(.41,.99,rim));
  }
  if (part == 2) {
    vec2 uv = vec2(320.+.88*lateral, max(222.,177.+(height-174.)*1.095));
    vec3 front = texture(portrait,uv/1254.).rgb;
    c = mix(front,c,smoothstep(.18,1.15,abs(q.x)));
  }
  if (part == 3) {
    c = detailed ? eye() : texture(portrait,(vec2(832.,799.)+q)/1254.).rgb;
  }
  float gloss = pow(max(0.,dot(N,normalize(vec3(-.28,-.4,.93)))),26.);
  vec3 color = c * (.76 + .29 * key + .10 * max(0.,N.z)) * value;
  color += rim * vec3(.09,.105,.15);
  if (part == 2) {
    color *= .8+.2*smoothstep(199.,215.,height);
    color += .048 * gloss;
  }
  if (part == 5) color *= .63+.37*smoothstep(167.,191.,height);
  if (part == 1 || part == 6) {
    float shade = 1.-smoothstep(24.,89.,abs(lateral));
    color *= 1.-.47*shade*smoothstep(155.,199.,height)*(1.-smoothstep(289.,352.,height));
    color *= .85+.15*smoothstep(314.,368.,height)+.15*(1.-smoothstep(254.,314.,height));
  }
  if (part == 3 && length(q) < 22. && detailed) {
    vec3 light = transpose(head) * normalize(vec3(-.29,-.29,1.));
    vec2 reflected = vec2(dot(light,vec3(sign(lateral)*.39,0.,-.921)), light.y);
    vec2 delta = q - 19.*reflected;
    float d = length(delta);
    float shine = 1.-smoothstep(1.26,2.29,d) + .16*exp(-d*d*.074);
    shine += .78*(1.-smoothstep(.18,.62,length(delta-vec2(-2.3,.75))));
    float lid = 1.-smoothstep(.45,.99,blink);
    color = c + lid*vec3(1.,.985,.94)*shine;
  }
  if (sculpt) color = vec3(.82,.78,.73) * (.33+.49*key+.14*N.z) + .2*rim + .1*gloss;
  frag = vec4(color * (1.-smoothstep(459.,620.,height)), 1.);
}`

function createBird(canvas, photo, refresh) {
  const gl = canvas.getContext('webgl2', {alpha:false, antialias:false, preserveDrawingBuffer:false})
  if (!gl) return null
  const program = gl.createProgram()
  for (const [type, src] of [[gl.VERTEX_SHADER, plumageVertex],[gl.FRAGMENT_SHADER, plumageFragment]]) {
    const shader = gl.createShader(type)
    gl.shaderSource(shader, src)
    gl.compileShader(shader)
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw Error(gl.getShaderInfoLog(shader))
    gl.attachShader(program, shader)
    gl.deleteShader(shader)
  }
  gl.linkProgram(program)
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw Error(gl.getProgramInfoLog(program))
  gl.useProgram(program)
  const locations = new Map()
  const uniform = name => {
    if (!locations.has(name)) locations.set(name, gl.getUniformLocation(program, name))
    return locations.get(name)
  }
  const mesh = BooModel.build()
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer())
  gl.bufferData(gl.ARRAY_BUFFER, mesh.vertices, gl.STATIC_DRAW)
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer())
  gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, mesh.indices, gl.STATIC_DRAW)
  let offset = 0
  for (const [i, size] of [3,3,2,1,1,2,1].entries()) {
    gl.enableVertexAttribArray(i)
    gl.vertexAttribPointer(i,size,gl.FLOAT,false,BooModel.stride*4,offset)
    offset += 4*size
  }
  gl.enable(gl.DEPTH_TEST)
  gl.enable(gl.CULL_FACE)
  gl.frontFace(gl.CW)
  gl.clearColor(0,0,0,1)
  function texture(unit, name, image) {
    gl.activeTexture(gl.TEXTURE0 + unit)
    gl.bindTexture(gl.TEXTURE_2D, gl.createTexture())
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGB, gl.RGB, gl.UNSIGNED_BYTE, image)
    gl.generateMipmap(gl.TEXTURE_2D)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR)
    gl.uniform1i(uniform(name), unit)
  }
  texture(0, 'portrait', photo)
  const load = src => {
    const image = new Image()
    image.src = src
    return image.decode().then(() => image)
  }
  Promise.all([load('images/boo-crown.webp'), load('images/boo-eye.webp')]).then(([crown, iris]) => {
    texture(1, 'crown', crown)
    texture(2, 'macro', iris)
    gl.uniform1i(uniform('detailed'), 1)
    refresh()
  }).catch(error => console.warn('Using the portrait texture.', error))
  return (pose, w, h, x, y, scale, blink, sculpt = false) => {
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w
      canvas.height = h
    }
    gl.viewport(0,0,w,h)
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT)
    gl.uniformMatrix3fv(uniform('head'),false,pose.head)
    gl.uniformMatrix3fv(uniform('shoulders'),false,pose.shoulders)
    gl.uniform3fv(uniform('focus'),pose.focus)
    gl.uniform2f(uniform('offset'),x,y)
    gl.uniform2f(uniform('extent'),w,h)
    gl.uniform1f(uniform('scale'),scale)
    gl.uniform1f(uniform('distanceToEye'),1650)
    gl.uniform1f(uniform('blink'),blink)
    gl.uniform1i(uniform('sculpt'),sculpt)
    const eye = mesh.parts.at(-1)
    const inside = Math.hypot(Math.max(w-x,x),Math.max(h-y,y)) < 32*scale
    gl.drawElements(gl.TRIANGLES,inside ? eye.count : mesh.indices.length,gl.UNSIGNED_INT,inside ? eye.first*4 : 0)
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

function eyeLens(canvas, photo, refresh) {
  const ctx = canvas.getContext('2d')
  if (!ctx) return null
  const flight = starlight()
  let stage = document.createElement('canvas')
  let draw
  function software() {
    stage = document.createElement('canvas')
    try {
      draw = canvasBird(stage, photo, refresh)
    } catch (error) {
      console.warn('The browser blocked the model textures.', error)
      draw = null
    }
    refresh()
  }
  try {
    draw = createBird(stage, photo, refresh)
    stage.addEventListener('webglcontextlost', software, {once:true})
  } catch (error) {
    console.warn('Drawing Boo without WebGL.', error)
  }
  if (!draw) software()
  if (!draw) return null
  return (t, width, height, x, y, scale, pose, blink) => {
    if (!draw) return
    const span = Math.max(width, height)
    const density = Math.min(2, devicePixelRatio, Math.sqrt(2350000 / (width * height)))
    const w = Math.round(width * density), h = Math.round(height * density)
    if (w !== canvas.width || h !== canvas.height) {
      canvas.width = w
      canvas.height = h
    }
    draw(pose, w, h, x*density, y*density, scale*density, blink)
    ctx.setTransform(1,0,0,1,0,0)
    ctx.clearRect(0,0,w,h)
    ctx.drawImage(stage,0,0)
    ctx.setTransform(density,0,0,density,x*density,y*density)
    const reach = BooModel.iris * scale * (98 / 241)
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
