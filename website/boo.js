'use strict'

// The two adjacent source cameras share one 3D point. Interpolate only
// the calibration residual, then rotate that point around the neck.
function referencePose(view, tilt = 0, orbit = 0) {
  const index = Math.min(Math.floor(view), BooModel.views.length - 2)
  const a = BooModel.views[index], b = BooModel.views[index+1]
  const f = view - index
  const yaw = a.yaw + (b.yaw-a.yaw)*f + orbit
  const center = a.eye.map((v,i) => v+(b.eye[i]-v)*f)
  const [x,y,z] = BooModel.pupil
  const focus = [x*Math.cos(yaw)-z*Math.sin(yaw), y-232, x*Math.sin(yaw)+z*Math.cos(yaw)]
  const pivot = angle => x*Math.cos(angle)-z*Math.sin(angle)
  const shift = focus[0] - pivot(a.yaw)*(1-f) - pivot(b.yaw)*f
  // Only the source cameras have samples of the studio at the fringes.
  // Fade them over the first two pixels of travel to avoid a second outline.
  const fringe = 1-ramp(0,.03,Math.min(f,1-f)+orbit)
  return {index, a, b, f, yaw, orbit, center, shift, focus, tilt, fringe, macroMix:0}
}

function cameraPose(t) {
  const turn = ramp(.005, .255, t)
  const orbit = ramp(.385, .51, t)
  const tilt = -.092 * Math.sin(turn * Math.PI) + .045 * ramp(.18, .35, t) - .15 * ramp(.38, .69, t)
  const pose = referencePose(turn*2, tilt, (BooModel.gaze-BooModel.views[2].yaw)*orbit)
  pose.turn = turn
  pose.macroMix = ramp(.255, .355, t)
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
layout(location=2) in float joint;
layout(location=3) in float layer;
layout(location=4) in vec2 viewA;
layout(location=5) in vec2 viewB;
uniform vec2 center, offset, extent, roll;
uniform vec4 angles;
uniform float scale, fraction, shift;
out vec3 n;
out vec2 deltaA, deltaB;
flat out int part;
void main() {
  part = int(layer);
  float a = angles.x*joint, b = angles.y*joint;
  float yaw = angles.z*joint + angles.w*(1.-joint);
  vec2 right = vec2(cos(yaw),-sin(yaw));
  vec2 forward = vec2(sin(yaw),cos(yaw));
  vec2 xy = mix(viewA,viewB,fraction)-center;
  float depth = dot(point.xz,forward);
  if (part != 5) {
    vec2 baseline = mix(vec2(cos(a),-sin(a)),vec2(cos(b),-sin(b)),fraction);
    xy.x += dot(point.xz,right-baseline) - shift;
  } else depth = -650.;
  deltaA = (viewA - center) - xy;
  deltaB = (viewB - center) - xy;
  xy = (offset + mat2(roll,vec2(-roll.y,roll.x))*xy*scale) / extent;
  gl_Position = vec4(xy * vec2(2., -2.) + vec2(-1.,1.),-depth/800.,1.);
  n = vec3(dot(normal.xz,right), normal.y, dot(normal.xz,forward));
}`

const plumageFragment = `#version 300 es
precision highp float;
precision highp sampler2D;
in vec3 n;
in vec2 deltaA, deltaB;
uniform vec2 center, offset, extent, roll;
uniform float scale, eyeWidth;
flat in int part;
uniform sampler2D portrait, crown, macro;
uniform bool detailed, sculpt, aligned;
uniform float fraction, macroMix, fringe;
uniform vec4 tiles;
out vec4 frag;
vec4 sampleView(vec2 uv, vec2 tile) {
  if (any(lessThan(uv,vec2(0.))) || any(greaterThanEqual(uv,vec2(627.)))) return vec4(0.);
  if (aligned) return texelFetch(portrait,ivec2(uv+tile),0);
  return textureLod(portrait,(clamp(uv,vec2(.5),vec2(626.5))+tile)/1254.,0.);
}
// The close-ups use the plane tangent to the iris. All the triangles
// around the socket share this projection, including the lid and brow.
vec3 detail(vec3 base, vec2 q) {
  float r = length(q);
  if (r >= 126.) return base;
  vec2 uv = vec2(648.,573.) + q * (97./${BooModel.iris.toFixed(2)});
  float mask = (1.-smoothstep(64.,126.,r))*(1.-smoothstep(48.,84.,-q.x)*smoothstep(-30.,8.,q.y));
  vec3 feather = texture(crown,uv/1254.).rgb;
  vec3 c = mix(base,feather,mask*macroMix);
  if (r >= 44.) return c;
  vec3 iris = texture(macro,(vec2(618.,623.)+q*(241./${BooModel.iris.toFixed(2)}))/1254.).rgb;
  return mix(c,iris,(1.-smoothstep(29.,44.,r))*macroMix);
}
void main() {
  if (sculpt) {
    if (part == 5) discard;
    vec3 N = normalize(n);
    float key = max(0.,dot(N,normalize(vec3(-.53,-.73,.53))));
    float rim = smoothstep(.44,1.,dot(N,normalize(vec3(.54,-.68,-.44))));
    float gloss = pow(max(0.,dot(N,normalize(vec3(-.28,-.4,.93)))),26.);
    frag = vec4(vec3(.82,.78,.73)*(.33+.49*key+.14*N.z)+.2*rim+.1*gloss,1.);
    return;
  }
  // The photographs already contain the light, shadow and feather barbs.
  vec2 pixel = vec2(gl_FragCoord.x,extent.y-gl_FragCoord.y);
  vec2 p = mat2(roll.x,-roll.y,roll.y,roll.x)*(pixel-offset)/scale;
  if (p.y+center.y+deltaA.y >= 627.) discard;
  vec4 a = sampleView(p+center+deltaA,tiles.xy);
  vec4 b = sampleView(p+center+deltaB,tiles.zw);
  float f = smoothstep(0.,1.,fraction);
  if (part == 5) {
    a.rgb *= fringe;
    b.rgb *= fringe;
  } else if (part != 2 && part != 4) {
    float visibleA = (1.-f)*(1.-.995*a.a);
    float visibleB = f*(1.-.995*b.a);
    f = visibleB/(visibleA+visibleB);
  }
  vec3 c = mix(a.rgb,b.rgb,f);
  if (detailed && macroMix > 0.) c = detail(c,vec2(p.x/eyeWidth,p.y));
  frag = vec4(c,1.);
}`

function createBird(canvas, photo, refresh) {
  const gl = canvas.getContext('webgl2', {alpha:true, antialias:false, preserveDrawingBuffer:false})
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
  for (const [i, size] of [3,3,1,1,2,2].entries()) {
    gl.enableVertexAttribArray(i)
    gl.vertexAttribPointer(i,size,gl.FLOAT,false,BooModel.stride*4,offset)
    offset += 4*size
  }
  gl.enable(gl.DEPTH_TEST)
  gl.enable(gl.CULL_FACE)
  gl.frontFace(gl.CW)
  gl.clearColor(0,0,0,0)
  function texture(unit, name, image) {
    gl.activeTexture(gl.TEXTURE0 + unit)
    gl.bindTexture(gl.TEXTURE_2D, gl.createTexture())
    if (unit === 0) {
      gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA,1254,1254,0,gl.RGBA,gl.UNSIGNED_BYTE,BooModel.texture(image))
    } else gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA,gl.RGBA,gl.UNSIGNED_BYTE,image)
    gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_S,gl.CLAMP_TO_EDGE)
    gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_T,gl.CLAMP_TO_EDGE)
    if (unit) gl.generateMipmap(gl.TEXTURE_2D)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, unit ? gl.LINEAR_MIPMAP_LINEAR : gl.LINEAR)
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
  return (pose, w, h, x, y, scale, sculpt = false) => {
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w
      canvas.height = h
    }
    gl.viewport(0,0,w,h)
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT)
    for (let i = 0; i < 2; i++) {
      const offset = 8 + 2*(pose.index+i)
      gl.vertexAttribPointer(4+i,2,gl.FLOAT,false,BooModel.stride*4,offset*4)
    }
    gl.uniform4f(uniform('angles'),pose.a.yaw,pose.b.yaw,pose.yaw,pose.orbit)
    gl.uniform4f(uniform('tiles'),...pose.a.tile,...pose.b.tile)
    gl.uniform2fv(uniform('center'),pose.center)
    gl.uniform2f(uniform('roll'),Math.cos(pose.tilt),Math.sin(pose.tilt))
    gl.uniform1f(uniform('shift'),pose.shift)
    gl.uniform1f(uniform('fraction'),pose.f)
    gl.uniform1f(uniform('fringe'),pose.fringe)
    gl.uniform2f(uniform('offset'),x,y)
    gl.uniform2f(uniform('extent'),w,h)
    gl.uniform1f(uniform('scale'),scale)
    gl.uniform1f(uniform('macroMix'),pose.macroMix)
    gl.uniform1f(uniform('eyeWidth'),Math.cos(pose.yaw-BooModel.gaze))
    gl.uniform1i(uniform('sculpt'),sculpt)
    gl.uniform1i(uniform('aligned'),scale === 1 && !pose.tilt && !pose.orbit && Number.isInteger(x) && Number.isInteger(y) && Number.isInteger(pose.f))
    const eye = mesh.parts.at(-1)
    const inside = Math.hypot(Math.max(w-x,x),Math.max(h-y,y)) < 32*scale
    gl.drawElements(gl.TRIANGLES,inside ? eye.count : mesh.indices.length,gl.UNSIGNED_INT,inside ? eye.first*4 : 0)
  }
}

function eyeLens(canvas, photo, refresh) {
  const ctx = canvas.getContext('2d')
  if (!ctx) return null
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
  return (t, width, height, x, y, scale, pose) => {
    if (!draw) return
    const density = Math.min(2, devicePixelRatio, Math.sqrt(2350000 / (width * height)))
    const w = Math.round(width * density), h = Math.round(height * density)
    if (w !== canvas.width || h !== canvas.height) {
      canvas.width = w
      canvas.height = h
    }
    draw(pose, w, h, x*density, y*density, scale*density)
    ctx.setTransform(1,0,0,1,0,0)
    ctx.clearRect(0,0,w,h)
    ctx.drawImage(stage,0,0)
    ctx.setTransform(density,0,0,density,x*density,y*density)
    const reach = BooModel.iris * scale * (98 / 241)
    const flare = ramp(.46, .63, t) * (1 - ramp(.66, .78, t))
    if (flare > 0) {
      ctx.save()
      const glow = ctx.createRadialGradient(0, 0, 0, 0, 0, reach * 1.65)
      glow.addColorStop(0, '#ffe7a81a')
      glow.addColorStop(.39, '#ffc4511a')
      glow.addColorStop(.59, '#ffa2334a')
      glow.addColorStop(.61, '#ffc96873')
      glow.addColorStop(.68, '#f4af451a')
      glow.addColorStop(1, 'transparent')
      ctx.globalCompositeOperation = 'lighter'
      ctx.globalAlpha = flare
      ctx.fillStyle = glow
      ctx.fillRect(-width, -height, width * 2, height * 2)
      ctx.restore()
    }
  }
}
