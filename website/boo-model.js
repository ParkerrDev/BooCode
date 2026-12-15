'use strict'

const SIDE = 627

function ramp(from, to, t) {
  const f = Math.max(0, Math.min(1, (t - from) / (to - from)))
  return f * f * (3 - 2 * f)
}

// Model coordinates use the front view's pixel scale. +Y runs down the
// breast, +Z points out of the bill and the neck turns about (0, 232, 0).
const BooModel = (() => {
  const {sin, cos, PI, abs, max, min, hypot} = Math
  const TAU = PI * 2
  // Position, normal, joint, material and four pairs of portrait coordinates.
  // The last eight floats correct the small lens and framing differences
  // between source cameras. Positions rotate in 3D before correction.
  const stride = 24
  const mix = (a, b, t) => a + (b - a) * t
  const clamp = (x, lo, hi) => min(hi, max(lo, x))

  // Each section gives height, half width, front and back. Cubic tangents
  // keep the silhouette continuous between measured sections.
  function loft(rows) {
    function point(y, a) {
      const i = clamp(rows.findIndex(r => r[0] >= y) - 1, 0, rows.length - 2)
      const b = rows[i], c = rows[i + 1]
      const prev = rows[max(0, i - 1)], next = rows[min(i + 2, rows.length - 1)]
      const h = c[0] - b[0], t = clamp((y - b[0]) / h, 0, 1)
      function curve(k) {
        const start = (c[k] - prev[k]) / (c[0] - prev[0])
        const end = (next[k] - b[k]) / (next[0] - b[0])
        return mix(b[k], c[k], t * t * (3 - 2*t)) + h*t*(1-t)*mix(start, -end, t)
      }
      return [curve(1) * sin(a), y, mix(curve(3), curve(2), .5 + .5*cos(a))]
    }
    return Object.assign(point, {top:rows[0][0], bottom:rows.at(-1)[0]})
  }

  // Sections follow the silhouette of the profile in the portrait atlas.
  const headSections = loft([
    [39,0,25,25], [43,27,63,-6], [48,46,91,-39], [62,80,133,-87],
    [85,105,165,-120], [112,120,191,-148], [141,132,206,-169],
    [168,134,214,-178], [181,134,204,-183], [194,136,175,-187], [212,135,162,-196],
    [235,142,159,-201], [272,155,156,-201], [308,157,141,-199],
    [334,158,134,-196], [363,159,142,-190], [401,163,159,-168],
    [438,177,177,-173], [508,202,197,-189], [608,206,208,-203],
    [740,182,173,-152], [890,0,0,0]
  ])
  function skull(y, a) {
    const p = headSections(y,a)
    p[2] += 29*ramp(.03,.77,abs(a))*ramp(1.8,1.24,abs(a))*ramp(166,222,y)*ramp(345,272,y)
    return p
  }
  const wing = loft([
    [366,0,-41,-41], [382,29,22,-115], [417,45,66,-157],
    [505,62,89,-186], [621,59,49,-181], [780,0,-114,-114]
  ])
  // The cere and upper mandible share a continuous surface. The cutting
  // edge turns back under the lower mandible as it narrows to the tip.
  const upper = loft([
    [164,0,198,198], [175,30,214,155], [187,41,221,141],
    [202,47,228,133], [222,50,237,130], [234,49,241,154],
    [249,45,243,169], [263,37,243,182], [277,28,241,199],
    [288,23,238,205], [304,17,231,205], [320,11,219,202],
    [331,6,207,199], [336,0,199,199]
  ])
  const lower = loft([
    [219,0,130,130], [232,39,164,105], [245,41,176,102],
    [261,40,193,105], [276,37,206,108], [287,33,209,109],
    [296,28,204,116], [302,22,194,123], [306,14,181,137], [308,0,161,161]
  ])

  const eyeY = 172, iris = 22, arc = 182
  const azimuth = Math.acos((104 - 18) / 198)
  const gaze = 1.01
  function orbit(side, u, v, lift) {
    const base = skull(eyeY + v, side * (azimuth + u / arc))
    const r = ramp(23, 46, hypot(u, v))
    const x = 114 + u*cos(gaze)
    const z = 104 - u*sin(gaze)
    return [side * (mix(x, abs(base[0]), r) + lift*sin(gaze)), eyeY + v,
      mix(z, base[2], r) + lift*cos(gaze)]
  }
  const pupil = orbit(1, 0, 0, 7.5)

  // Cameras fitted to the bill, pupils and shoulders of the four portraits.
  // The body faces forward in every view. Each camera orbits the neck.
  const views = [
    {yaw:PI/2, eye:[205,172], center:313.5, tip:[115,336], tile:[SIDE,SIDE]},
    {yaw:.79, eye:[293,177], center:315, tip:[175,346], tile:[0,SIDE]},
    {yaw:.49, eye:[338,177], center:315, tip:[219,350], tile:[SIDE,0]},
    {yaw:0, eye:[414,180], center:319, tip:[324,360], tile:[0,0]}
  ]
  // Bounds of the upper bill in each camera at the same cross sections.
  // Register the nostrils independently of the cutting edge and hook.
  const bill = [
    [164, 115,115, 166,166, 216,216, 320,320],
    [175,  97,144, 139,201, 181,251, 288,351],
    [191,  89,161, 135,222, 180,268, 275,364],
    [212,  79,161, 127,228, 176,274, 273,366],
    [234,  71,156, 123,220, 175,269, 274,364],
    [249,  69,142, 122,207, 175,257, 277,360],
    [263,  69,129, 122,197, 176,246, 280,357],
    [277,  71,114, 125,182, 177,235, 286,352],
    [288,  74,110, 128,175, 180,226, 294,347],
    [304,  81,110, 135,173, 186,222, 305,340],
    [320,  92,113, 146,174, 198,221, 311,335],
    [331, 105,116, 161,176, 210,220, 317,331],
    [336, 115,115, 175,175, 219,219, 324,324]
  ]
  for (const [i, view] of views.entries()) {
    view.bounds = loft(bill.map(row => [row[0],0,row[1+2*i],row[2+2*i]]))
    view.cere = [1.10,.86,.70,.20][i]
    view.eyeWidth = [.86,1.03,.94,.56][i]
    view.glint = [3.9,-2.9,-6.9,6.9][i]
  }
  const neck = y => ramp(423,301,y)
  function project(view, p, weight, material, u, v) {
    const [x,y,z] = p
    const {yaw, eye, center, tip} = view
    if (material === 5) return [x,y]
    const a = weight*yaw
    let px = mix(SIDE/2,center,weight) + x*cos(a) - z*sin(a)
    let py = y
    if (material === 2 || material === 4) {
      // The cere stays under the brow. The hook lengthens as it comes
      // out from under the lower edge of the face.
      const t = clamp((y-164)/172,0,1)
      if (material === 4) px += (tip[0]-center+199*sin(a))*t
      py += (tip[1]-336)*(.54+.46*t)
      if (material === 2) {
        const phase = mix(view.cere, .64+.23*yaw, ramp(201,267,y))
        px = view.bounds(y,u-phase+PI/2)[2]
      }
      return [px,py]
    }
    if (material === 1 || material === 3) {
      const side = Math.sign(x)
      const d = hypot(u,v)
      const socket = ramp(92,32,d)
      const pupilX = side > 0 ? eye[0] : 224
      const width = view.eyeWidth
      const local = material === 3 ? 1-ramp(27,46,d) : 0
      const dx = pupilX - (center + side*pupil[0]*cos(yaw) - pupil[2]*sin(yaw))
      px += dx*socket*(side > 0 || !yaw ? 1 : 0)
      px = mix(px,pupilX+side*u*width,local*(side > 0 || !yaw ? 1 : 0))
      py += (eye[1]-eyeY)*socket
      // Register the reflected light on the upper cornea independently
      // of the iris. Keep the pupil center and the lid fixed.
      if (material === 3 && side > 0) {
        const shine = ramp(21,5,abs(u+2))*ramp(0,7,-v)*ramp(19,11,-v)
        px += (view.glint+2*width)*shine
      }
    }
    // Allow the last rows of nape feathers to reach the silhouette at
    // grazing incidence, including the longer tips above the shoulders.
    const nape = ramp(373,470,px)*ramp(34,128,y)*ramp(420,374,y)
    px += nape*(17+19*ramp(300,363,y))
    const fringe = ramp(265,155,px)*ramp(418,384,y)
    px -= fringe*(22*ramp(.46,0,yaw)+15*ramp(274,334,y)*ramp(405,363,y))
    py -= 10*ramp(104,47,y)
    return [px,py]
  }

  // Store bill coverage in the otherwise unused alpha channel. When a
  // camera could only see the bill, sample the throat from the other one.
  function texture(photo) {
    const size = 2*SIDE
    const tile = document.createElement('canvas')
    tile.width = tile.height = size
    const ctx = tile.getContext('2d', {willReadFrequently:true})
    ctx.drawImage(photo,0,0)
    const pixels = ctx.getImageData(0,0,size,size).data
    for (let i = 3; i < pixels.length; i+=4) pixels[i] = 0
    for (const view of views) {
      const [dx,dy] = view.tile
      const stretch = view.tip[1]-336
      for (let y = 164+Math.ceil(.54*stretch); y < view.tip[1]; y++) {
        const h = 164 + (y-164-.54*stretch)/(1+.46*stretch/172)
        const left = view.bounds(h,0)[2]
        const right = view.bounds(h,PI)[2]
        const coverage = Math.round(255*ramp(224,288,y))
        for (let x = Math.floor(left)-2; x < right+2; x++) {
          pixels[4*((dy+y)*size+dx+x)+3] = coverage
        }
      }
    }
    return new Uint8Array(pixels.buffer)
  }

  function build() {
    const points = [], indices = [], parts = []
    function grid(name, across, down, sample, winding = 1) {
      const start = points.length / stride
      const first = indices.length
      for (let j = 0; j <= down; j++) {
        for (let i = 0; i <= across; i++) {
          const [p, joint, material, u = 0, v = 0] = sample(i/across, j/down)
          const k = points.length / stride
          points.push(...p, 0, 0, 0, joint, material)
          for (const view of views) points.push(...project(view, p, joint, material, u, v))
          const base = k*stride + 8
          for (let m = 0; m < views.length; m++) {
            const yaw = joint*views[m].yaw
            const projected = SIDE/2+p[0]*cos(yaw)-p[2]*sin(yaw)
            points.push(points[base+2*m]-projected)
          }
          for (let m = 0; m < views.length; m++) points.push(points[base+2*m+1]-p[1])
          if (i && j) {
            const b = k - across - 1
            if (winding > 0) indices.push(b - 1, b, k, b - 1, k, k - 1)
            else indices.push(b - 1, k, b, b - 1, k - 1, k)
          }
        }
      }
      for (let j = 0; j <= down; j++) {
        for (let i = 0; i <= across; i++) {
          const k = stride * (start + j * (across + 1) + i)
          const col = stride * (across + 1)
          const a = k - (i ? stride : 0), b = k + (i < across ? stride : 0)
          const c = k - (j ? col : 0), d = k + (j < down ? col : 0)
          const x = points[b]-points[a], y = points[b+1]-points[a+1], z = points[b+2]-points[a+2]
          const s = points[d]-points[c], t = points[d+1]-points[c+1], r = points[d+2]-points[c+2]
          const nx = y*r-z*t, ny = z*s-x*r, nz = x*t-y*s
          const length = winding * (hypot(nx, ny, nz) || 1)
          points[k+3] = nx / length
          points[k+4] = ny / length
          points[k+5] = nz / length
        }
      }
      parts.push({name, first, count:indices.length - first})
    }

    function shell(name, shape, map, rows, top = shape.top, bottom = shape.bottom) {
      const columns = name === 'upper mandible' ? 88 : name === 'wing' ? 28 : 60
      grid(name, columns, rows, (u, v) => {
        // Put more vertices along the two nostril rims and the bone
        // ridge. The hidden underside of the bill needs fewer sections.
        const angle = (u - .5) * TAU
        const a = shape === upper ? angle-.52*sin(angle) : angle
        const y = mix(top, bottom, .5 - .5*cos(PI*v))
        return map(shape(y, a), a)
      })
    }

    function face(p, a) {
      const u = (abs(a) - azimuth) * arc, v = p[1]-eyeY
      const recess = 22*ramp(52,25,hypot(u,v))
      p[0] -= sin(a)*recess
      p[2] -= cos(a)*recess
      return [p,neck(p[1]),1,u,v]
    }

    // The studio surrounds the mesh and catches individual feather tips
    // outside the last section of the nape. It is behind all body parts.
    grid('studio', 1, 1, (u,v) => [[u*SIDE,v*SIDE,-650],0,5])
    shell('head', skull, face, 48, headSections.top, 269)
    shell('neck', skull, face, 26, 269, 419)
    shell('breast', skull, face, 12, 419, headSections.bottom)
    // Overlap the feather rows so the tips lift off the nape on rotation.
    let seed = 163
    function random() {
      seed = Math.imul(seed, 16807) >>> 0
      return seed / 4294967296
    }

    // Sweep the shaft down and back. Shorter outer barbs round the tip
    // and the vane cups towards the surface at either edge.
    function vane(w, v) {
      return v*(1-.26*w*w*v)
    }

    function contour(row) {
      const y = row < 11 ? 43 + row*21 : 274 + (row-11)*27
      const spread = skull(y + (row < 4 ? 24 : 0), PI/2)[0]
      const count = Math.round(max(10, TAU*spread / (row < 11 ? 27 : 37)))
      const collar = row >= 11
      for (let j = 0; j < count; j++) {
        const a = -PI + (j+.5*(row%2)+.24*random())*TAU/count
        const edge = 1.61 + .38*ramp(55,130,y) - 1.7*ramp(156,256,y)
        if (!collar && abs(a) < edge) continue
        const sweep = collar ? 8*cos(a)+7*sin(a*3+.22*row) : 5*sin(5*a)-3
        const start = y + 8*random() + sweep - (collar ? 24 : 0)
        const length = (collar ? 68 : 49) * (.88+.234*random())
        const width = (.76+.18*random())*TAU/count
        const lift = (collar ? 7 : 6)+4*random()
        const drift = Math.sign(a)*(.075+.16*random())*(collar ? .34 : 1)
        grid('contour feather', 4, 3, (u, v) => {
          const w = 2*u-1
          const s = start + length*vane(w,v)
          const angle = a + width*w*(.62+.35*sin(PI*.95*v)) + drift*v
          const p = skull(s, angle)
          const h = lift*(v**1.46 - .32*w*w) - 1.5
          p[0] += sin(angle)*h
          p[2] += cos(angle)*h
          p[1] -= h*ramp(119,47,s)
          return [p, neck(p[1]), collar ? 7 : 6, w, v]
        })
      }
    }
    for (let row = 22; row >= 0; row--) contour(row)

    for (const side of [-1, 1]) {
      function shoulder(y, a) {
        const p = wing(y,a)
        p[0] += side*(163+40*ramp(377,510,y))
        return p
      }
      shell('wing', shoulder, p => [p,0,0], 17, wing.top, wing.bottom)
      for (let row = 5; row >= 0; row--) {
        const count = 12 + row
        for (let j = 0; j < count; j++) {
          const angle = (j+.5*(row%2)+.19*random())*TAU/count
          const root = 362+row*31+random()*8
          const length = (row ? 69 : 54)+22*random()
          grid('wing covert', 4, 2, (u, v) => {
            const w = 2*u-1
            const y = root+length*vane(w,v)
            const a = angle + w*4.93*(1-.28*v*v)/count + side*.37*v
            const p = shoulder(y,a)
            const lift = (row ? 13 : 17)*v*v-2*w*w+1
            p[0] += sin(a)*lift
            p[2] += cos(a)*lift
            return [p,0,8,w,v]
          })
        }
      }
    }

    shell('lower mandible', lower, (p,a) => [p,1,4,a,p[1]], 24)
    shell('upper mandible', upper, (p, a) => {
      const y = p[1]
      const u = (abs(a)-.78)*42, v = y-191+u*.12
      const r = hypot(u/5.1, v/5.9)
      const nostril = 5.2*ramp(1.21,.6,r) - 1.35*Math.exp(-(((r-1.37)/.41)**2))
      const ridge = 2.4*ramp(.55,0,abs(a))*ramp(192,216,y)*ramp(333,305,y)
      const depth = nostril - ridge
      p[0] -= sin(a)*depth
      p[2] -= cos(a)*depth
      return [p,1,2,a,y]
    }, 68)

    for (const side of [-1, 1]) {
      grid('eye', 80, 36, (s, t) => {
        const a = TAU*s
        // Concentrate the rings where the cornea meets the eyelid.
        const radius = 46*t + 3.8*sin(TAU*t)
        const u = cos(a)*radius, v = sin(a)*radius
        // A spherical cornea meets the raised lid, then a second,
        // shallower orbital fold. Both roll into the cheek at the edge.
        const dome = Math.sqrt(max(0,39*39-radius*radius))-31.5
        const lid = (3.3-.75*sin(a))*Math.exp(-(((radius-24.5)/3.8)**2))
        const fold = 1.35*Math.exp(-(((radius-31)/3.5)**2))
        const lift = mix(dome,lid+fold,ramp(19,22,radius))
        const p = orbit(side,u,v,lift)
        return [p,1,3,u,v]
      }, -side)
    }
    // Draw the visible surfaces first. Depth rejection then skips most
    // of the work behind the bill, plumage and eyes.
    const order = new Uint32Array(indices.length)
    let at = 0
    for (const part of parts.slice().reverse()) {
      order.set(indices.slice(part.first,part.first+part.count),at)
      part.first = at
      at += part.count
    }
    return {vertices:new Float32Array(points), indices:order, parts}
  }

  // Keep the main thread available for input and the first paint.
  function prepare() {
    return new Promise((resolve,reject) => {
      const worker = new Worker('boo-model.js')
      worker.onmessage = event => {
        worker.terminate()
        resolve(event.data)
      }
      worker.onerror = () => {
        worker.terminate()
        reject()
      }
    }).catch(build)
  }
  return {build, prepare, texture, stride, pupil, gaze, iris, views}
})()

if (typeof WorkerGlobalScope !== 'undefined' && self instanceof WorkerGlobalScope) {
  const mesh = BooModel.build()
  postMessage(mesh,[mesh.vertices.buffer,mesh.indices.buffer])
}
