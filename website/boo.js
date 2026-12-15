'use strict'

// Adjacent camera pairs must agree on the angular velocity at the middle
// portrait. Use the same cubic tangents for the joint and its calibration.
function cameraWeights(index, f) {
  const w = [0,0,0,0]
  const h = f*(1-f)
  const prev = Math.max(0,index-1), next = Math.min(3,index+2)
  const rise = h*(1-f)/(index+1-prev), fall = h*f/(next-index)
  w[index] = 1-ramp(0,1,f) + fall
  w[index+1] = ramp(0,1,f) + rise
  w[prev] -= rise
  w[next] -= fall
  return w
}

function referencePose(view, tilt = 0, orbit = 0, pitch = 0) {
  const index = Math.min(Math.floor(view), BooModel.views.length - 2)
  const a = BooModel.views[index], b = BooModel.views[index+1]
  const f = view - index
  const weights = cameraWeights(index,f)
  const fit = value => BooModel.views.reduce((sum,v,i) => sum+value(v)*weights[i],0)
  const yaw = fit(v => v.yaw) + orbit
  const center = [fit(v => v.eye[0]),fit(v => v.eye[1])]
  const [x,,z] = BooModel.pupil
  const dx = x*Math.cos(yaw)-z*Math.sin(yaw) + fit(v => v.eye[0]-SIDE/2-x*Math.cos(v.yaw)+z*Math.sin(v.yaw))
  const depth = x*Math.sin(yaw)+z*Math.cos(yaw)
  const dy = (center[1]-232)*Math.cos(pitch)-depth*Math.sin(pitch)
  const focus = [dx*Math.cos(tilt)-dy*Math.sin(tilt),dx*Math.sin(tilt)+dy*Math.cos(tilt)]
  const fringe = 1-ramp(0,.03,Math.min(f,1-f)+orbit)
  return {index, a, b, f, yaw, pitch, orbit, center, weights, focus, tilt, fringe, macroMix:0}
}

function cameraPose(t) {
  const turn = ramp(.005, .255, t)
  const orbit = ramp(.385, .51, t)
  const bend = Math.sin(turn * Math.PI)
  const tilt = -.074*bend + .036*ramp(.18,.35,t) - .11*ramp(.38,.69,t)
  const pitch = .042*bend
  const pose = referencePose(turn*2, tilt, (BooModel.gaze-BooModel.views[2].yaw)*orbit, pitch)
  pose.macroMix = ramp(.255,.375,t)
  return pose
}

