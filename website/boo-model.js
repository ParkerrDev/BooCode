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
  const stride = 13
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

  const skull = loft([
    [42,0,28,28], [42.3,11,43,13], [43.4,23,60,-5],
    [47,41,84,-30], [59,75,131,-76], [82,108,173,-114],
    [109,126,201,-143], [133,133,215,-162], [153,137,220,-173],
    [171,139,211,-181], [185,142,191,-187], [204,145,167,-193],
    [229,147,163,-197], [256,151,156,-196], [286,147,143,-186],
    [318,143,132,-174], [352,146,137,-169], [390,159,155,-165],
    [433,178,177,-171], [508,205,197,-189], [608,212,208,-203],
    [740,182,173,-152], [890,0,0,0]
  ])
  const wing = loft([
    [362,0,-41,-41], [384,24,22,-115], [422,40,66,-157],
    [505,56,89,-186], [621,54,49,-181], [780,0,-114,-114]
  ])
  // The cere and upper mandible share a continuous surface. The cutting
  // edge turns back under the lower mandible as it narrows to the tip.
  const upper = loft([
    [152,0,196,196], [162,27,216,164], [174,40,227,136],
    [188,47,235,125], [204,50,241,127], [222,51,245,138],
    [242,45,244,159], [257,38,239,177], [266,32,234,186],
    [278,24,225,192], [293,19,214,183], [309,12,193,169],
    [318,6,175,162], [321,0,155,155]
  ])
  const lower = loft([
    [203,0,124,124], [213,30,143,104], [235,45,154,97],
    [249,43,181,103], [262,42,195,106], [275,38,198,109],
    [283,30,196,117], [289,21,187,128], [292,13,175,139], [293,0,157,157]
  ])

  const eyeY = 144, iris = 19.6, arc = 176
  const azimuth = Math.acos((112 - 25) / 194)
  const gaze = Math.atan2(194 * sin(azimuth), 135 * cos(azimuth))
  function orbit(side, u, v, lift) {
    const base = skull(eyeY + v, side * (azimuth + u / arc))
    const center = skull(eyeY, azimuth)
    const r = ramp(20, 46, hypot(u, v))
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
          const [p, uv, joint, material, u = 0, v = 0, shade = 1] = sample(i/across, j/down)
          const k = points.length / stride
          points.push(...p, 0, 0, 0, uv[0], uv[1], joint, material, u, v, shade)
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

    function face(p, a) {
      const [, y, z] = p
      const u = (abs(a) - azimuth) * arc, v = y - eyeY
      const side = 313 - z
      // Continue the contour feathers behind the mandibles. Their own UVs
      // carry the horn, so opening up a side view never reveals a second bill.
      const edge = 109 + 63 * ramp(177, 205, y) + 19 * ramp(273, 362, y)
      const front = max(edge + 8*sin(4*abs(a)), side)
      const back = 346 + 51*sin(5*a + y*.012)
      const tx = mix(front, back, ramp(2.05, 2.72, abs(a)))
      const cap = mix(63 + 7*sin(2*a), y + 17*ramp(81,155,y), ramp(47, 89, y))
      const uv = [SIDE + min(475, tx), SIDE + max(57, cap)]
      return [p, uv, ramp(421, 232, y), 1, u, v]
    }

    shell('head', skull, face, 64, skull.top, 269)
    shell('neck', skull, face, 20, 269, 419)
    shell('breast', skull, face, 15, 419)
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
        const tone = .90+.178*random()
        grid('contour feather', 5, 3, (u, v) => {
          const w = 2*u-1
          const s = start + length*v
          const angle = a + width*w*(.74+.26*sin(PI*.84*v)) + drift*v
          const p = skull(s, angle)
          const h = lift*(v**1.46 - .22*w*w) - 1.5
          p[0] += sin(angle)*h
          p[2] += cos(angle)*h
          p[1] -= h*ramp(119,47,s)
          const sample = face(p, angle)
          const uv = collar ? [317 + 103*sin(a*1.31) + 21*w, min(595,84+s*.85)] : sample[1]
          return [p, uv, sample[2], collar ? 7 : 6, w, v, tone]
        })
      }
    }
    for (let row = 22; row >= 0; row--) contour(row)

    for (const side of [-1, 1]) {
      function shoulder(y, a) {
        const p = wing(y,a)
        p[0] += side*(150+49*ramp(377,510,y))
        return p
      }
      shell('wing', shoulder, (p, a) => {
        const u = mix(151, 126, (side*sin(a)+1)/2) - 40*ramp(407,525,p[1])
        return [p, [u,clamp(p[1]+30,435,595)],0,0]
      }, 17, wing.top, wing.bottom)
      for (let row = 5; row >= 0; row--) {
        const count = 12 + row
        for (let j = 0; j < count; j++) {
          const angle = (j+.5*(row%2)+.19*random())*TAU/count
          const root = 362+row*31+random()*8
          const length = (row ? 69 : 54)+22*random()
          const tx = 136-36*ramp(406,537,root)
          const tone = .88 + random()*.19
          grid('wing covert', 5, 3, (u, v) => {
            const w = 2*u-1
            const y = root+length*v
            const a = angle + w*4.93/count + side*.37*v
            const p = shoulder(y,a)
            const lift = (row ? 13 : 17)*v*v-2*w*w+1
            p[0] += sin(a)*lift
            p[2] += cos(a)*lift
            return [p,[tx+13*w,min(590,y+36)],0,8,w,v,tone]
          })
        }
      }
    }

    shell('lower mandible', lower, (p, a) => {
      const y = p[1]
      return [p, [SIDE+clamp(313-p[2],130,161),SIDE+clamp(y+11,237,299)],
        1, 4, a, y, .72 + .27*ramp(228,275,y)]
    }, 26)
    shell('upper mandible', upper, (p, a) => {
      const y = p[1]
      const u = (abs(a)-.61)*42, v = y-176+u*.12
      const r = hypot(u/5.1, v/5.9)
      const depth = 4.5*ramp(1.21,.63,r) - 1.4*Math.exp(-(((r-1.37)/.41)**2))
      p[0] -= sin(a)*depth
      p[2] -= cos(a)*depth
      const tx = clamp(313-p[2],78,142)
      return [p, [SIDE+tx,SIDE+clamp(y+15,209,314)], 1, 2, a, y]
    }, 70)

    for (const side of [-1, 1]) {
      grid('eye', 80, 24, (s, t) => {
        const a = TAU*s, radius = 46*t
        const u = cos(a)*radius, v = sin(a)*radius
        const bulge = 7.25 - 5 * (radius/iris) ** 2
        const rim = 3.5 * Math.exp(-(((radius-22.8)/8.4) ** 2))
        const lift = mix(bulge, rim, ramp(18.7, 21, radius)) + .25
        return [orbit(side, u, v, lift), [0, 0], 1, 3, u, v]
      }, -side)
    }
    return {vertices:new Float32Array(points), indices:new Uint32Array(indices), parts}
  }

  return {build, vanes, stride, pupil, gaze, iris, eyeY, arc, azimuth}
})()
