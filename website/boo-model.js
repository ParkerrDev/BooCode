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
    return (y, a) => {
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
  }

  const skull = loft([
    [42,0,6,6], [47,43,60,-54], [64,78,111,-102], [99,115,160,-141],
    [133,131,190,-162], [155,135,201,-173], [173,137,202,-180],
    [194,141,194,-189], [227,151,173,-199], [269,160,164,-201],
    [308,157,150,-194], [339,157,140,-178], [380,158,150,-168],
    [419,169,167,-164], [507,203,196,-189], [608,212,208,-203],
    [740,182,173,-152], [890,0,0,0]
  ])
  const cere = loft([
    [158,0,185,185], [171,29,208,157], [181,38,219,152],
    [193,43,225,151], [201,46,228,150], [208,44,215,160], [214,0,179,179]
  ])
  const wing = loft([
    [374,0,-32,-32], [394,29,37,-110], [432,46,78,-168],
    [505,61,87,-190], [621,54,49,-181], [780,0,-114,-114]
  ])
  const upper = loft([
    [161,0,186,186], [178,32,202,168], [194,44,217,158],
    [214,49,230,154], [230,49,237,159], [253,43,241,178],
    [277,34,238,199], [290,25,234,206], [304,17,228,206],
    [323,9,216,203], [336,0,199,199]
  ])
  const lower = loft([
    [207,0,146,146], [224,38,161,123], [245,46,169,117],
    [269,46,189,122], [282,41,204,129], [294,34,192,133],
    [304,25,175,141], [307,0,155,155]
  ])

  // Both eyes sit on the skull. The cornea projects beyond the orbital rim.
  const azimuth = Math.acos((108 - 11) / 191)
  const eyeY = 173, iris = 22, arc = 178
  const gaze = Math.atan2(191 * sin(azimuth), 137 * cos(azimuth))
  function orbit(side, u, v, lift) {
    const base = skull(eyeY + v, side * (azimuth + u / arc))
    const center = skull(eyeY, azimuth)
    const r = ramp(24, 46, hypot(u, v))
    const x = center[0] + u*cos(gaze)
    const z = center[2] - u*sin(gaze)
    return [side * (mix(x, abs(base[0]), r) + lift*sin(gaze)), eyeY + v,
      mix(z, base[2], r) + lift*cos(gaze)]
  }
  const pupil = orbit(1, 0, 0, 10.25)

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

    function shell(name, shape, top, bottom, map, rows = 54) {
      grid(name, name === 'cere' ? 68 : 48, Math.ceil(rows*.56), (u, v) => {
        const a = (u - .5) * TAU
        const y = mix(top, bottom, .5 - .5*cos(PI*v))
        return map(shape(y, a), a)
      })
    }

    function face(p, a) {
      const [x, y, z] = p
      const u = (abs(a) - azimuth) * arc, v = y - eyeY
      const side = 313 - z
      // Continue the contour feathers behind the mandibles. Their own UVs
      // carry the horn, so opening up a side view never reveals a second bill.
      const edge = 106 + 67 * ramp(165, 196, y) + 26 * ramp(273, 362, y)
      const front = max(edge + 8*sin(4*abs(a)), side)
      const back = 346 + 51*sin(5*a + y*.012)
      const tx = mix(front, back, ramp(2.05, 2.72, abs(a)))
      const cap = mix(69 + 27*sin(2*a), y, ramp(42, 88, y))
      const uv = [SIDE + min(475, tx), SIDE + max(57, cap)]
      return [p, uv, ramp(421, 232, y), 1, u, v]
    }

    shell('head', skull, 42, 269, face, 64)
    shell('neck', skull, 269, 419, face, 35)
    shell('breast', skull, 419, 890, face, 34)
    // Shingled feather vanes follow the contour of the crown and ruff. The
    // root sits inside the skin and the rounded tip lifts off the next row.
    let seed = 163
    const random = () => {
      seed = Math.imul(seed, 16807) >>> 0
      return seed / 4294967296
    }
    for (let row = 0; row < 20; row++) {
      const y = 44 + row*24 + max(0,row-10)*6
      const spread = skull(y, PI/2)[0]
      const count = Math.round(max(9, 6.28 * spread / (row < 10 ? 35 : 48)))
      for (let j = 0; j < count; j++) {
        const angle = -PI + (j + .5*(row%2) + .18*random())*TAU/count
        const start = y + 9*random()
        const len = (row < 10 ? 41 : 54) * (.88+.22*random())
        const fan = .65 + .1*random()
        const lift = (y < 109 ? 3.5 : 6.2)+5*random()
        const drift = (.045+.15*random()) * Math.sign(angle)
        const tone = .91 + .15*random()
        if (y > 67 && y < 261 && abs(angle) < 1.4) continue
        grid('feather', 4, 3, (u, v) => {
          const w = 2*u-1
          const s = start + len*v*(1-.23*w**4)
          const a = angle + (w*TAU*fan/count)*(.8+.2*sin(v*PI)) + drift*v*(y < 300 ? 1 : .32)
          const p = skull(s, a)
          const curve = lift * (v**1.45 - .28*w*w) - 1.8
          p[0] += sin(a)*curve
          p[2] += cos(a)*curve
          p[1] -= curve*ramp(118,45,s)
          const sample = face(p, a)
          if (abs(a) > 2.16 && start < 301) {
            sample[1] = [SIDE + 337 + 58*sin(angle*3.1) + 17*w, SIDE + max(60, s+11)]
            sample[3] = 6
          }
          if (start > 300) {
            sample[1] = [315 + 108*sin(angle*1.31) + 19*w, min(596, 77+s*.87)]
            sample[3] = 6
          }
          sample[6] = tone * (.71 + .33*ramp(.12,.77,v) - .11*ramp(.85,1,v))
          return sample
        })
      }
    }
    for (const side of [-1, 1]) {
      shell('wing', wing, 373, 780, (p, a) => {
        p[0] += side * (150 + 49 * ramp(377, 510, p[1]))
        const w = (side * sin(a) + 1) / 2
        const u = mix(151, 123, w) - 40*ramp(407,525,p[1])
        return [p, [side < 0 ? u : 628 - u, clamp(p[1] + 28, 428, 595)], 0, 0]
      })
    }

    for (const side of [-1, 1]) {
      for (let row = 0; row < 6; row++) {
        for (let j = 0; j < 16; j++) {
          const angle = (j+.5*(row%2)+.14*random())*TAU/16
          const root = 381+row*34+random()*12
          const length = 44+22*random()
          const tx = 136-36*ramp(406,537,root)
          grid('wing covert', 4, 2, (u, v) => {
            const w = 2*u-1
            const y = root+length*v*(1-.29*w**4)
            const a = angle+.26*w-.19*side*v
            const p = wing(y,a)
            const lift = 7*v*v-2*w*w-1.4
            p[0] += side*(150+49*ramp(377,510,y))+sin(a)*lift
            p[2] += cos(a)*lift
            return [p,[tx+12*w,min(590, y+35)],0,0,0,0,.69+.32*v]
          })
        }
      }
    }

    shell('cere', cere, 158, 214, (p, a) => {
      const u = (abs(a)-.696)*38, v = p[1]-191
      p[1] += ramp(194,205,p[1]) * (5*cos(3.8*a + PI) - 1.5)
      const r = hypot(u/6.9, v/8.2)
      const depth = 2.5*ramp(1.08,.69,r)-1.2*Math.exp(-(((r-1.2)/.26)**2))
      p[0] -= sin(a)*depth
      p[2] -= cos(a)*depth
      return [p, [151+4.3*u,641+4.0*v], 1, 5, u, v]
    }, 32)

    function horn(p, a, top) {
      if (top) {
        const brow = 1-ramp(193,220,p[1])
        p[2] -= 11*brow
        p[2] += 20*brow*ramp(.65,0,abs(a))
      }
      const y = p[1], z = p[2]
      const left = max(76, 313 - z)
      const uv = [SIDE + left, SIDE + clamp(y, 203, 327)]
      const shade = top ? .96 : .61 + .32 * ramp(245, 293, y)
      return [p, uv, 1, top ? 2 : 4, a, y, shade]
    }
    shell('lower mandible', lower, 207, 307, (p, a) => horn(p, a, false), 32)
    shell('upper mandible', upper, 161, 336, (p, a) => horn(p, a, true), 54)

    for (const side of [-1, 1]) {
      grid('eye', 64, 24, (s, t) => {
        const a = TAU*s, radius = 46*t
        const u = cos(a)*radius, v = sin(a)*radius
        const bulge = 10 - 5 * (radius/iris) ** 2
        const rim = 6.8 * Math.exp(-(((radius-25)/10) ** 2))
        const lift = mix(bulge, rim, ramp(20, 23, radius)) + .25
        return [orbit(side, u, v, lift), [0, 0], 1, 3, u, v]
      }, -side)
    }
    return {vertices:new Float32Array(points), indices:new Uint32Array(indices), parts}
  }

  return {build, stride, pupil, gaze, iris}
})()