// Zoom around the neck first. Bring the pupil to the center as the
// camera approaches so the shoulders stay planted through the turn.
function cameraFrame(t, size, span, pose) {
  const center = ramp(.12, .445, t)
  const radius = size * BooModel.iris / SIDE
  const zoom = .44*ramp(0,.37,t) + (Math.log(span*1.54/radius)-.44)*ramp(.16,.847,t)
  const scale = Math.exp(zoom + .76*ramp(.445,.74,t)) * size/SIDE
  const x = 338*size/SIDE + (pose.focus[0]+SIDE/2-338)*scale
  const y = 177*size/SIDE + (pose.focus[1]+232-177)*scale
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
layout(location=6) in vec4 correctionX;
layout(location=7) in vec4 correctionY;
uniform vec2 center, offset, extent, focus;
uniform vec4 weights, angles;
uniform vec2 cameras;
out vec2 incidence;
uniform float scale;
out vec3 n;
out vec2 deltaA, deltaB;
flat out int part;
mat2 rotation(float a) {
  return mat2(cos(a),sin(a),-sin(a),cos(a));
}
void main() {
  part = int(layer);
  mat2 yaw = rotation(mix(angles.w,angles.x,joint));
  mat2 pitch = rotation(angles.y*joint);
  mat2 roll = rotation(angles.z*joint);
  vec3 p = point-vec3(0.,232.,0.);
  p.xz = yaw*p.xz;
  p.xy += vec2(dot(weights,correctionX),dot(weights,correctionY));
  p.yz = pitch*p.yz;
  p.xy = roll*p.xy-focus;
  if (part == 5) p = vec3(point.xy-center,-650.);
  deltaA = viewA-center-p.xy;
  deltaB = viewB-center-p.xy;
  vec2 xy = (offset + p.xy*scale)/extent;
  gl_Position = vec4(xy*vec2(2.,-2.) + vec2(-1.,1.),-p.z/800.,1.);
  // A glancing view stretches the feather barbs. Prefer the camera
  // that saw this patch most directly as it rotated into the light.
  incidence = sin(cameras*joint)*normal.x+cos(cameras*joint)*normal.z;
  n = normal;
  n.xz = yaw*n.xz;
  n.yz = pitch*n.yz;
  n.xy = roll*n.xy;
}`

const plumageFragment = `#version 300 es
precision highp float;
precision highp sampler2D;
in vec3 n;
in vec2 incidence;
in vec2 deltaA, deltaB;
uniform vec2 center, offset, extent;
uniform float scale, level;
flat in int part;
uniform sampler2D portrait;
uniform bool sculpt, aligned;
uniform float fraction, fringe;
uniform vec4 tiles;
out vec4 frag;
vec4 sampleView(vec2 uv, vec2 tile) {
  if (any(lessThan(uv,vec2(0.))) || any(greaterThanEqual(uv,vec2(627.)))) return vec4(0.);
  if (aligned) return texelFetch(portrait,ivec2(uv+tile),0);
  vec2 st = (clamp(uv,vec2(.5),vec2(626.5))+tile)/1254.;
  vec4 color = textureLod(portrait,st,level);
  // Restore local contrast where two cameras resolve different barbs.
  // The enhancement vanishes at the calibrated portrait angles.
  if (fraction > 0. && fraction < 1. && part != 5) {
    vec3 soft = textureLod(portrait,st,level+2.).rgb;
    float sharpness = smoothstep(0.,.5,min(fraction,1.-fraction));
    color.rgb += (color.rgb-soft)*.64*sharpness;
  }
  return color;
}
void main() {
  if (sculpt) {
    if (part == 5) { frag = vec4(0.); return; }
    vec3 N = normalize(n);
    float key = max(0.,dot(N,normalize(vec3(-.53,-.73,.53))));
    float rim = smoothstep(.44,1.,dot(N,normalize(vec3(.54,-.68,-.44))));
    float gloss = pow(max(0.,dot(N,normalize(vec3(-.28,-.4,.93)))),26.);
    frag = vec4(vec3(.82,.78,.73)*(.33+.49*key+.14*N.z)+.2*rim+.1*gloss,1.);
    return;
  }
  // The photographs already contain the light, shadow and feather barbs.
  vec2 pixel = vec2(gl_FragCoord.x,extent.y-gl_FragCoord.y);
  vec2 p = (pixel-offset)/scale;
  if (p.y+center.y+deltaA.y >= 627.) {
    frag = vec4(0.);
    return;
  }
  vec4 a = sampleView(p+center+deltaA,tiles.xy);
  if (fraction == 0.) {
    vec3 c = part == 5 ? a.rgb*fringe : a.rgb;
    frag = vec4(c,1.);
    return;
  }
  vec4 b = sampleView(p+center+deltaB,tiles.zw);
  float f = smoothstep(0.,1.,fraction);
  if (part == 5) {
    a.rgb *= fringe;
    b.rgb *= fringe;
  } else if (part != 2 && part != 4) {
    vec2 weight = .09+smoothstep(vec2(-.04),vec2(.74),incidence);
    float visibleA = (1.-f)*(1.-.995*a.a)*weight.x;
    float visibleB = f*(1.-.995*b.a)*weight.y;
    // A surface behind the hook is in shadow even if the adjacent
    // camera sees a sunlit throat. Ease that shadow off with the bill.
    float shadow = .94*(a.a-b.a);
    a.rgb *= 1.+f*min(0.,shadow);
    b.rgb *= 1.-(1.-f)*max(0.,shadow);
    f = visibleB/(visibleA+visibleB);
  }
  vec3 c = mix(a.rgb,b.rgb,f);
  frag = vec4(c,1.);
}`

function createBird(canvas, photo, mesh = BooModel.build()) {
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
  for (let i = 0; i < 2; i++) {
    gl.enableVertexAttribArray(6+i)
    gl.vertexAttribPointer(6+i,4,gl.FLOAT,false,BooModel.stride*4,(16+4*i)*4)
  }
  gl.enable(gl.DEPTH_TEST)
  gl.enable(gl.CULL_FACE)
  gl.frontFace(gl.CW)
  gl.clearColor(0,0,0,0)
  gl.bindTexture(gl.TEXTURE_2D, gl.createTexture())
  gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA,1254,1254,0,gl.RGBA,gl.UNSIGNED_BYTE,BooModel.texture(photo))
  gl.generateMipmap(gl.TEXTURE_2D)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR)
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
    gl.uniform4f(uniform('angles'),pose.yaw,pose.pitch,pose.tilt,pose.orbit)
    gl.uniform2f(uniform('cameras'),pose.a.yaw,pose.b.yaw)
    gl.uniform4f(uniform('tiles'),...pose.a.tile,...pose.b.tile)
    gl.uniform2fv(uniform('center'),pose.center)
    gl.uniform2fv(uniform('focus'),pose.focus)
    gl.uniform4fv(uniform('weights'),pose.weights)
    gl.uniform1f(uniform('fraction'),pose.f)
    gl.uniform1f(uniform('fringe'),pose.fringe)
    gl.uniform2f(uniform('offset'),x,y)
    gl.uniform2f(uniform('extent'),w,h)
    gl.uniform1f(uniform('scale'),scale)
    gl.uniform1f(uniform('level'),Math.max(0,-Math.log2(scale)))
    gl.uniform1i(uniform('sculpt'),sculpt)
    gl.uniform1i(uniform('aligned'),scale === 1 && !pose.tilt && !pose.pitch && !pose.orbit && Number.isInteger(x) && Number.isInteger(y) && Number.isInteger(pose.f))
    const eye = mesh.parts.at(-1)
    const radius = Math.hypot(Math.max(w-x,x),Math.max(h-y,y))/scale
    const inside = radius < 32
    const count = inside ? eye.count : pose.fringe && !sculpt ? mesh.indices.length : mesh.indices.length-mesh.parts[0].count
    gl.drawElements(gl.TRIANGLES,count,gl.UNSIGNED_INT,0)
  }
}
