'use strict'

// Right, down and forward basis vectors for the neck joint and shoulders.
function orientation(yaw, pitch, roll) {
  const a = Math.sin(yaw), b = Math.cos(yaw), c = Math.sin(pitch)
  const d = Math.cos(pitch), e = Math.sin(roll), f = Math.cos(roll)
  return [f*b+e*c*a, e*b-f*c*a, d*a, -e*d, f*d, c, -f*a+e*c*b, -e*a-f*c*b, d*b]
}

function poseBoo(yaw, pitch, roll, body) {
  const head = orientation(yaw, pitch, roll)
  const shoulders = orientation(body, 0, roll)
  const [x,y,z] = BooModel.pupil
  const focus = [0,1,2].map(i => head[i]*x + head[i+3]*(y-232) + head[i+6]*z)
  return {head, shoulders, focus}
}

function cameraPose(t) {
  const turn = ramp(.005, .255, t)
  const orbit = ramp(.276, .465, t)
  const tilt = -.092 * Math.sin(turn * Math.PI) + .045 * ramp(.18, .35, t) - .15 * ramp(.38, .69, t)
  const yaw = Math.PI / 2 + (.49 - Math.PI / 2)*turn*(1.45-.45*turn)
  const pitch = -.066 * turn * (1-orbit)
  const camera = (BooModel.gaze - .49)*orbit
  const pose = poseBoo(yaw + camera, pitch, tilt, camera)
  pose.turn = turn
  pose.tilt = tilt
  pose.macroMix = ramp(.24, .335, t)
  return pose
}

