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
  // Position, normal, profile UV, joint weight, material, local coordinates,
  // shade and the second portrait UV with its blend weight.
  const stride = 16, distance = 5200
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
    [42,0,30,30], [43,18,55,7], [48,46,91,-39], [62,78,133,-87],
    [85,96,165,-120], [112,111,191,-148], [141,129,203,-169],
    [168,128,211,-181], [181,127,205,-187], [194,129,176,-192], [212,135,162,-196],
    [235,142,159,-201], [272,148,156,-201], [308,152,141,-192],
    [334,150,134,-179], [363,150,142,-162], [401,163,159,-168],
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
    [168,0,190,190], [175,28,207,158], [187,39,216,142],
    [202,46,227,133], [222,50,236,130], [234,49,240,142],
    [249,45,242,157], [263,37,242,177], [277,28,239,193],
    [288,23,235,201], [304,17,228,203], [320,11,216,201],
    [331,6,205,198], [335,0,199,199]
  ])
  const lower = loft([
    [219,0,130,130], [232,36,158,105], [248,36,177,102],
    [263,35,192,106], [279,34,205,109], [292,30,205,112],
    [301,23,198,124], [307,14,185,144], [309,0,165,165]
  ])

  const eyeY = 172, iris = 22, arc = 182
  const azimuth = Math.acos((106 - 14) / 196)
  const gaze = 1.01
  function orbit(side, u, v, lift) {
    const base = skull(eyeY + v, side * (azimuth + u / arc))
    const center = skull(eyeY, azimuth)
    const r = ramp(23, 46, hypot(u, v))
    const x = center[0] + u*cos(gaze)
    const z = center[2] - u*sin(gaze)
    return [side * (mix(x, abs(base[0]), r) + lift*sin(gaze)), eyeY + v,
      mix(z, base[2], r) + lift*cos(gaze)]
  }
  const pupil = orbit(1, 0, 0, 7.5)

  // Generate the vane material once. The two sides of the shaft grow
  // slightly different curved barbs. Mip levels filter them at a distance.
  function vanes() {
    const side = 256
    const pixels = new Uint8Array(side*side*4)
    let seed = 5507
    const grain = Float32Array.from({length:512}, () => {
      seed = Math.imul(seed, 16807) >>> 0
      return seed / 4294967296
    })
    for (let y = 0; y < side; y++) {
      for (let x = 0; x < side; x++) {
        const w = (x+.5)/side*2-1, v = (y+.5)/side
        const a = abs(w + .03*sin(v*5.5))
        const tip = .59 + .38*Math.sqrt(max(0,1-w*w))
        const barb = (v-.31*a**.86+.045*a*a+.002*sin(13*a+8*v))*99
        const id = Math.floor(barb) + (w < 0 ? 64 : 277)
        const noise = grain[id]
        const slit = noise**11 * .105 * ramp(.13,.85,a)
        const dist = min(tip-v, .96-a) - slit - .027*grain[id+99]
        const flute = .61 + .31*noise + .08*cos(TAU*barb)
        const shaft = ramp(.034,.002,a) * (1-ramp(.54,.93,v))
        const i = (y*side+x)*4
        const sheen = .24+.869*min(1,flute+.18*shaft)+.08*shaft
        const root = .59+.45*ramp(.34,.88,v)
        pixels[i] = min(255,224*sheen*root*(1-.12*w*w))
        pixels[i+1] = 255*ramp(-.023,.029,dist)*ramp(.22,.73,v)
        pixels[i+2] = 255*ramp(.006,.135,dist)
        pixels[i+3] = 255
      }
    }
    return {pixels,side}
  }

  function build() {
    const points = [], indices = [], parts = []
    function grid(name, across, down, sample, winding = 1) {
      const start = points.length / stride
      const first = indices.length
      for (let j = 0; j <= down; j++) {
        for (let i = 0; i <= across; i++) {
          const [p, uv, joint, material, u = 0, v = 0, shade = 1, fill = [0,0,0]] =
            sample(i/across, j/down)
          const k = points.length / stride
          points.push(...p, 0, 0, 0, uv[0], uv[1], joint, material, u, v, shade, ...fill)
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
      const columns = name === 'upper mandible' ? 96 : name === 'wing' ? 36 : 72
      grid(name, columns, rows, (u, v) => {
        const a = (u - .5) * TAU
        const y = mix(top, bottom, .5 - .5*cos(PI*v))
        return map(shape(y, a), a)
      })
    }

    // The side view projects onto the head, the frontal view onto the
    // breast. The coordinates follow the neutral pose of the neck joint.
    function portrait(p, joint) {
      const [x,y,z] = p
      const tx = SIDE/2 + mix(x,-z,joint) / hypot(1-joint,joint)
      return [SIDE + tx, SIDE + clamp(y,44,620)]
    }

    function headMap(p, a) {
      const [x,y,z] = p
      const joint = ramp(421,266,y)
      const uv = portrait(p,joint)
      const angle = abs(a)
      const u = (angle - azimuth) * arc
      const v = y-eyeY
      uv[0] = mix(SIDE+205+u,uv[0],ramp(42,81,hypot(u,v)))
      // The three-quarter portrait supplies feathers hidden under the brow.
      const browX = clamp(311+.76*abs(x)-.56*z+4*ramp(135,83,y),181,298)
      const browY = clamp(23+.81*y-9*ramp(115,184,y),49,169)
      const cheekX = 174+.46*abs(x)+.09*(y-230)
      const cheekY = SIDE+222+.72*(y-196)
      const feather = ramp(.80,.59,angle)
      const blend = feather*ramp(143,163,y)*ramp(354,297,y)
      uv[0] = mix(uv[0],SIDE+cheekX,blend)
      uv[1] = mix(uv[1],cheekY,blend)
      const border = 180+25*sin(3.68*angle)
      const weight = ramp(.93,.71,angle)*ramp(border+9,border-17,y)
      if (y < 230) return [uv,joint,[SIDE+browX,browY,weight]]
      // The throat turns into view just behind the bill.
      const neck = ramp(266,305,y)*ramp(403,337,y)*ramp(261,199,uv[0]-SIDE)
      return [uv,joint,[SIDE+291+.42*abs(x),y+19,neck]]
    }

    function face(p, a) {
      const u = (abs(a) - azimuth) * arc, v = p[1]-eyeY
      const [uv,joint,front] = headMap(p,a)
      const recess = 15*ramp(47,26,hypot(u,v))
      p[0] -= sin(a)*recess
      p[2] -= cos(a)*recess
      return [p,uv,joint,1,u,v,1,front]
    }

    shell('head', skull, face, 64, headSections.top, 269)
    shell('neck', skull, face, 20, 269, 419)
    shell('breast', skull, face, 15, 419, headSections.bottom)
    // Rows start under the row above. An overlapping rounded tip, cut by
    // individual barbs in the material, floats just above the next row.
    let seed = 163
    function random() {
      seed = Math.imul(seed, 16807) >>> 0
      return seed / 4294967296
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
        const tone = .98+.05*random()
        grid('contour feather', 5, 3, (u, v) => {
          const w = 2*u-1
          const s = start + length*v
          const angle = a + width*w*(.74+.26*sin(PI*.84*v)) + drift*v
          const p = skull(s, angle)
          const h = lift*(v**1.46 - .22*w*w) - 1.5
          p[0] += sin(angle)*h
          p[2] += cos(angle)*h
          p[1] -= h*ramp(119,47,s)
          const [uv,joint,front] = headMap(p,angle)
          return [p, uv, joint, collar ? 7 : 6, w, v, tone, front]
        })
      }
    }
    for (let row = 22; row >= 0; row--) contour(row)

    for (const side of [-1, 1]) {
      function shoulder(y, a) {
        const p = wing(y,a)
        p[0] += side*(158+45*ramp(377,510,y))
        return p
      }
      shell('wing', shoulder, p => [p,portrait(p,0),0,0], 17, wing.top, wing.bottom)
      for (let row = 5; row >= 0; row--) {
        const count = 12 + row
        for (let j = 0; j < count; j++) {
          const angle = (j+.5*(row%2)+.19*random())*TAU/count
          const root = 362+row*31+random()*8
          const length = (row ? 69 : 54)+22*random()
          const tone = .985 + random()*.045
          grid('wing covert', 5, 3, (u, v) => {
            const w = 2*u-1
            const y = root+length*v
            const a = angle + w*4.93/count + side*.37*v
            const p = shoulder(y,a)
            const lift = (row ? 13 : 17)*v*v-2*w*w+1
            p[0] += sin(a)*lift
            p[2] += cos(a)*lift
            return [p,portrait(p,0),0,8,w,v,tone]
          })
        }
      }
    }

    shell('lower mandible', lower, (p, a) => {
      const y = p[1]
      const tx = 142 - 16*cos(a) + 6*ramp(284,251,y)
      const ty = min(295,274 + .58*(y-273) + 8*cos(a))
      const shadow = (.4+.68*ramp(2.16,1.32,abs(a)))*(.53+.49*ramp(238,274,y))
      return [p,[SIDE+tx,SIDE+ty],1,4,a,y,shadow]
    }, 26)
    shell('upper mandible', upper, (p, a) => {
      const y = p[1]
      const u = (abs(a)-.64)*42, v = y-195+u*.12
      const r = hypot(u/5.1, v/5.9)
      const depth = 4.5*ramp(1.21,.63,r) - 1.4*Math.exp(-(((r-1.37)/.41)**2))
      p[0] -= sin(a)*depth
      p[2] -= cos(a)*depth
      const tx = mix(313-p[2]-cos(a)*depth, 113, .13)
      const sx = 198 + 44*sin(abs(a)) - 4*cos(a)
      const w = (1-ramp(1.06,1.58,abs(a)))*ramp(169,186,y)*(1-ramp(245,329,y))
      return [p, [SIDE+tx,SIDE+clamp(y,170,333)],1,2,a,y,1,[SIDE+sx,y+4,w]]
    }, 70)

    for (const side of [-1, 1]) {
      grid('eye', 80, 24, (s, t) => {
        const a = TAU*s, radius = 46*t
        const u = cos(a)*radius, v = sin(a)*radius
        const bulge = 7.25 - 5 * (radius/iris) ** 2
        const rim = 3.5 * Math.exp(-(((radius-25.5)/8.4) ** 2))
        const lift = mix(bulge, rim, ramp(20.7, 23, radius)) + .25
        const p = orbit(side,u,v,lift)
        const [uv,,front] = headMap(p,azimuth+u/arc)
        front[2] *= ramp(32,46,radius)
        return [p,uv,1,3,u,v,1,front]
      }, -side)
    }
    return {vertices:new Float32Array(points), indices:new Uint32Array(indices), parts}
  }

  return {build, vanes, stride, pupil, gaze, iris, distance}
})()
