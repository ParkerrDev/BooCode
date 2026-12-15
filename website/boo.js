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
  const pitch = (-.036 + .06 * cock + .014 * turn) * (1 - orbit)
  const roll = -.172 - .042 * cock + .092 * turn + .045 * orbit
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
out float value, height, lateral, longitudinal;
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
  longitudinal = point.z;
  value = shade;
  part = int(layer);
  q = local;
}`

const plumageFragment = `#version 300 es
precision highp float;
in vec3 n;
in vec2 tex, q;
in float value, height, lateral, longitudinal;
flat in int part;
uniform sampler2D portrait, crown, macro, vanes;
uniform bool detailed, sculpt;
uniform float blink;
uniform mat3 head;
out vec4 frag;
vec3 plumage(vec3 base) {
  float angle = q.x/${BooModel.arc}. + ${BooModel.azimuth};
  vec2 ruffUV = vec2(313.+124.*sin(1.3*angle),min(579.,106.+height*.87));
  vec3 ruff = texture(portrait,ruffUV/1254.).rgb*.39 + vec3(.149,.245,.107);
  if (height > 309.) return ruff;
  if (!detailed) {
    vec3 front = texture(portrait,vec2(316.+.91*lateral, max(57.,height+10.))/1254.).rgb;
    return mix(front,base,smoothstep(.45,1.21,angle));
  }
  // Lay out the brow by longitude. At the pole, switch to a planar
  // projection so the tiny crown feathers keep their natural width.
  float u = q.x * mix(4.94,3.22,smoothstep(5.,189.,-q.x));
  float v = q.y * 4.94 - 172.*(1.-smoothstep(-151.,-18.,q.x))*smoothstep(71.,152.,height);
  vec2 uv = vec2(648.+u,573.+v);
  vec2 cap = vec2(710.-longitudinal*2.67,153.+lateral*1.23);
  vec3 color = texture(crown,clamp(uv,vec2(8.),vec2(1220.))/1254.).rgb;
  vec3 top = texture(crown,clamp(cap,vec2(12.),vec2(964.,348.))/1254.).rgb;
  color = mix(top,color,smoothstep(54.,95.,height));
  // The short, forward-facing cheek feathers sweep back over the jaw.
  vec2 cheekUV = vec2(418.+(q.x+194.)*1.74,717.+3.26*q.y-.13*q.x);
  vec3 cheek = texture(crown,min(cheekUV,vec2(1253.))/1254.).rgb;
  float cheekMix = (1.-smoothstep(-112.,-28.,q.x))*smoothstep(14.,38.,q.y);
  color = mix(color,cheek,cheekMix);
  float cool = 1.-smoothstep(108.,192.,height);
  float blue = smoothstep(.035,.23,color.b-color.g*.7);
  color *= mix(vec3(.92,1.02,1.28),vec3(.9,1.12,1.09),blue);
  vec3 slate = vec3(.59,.673,.854)*(.43+1.03*color.g);
  color = mix(color,slate,blue*.61);
  color += (.05+.025*cool)*blue;
  float green = smoothstep(.023,.26,color.g-color.r);
  color = mix(color,vec3(.82*color.r,1.137*color.g,.84*color.b+.232*color.g),green);
  float nape = smoothstep(76.,138.,q.x)*smoothstep(58.,110.,height);
  color = mix(color,base*vec3(.99,1.12,1.22)+vec3(.04,.05,.083),nape);
  float chin = smoothstep(248.,309.,height);
  return mix(color,ruff,chin);
}
vec3 eye() {
  float r = length(q);
  vec2 p = q;
  // The reflection is lit in view space on the convex cornea.
  vec3 iris = texture(macro, (vec2(618.,623.) + p * (241./${BooModel.iris}))/1254.).rgb;
  float region = 1.-smoothstep(2.4,4.2,length(p-vec2(-5.62,-5.70)));
  if (region > 0.) {
    vec3 opposite = texture(macro,(vec2(618.,623.) - p * (241./${BooModel.iris}))/1254.).rgb;
    iris = mix(iris,opposite,region);
  }
  float rim = smoothstep(19.,22.,r)*(1.-smoothstep(28.,37.,r));
  vec3 c = mix(iris, vec3(.89,.932,.95)*dot(iris,vec3(.32,.53,.15)),rim*.77);
  if (r > 29.) {
    vec3 ring = plumage(iris);
    c = mix(c, ring, smoothstep(29.,43.,r));
  }
  if (blink > 0. && r < 20.5) {
    float seam = -3.5 + .009*q.x*q.x;
    float lid = mix(-24., seam, blink);
    float lower = mix(24., seam, blink);
    float gap = min(q.y-lid, lower-q.y);
    vec2 skin = normalize(q+vec2(.01)) * (25. + .09*r);
    vec3 cover = texture(macro,(vec2(618.,623.) + skin * (241./${BooModel.iris}))/1254.).rgb;
    c = mix(cover*(.72+.28*smoothstep(0.,2.,abs(gap))), c, smoothstep(-.35,.35,gap));
  }
  return c;
}
vec3 bill() {
  // Warm translucent horn with a fine, darker growth line at its base.
  float a = abs(q.x);
  float bridge = 189. - 5.5*cos(4.6*a);
  float line = q.y - bridge;
  vec2 grainUV = vec2(319.+lateral*.71,223.+(q.y-190.)*.86);
  float grain = dot(texture(portrait,grainUV/1254.).rgb,vec3(.24,.54,.22));
  float warmth = smoothstep(183.,272.,q.y);
  vec3 horn = mix(vec3(.95,.848,.664),vec3(.858,.729,.552),warmth);
  vec2 field = vec2(17.+clamp(a,0.,2.4)*71.,792.+(q.y-193.)*1.15);
  vec3 striae = texture(crown,field/1254.).rgb;
  horn *= .17+1.043*striae.g;
  horn *= 1.-.12*smoothstep(1.08,2.4,a);
  horn *= 1.-.21*exp(-.0025*(q.y-252.)*(q.y-252.))*smoothstep(.65,1.6,a);
  horn *= .81+.27*grain+.11*exp(-.025*abs(lateral));
  horn *= 1.-.39*smoothstep(1.69,2.39,a);
  if (line < 3.) {
    vec2 uv = vec2((a-.61)*42.,q.y-176.+(a-.61)*5.);
    float r = length(uv/vec2(5.1,5.9));
    vec3 skin = texture(crown, (vec2(151.,641.)+uv*5.3)/1254.).rgb;
    skin = vec3(.71,.574,.47)*(.35+1.04*skin.g);
    skin = mix(vec3(.193,.114,.081),skin,smoothstep(.65,1.14,r));
    horn = mix(skin,horn,smoothstep(-1.3,1.7,line));
  }
  return horn;
}
vec4 vane(vec3 base) {
  vec4 fiber = texture(vanes,vec2(.5+.5*q.x,q.y));
  float tip = fiber.b;
  float opacity = fiber.g;
  float brightness = dot(base,vec3(.28,.54,.18));
  vec3 pigment;
  if (part == 6) {
    float cap = 1.-smoothstep(100.,252.,height+.73*(109.-abs(lateral)));
    vec3 blue = vec3(.575,.663,.816);
    vec3 green = vec3(.457,.68,.352);
    pigment = mix(green,blue,cap)*(.68+.76*brightness);
    pigment = mix(pigment,base,.235);
    opacity *= .46+.54*smoothstep(68.,137.,height);
    pigment *= mix(vec3(.48,.58,.81),vec3(1.),tip);
  } else if (part == 7) {
    float bib = 1.-smoothstep(318.,524.,height);
    pigment = mix(vec3(.36,.56,.212),vec3(.458,.66,.249),bib);
    pigment *= .79 + .63*brightness;
    pigment *= .81 + .19*smoothstep(265.,390.,height);
    pigment *= mix(vec3(.48,.555,.782),vec3(1.),tip);
  } else {
    pigment = vec3(.314,.53,.186)*(.77+brightness);
    pigment = mix(pigment,base,.18);
    pigment *= .67+.33*tip;
  }
  return vec4(pigment * (fiber.r*255./224.),opacity);
}
void main() {
  vec3 N = normalize(n);
  vec3 L = normalize(vec3(-.53,-.73,.53));
  float key = max(0.,dot(N,L));
  float rim = smoothstep(.44,1.,dot(N,normalize(vec3(.54,-.68,-.44))));
  vec3 c = texture(portrait,tex).rgb;
  float alpha = 1.;
  if (part >= 6) {
    vec4 layer = vane(c);
    if (layer.a < .08) discard;
    c = layer.rgb;
    alpha = layer.a;
  }
  if (part == 1) c = plumage(c);
  if (part == 2 && detailed) c = bill();
  if (part == 4 && detailed) {
    vec2 jaw = vec2(318.+86.*cos(q.x),969.+(q.y-259.)*2.7);
    float grain = texture(crown,jaw/1254.).g;
    c = vec3(.954,.806,.62)*(.55+.34*grain+.27*c.g);
    c *= .48 + .59*smoothstep(237.,260.,q.y);
    c *= .37 + .63*smoothstep(.32,1.23,abs(q.x));
    c *= .65 + .38*smoothstep(133.,175.,longitudinal);
  }
  if (part == 3) {
    c = detailed ? eye() : texture(portrait,(vec2(832.,799.)+q)/1254.).rgb;
  }
  float gloss = pow(max(0.,dot(N,normalize(vec3(-.28,-.4,.93)))),26.);
  vec3 color = c * (.76 + .29 * key + .10 * max(0.,N.z)) * value;
  color += rim * vec3(.09,.105,.15);
  if (part == 2) {
    color *= .68+.34*smoothstep(161.,200.,height);
    color += .09*gloss;
  }
  if (part == 4) color *= .98-.38*smoothstep(268.,294.,height);
  if (part == 1 || part == 6) {
    float shade = 1.-smoothstep(25.,83.,abs(lateral));
    color *= 1.-.47*shade*smoothstep(155.,199.,height)*(1.-smoothstep(289.,352.,height));
    color *= .96+.04*smoothstep(314.,368.,height)+.04*(1.-smoothstep(254.,314.,height));
  }
  if (part == 3 && length(q) < 19.7 && detailed) {
    vec3 light = transpose(head) * normalize(vec3(-.29,-.29,1.));
    vec3 tangent = vec3(sign(lateral)*${Math.cos(BooModel.gaze)},0.,-${Math.sin(BooModel.gaze)});
    vec2 reflected = vec2(dot(light,tangent), light.y);
    vec2 delta = q - 16.*reflected;
    float d = length(delta);
    float shine = 1.-smoothstep(.74,1.72,d) + .16*exp(-d*d*.074);
    shine += .78*(1.-smoothstep(.18,.62,length(delta-vec2(-2.3,.75))));
    float lid = 1.-smoothstep(.45,.99,blink);
    color = c + lid*vec3(1.,.985,.94)*shine;
  }
  if (sculpt) color = vec3(.82,.78,.73) * (.33+.49*key+.14*N.z) + .2*rim + .1*gloss;
  frag = vec4(color * (1.-smoothstep(459.,620.,height)), alpha);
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