// Frame the portrait, then travel along the near eye's line of sight.
function cameraFrame(t, size, span, pose) {
  const center = ramp(.12, .445, t)
  const radius = size * BooModel.iris / SIDE
  const zoom = .44 * ramp(0, .37, t) + (Math.log(span * 1.54 / radius) - .44) * ramp(.16, .847, t)
  const scale = Math.exp(zoom) * size / SIDE
  // The near pupil passes through (205,172), (293,177) and (338,177)
  // in the three source views. Follow one quadratic through all three.
  const {turn, tilt} = pose
  const dx = (turn-1)*(133-86*turn)
  const dy = (turn-1)*(5-10*turn)
  const x = 338*size/SIDE + (dx*Math.cos(tilt) - dy*Math.sin(tilt))*scale
  const y = 177*size/SIDE + (dx*Math.sin(tilt) + dy*Math.cos(tilt))*scale
  return {x, y, center, scale}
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
layout(location=7) in vec3 front;
uniform mat3 head, shoulders;
uniform vec3 focus;
uniform vec2 offset, extent;
uniform float scale, distanceToEye;
out vec3 n;
out vec2 tex, q;
out vec3 fill;
out float value, height;
flat out int part;
void main() {
  mat3 rotation = shoulders * (1. - joint) + head * joint;
  rotation[0] = normalize(rotation[0]);
  rotation[2] = normalize(rotation[2]);
  vec3 p = rotation * (point - vec3(0.,232.,0.)) - focus;
  float w = distanceToEye - p.z;
  vec2 xy = (offset + p.xy * scale * distanceToEye / w) / extent;
  gl_Position = vec4((xy * vec2(2., -2.) + vec2(-1.,1.)) * w, w*1.1-1200., w);
  n = rotation * normal;
  tex = uv / 1254.;
  fill = vec3(front.xy / 1254., front.z);
  height = point.y;
  value = shade;
  part = int(layer);
  q = local;
}`

const plumageFragment = `#version 300 es
precision highp float;
in vec3 n;
in vec2 tex, q;
in vec3 fill;
in float value, height;
flat in int part;
uniform sampler2D portrait, crown, macro, vanes;
uniform bool detailed, sculpt;
uniform float blink, macroMix;
out vec4 frag;
vec3 plumage(vec3 base) {
  if (!detailed || macroMix == 0. || height > 310.) return base;
  float r = length(q);
  vec2 uv = vec2(648.,573.) + q * (97./${BooModel.iris.toFixed(2)});
  // Follow the arc above the bill without sampling the bill a second time.
  float brow = smoothstep(48.,107.,-q.x);
  uv.x += 334.*brow*brow*smoothstep(71.,210.,-q.x);
  uv.y -= 160.*brow*smoothstep(-72.,22.,q.y);
  float mask = 1.-smoothstep(80.,139.,r);
  mask = max(mask, .76*brow*(1.-smoothstep(-3.,21.,q.y)));
  mask *= 1.-smoothstep(50.,79.,-q.x)*smoothstep(2.,26.,q.y);
  vec3 feather = texture(crown,clamp(uv,vec2(3.),vec2(1249.))/1254.).rgb;
  return mix(base,feather,mask*macroMix);
}
vec3 eye(vec3 base) {
  if (macroMix == 0. && blink == 0.) return base;
  float r = length(q);
  vec3 iris = texture(macro, (vec2(618.,623.) + q * (241./${BooModel.iris.toFixed(2)}))/1254.).rgb;
  vec3 color = mix(plumage(base),iris,(1.-smoothstep(29.,44.,r))*macroMix);
  if (blink > 0. && r < 23.) {
    float seam = -3.5 + .009*q.x*q.x;
    float gap = 26.*(1.-blink) - abs(q.y - seam*blink);
    vec2 skin = normalize(q+vec2(.01)) * (27. + .09*r);
    vec3 cover = texture(macro,(vec2(618.,623.) + skin * (241./${BooModel.iris.toFixed(2)}))/1254.).rgb;
    color = mix(cover*(.72+.28*smoothstep(0.,2.,abs(gap))),color,smoothstep(-.35,.35,gap));
  }
  return color;
}
void main() {
  vec3 N = normalize(n);
  float key = max(0.,dot(N,normalize(vec3(-.53,-.73,.53))));
  float rim = smoothstep(.44,1.,dot(N,normalize(vec3(.54,-.68,-.44))));
  vec3 c = texture(portrait,tex).rgb;
  if (fill.z > 0.) c = mix(c,texture(portrait,fill.xy).rgb,fill.z);
  float alpha = 1.;
  if (part >= 6) {
    vec4 fiber = texture(vanes,vec2(.5+.5*q.x,q.y));
    if (fiber.g < .08) discard;
    alpha = fiber.g;
    c *= .78+.29*fiber.r;
    c *= .93+.07*fiber.b;
  }
  if (part == 1) c = plumage(c);
  if (part == 3 && detailed) c = eye(c);
  float gloss = pow(max(0.,dot(N,normalize(vec3(-.28,-.4,.93)))),26.);
  vec3 color = c * (.91 + .116 * key + .04 * max(0.,N.z)) * value;
  if (part == 1) {
    float edge = (1.-smoothstep(-135.,-73.,q.x))*smoothstep(1.,33.,q.y);
    color *= 1.-.54*edge*(1.-smoothstep(133.,171.,q.y));
  }
  if (part == 2) {
    color *= .61+.35*smoothstep(178.,201.,height);
    color *= 1.-.45*smoothstep(1.3,2.1,abs(q.x));
    color *= 1.-.10*smoothstep(.39,1.24,abs(q.x));
    color += .014*gloss;
  }
  if (part == 3) color = c;
  if (sculpt) color = vec3(.82,.78,.73) * (.33+.49*key+.14*N.z) + .2*rim + .1*gloss;
  frag = vec4(color * (1.-smoothstep(490.,626.,height)), alpha);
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
  for (const [i, size] of [3,3,2,1,1,2,1,3].entries()) {
    gl.enableVertexAttribArray(i)
    gl.vertexAttribPointer(i,size,gl.FLOAT,false,BooModel.stride*4,offset)
    offset += 4*size
  }
  gl.enable(gl.DEPTH_TEST)
  gl.enable(gl.BLEND)
  gl.blendFunc(gl.SRC_ALPHA,gl.ONE_MINUS_SRC_ALPHA)
  gl.enable(gl.CULL_FACE)
  gl.frontFace(gl.CW)
  gl.clearColor(0,0,0,1)
  function texture(unit, name, image) {
    gl.activeTexture(gl.TEXTURE0 + unit)
    gl.bindTexture(gl.TEXTURE_2D, gl.createTexture())
    if (image.pixels) {
      gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA,image.side,image.side,0,gl.RGBA,gl.UNSIGNED_BYTE,image.pixels)
      gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_S,gl.CLAMP_TO_EDGE)
      gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_T,gl.CLAMP_TO_EDGE)
    } else gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGB, gl.RGB, gl.UNSIGNED_BYTE, image)
    gl.generateMipmap(gl.TEXTURE_2D)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR)
    gl.uniform1i(uniform(name), unit)
  }
  texture(0, 'portrait', photo)
  texture(3, 'vanes', BooModel.vanes())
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
    gl.uniform1f(uniform('distanceToEye'),BooModel.distance)
    gl.uniform1f(uniform('macroMix'),pose.macroMix)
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
