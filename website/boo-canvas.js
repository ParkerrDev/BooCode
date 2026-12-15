'use strict'

// The same indexed model for browsers without WebGL. Project the joints
// once per vertex, then depth-test textured triangles in a bounded buffer.
function canvasBird(canvas, photo, refresh) {
  const ctx = canvas.getContext('2d')
  const {vertices, indices, parts} = BooModel.build()
  const {side, pixels} = BooModel.vanes()
  const stride = BooModel.stride
  const screen = new Float32Array(vertices.length)
  let frame, depth
  function read(image) {
    const tile = document.createElement('canvas')
    tile.width = tile.height = 1254
    const pen = tile.getContext('2d', {willReadFrequently:true})
    pen.drawImage(image, 0, 0)
    return new Uint32Array(pen.getImageData(0,0,1254,1254).data.buffer)
  }
  const base = read(photo)
  let eye, crown
  function detail(src, accept) {
    const image = new Image()
    image.onload = () => { accept(read(image)); refresh() }
    image.src = src
  }
  detail('images/boo-eye.webp', pixels => {eye = pixels})
  detail('images/boo-crown.webp', pixels => {crown = pixels})

  function project(pose, x, y, scale, start) {
    const m = new Float64Array(9)
    for (let i = start; i < vertices.length; i += stride) {
      const joint = vertices[i+8]
      for (let k = 0; k < 9; k++) m[k] = pose.shoulders[k]*(1-joint) + pose.head[k]*joint
      for (const j of [0,6]) {
        const norm = Math.sqrt(m[j]**2 + m[j+1]**2 + m[j+2]**2)
        m[j] /= norm
        m[j+1] /= norm
        m[j+2] /= norm
      }
      const px = vertices[i], py = vertices[i+1]-232, pz = vertices[i+2]
      const z = px*m[2]+py*m[5]+pz*m[8]-pose.focus[2]
      const magnify = scale * 1650 / (1650-z)
      screen[i] = x + magnify*(px*m[0]+py*m[3]+pz*m[6]-pose.focus[0])
      screen[i+1] = y + magnify*(px*m[1]+py*m[4]+pz*m[7]-pose.focus[1])
      screen[i+2] = z
      const nx = vertices[i+3], ny = vertices[i+4], nz = vertices[i+5]
      const light = -.53*(nx*m[0]+ny*m[3]+nz*m[6]) - .73*(nx*m[1]+ny*m[4]+nz*m[7])
        + .53*(nx*m[2]+ny*m[5]+nz*m[8])
      screen[i+3] = (.83+.27*Math.max(0,light))*vertices[i+12]*(1-ramp(459,620,vertices[i+1]))
    }
  }

  function sample(data, x, y) {
    return data[(y|0)*1254 + (x|0)]
  }
  function blend(a, b, f) {
    const w = (f*256)|0
    const rb = ((a & 0xff00ff)*(256-w) + (b & 0xff00ff)*w) >>> 8
    const g = ((a & 0xff00)*(256-w) + (b & 0xff00)*w) >>> 8
    return (rb & 0xff00ff) | (g & 0xff00)
  }
  function rgb(r, g, b) {
    return Math.min(255, r) | (Math.min(255, g)<<8) | (Math.min(255, b)<<16)
  }
  function face(pigment, dx, dy, x, z) {
    const y = dy + BooModel.eyeY
    const angle = dx/BooModel.arc + BooModel.azimuth
    const ruff = sample(base,313+124*Math.sin(1.3*angle),Math.min(579,106+y*.87))
    const neck = blend(rgb(62,102,45),ruff,.39)
    if (y >= 309) return neck
    if (!crown) {
      const brow = sample(base,316+.91*x,Math.max(57,y+10))
      return blend(brow,pigment,ramp(.45,1.21,angle))
    }
    const u = 648 + dx*(4.94-1.72*ramp(5,189,-dx))
    const v = 573 + dy*4.94 - 172*(1-ramp(-151,-18,dx))*ramp(71,152,y)
    let cap = sample(crown,Math.min(1220,u),Math.min(1220,v))
    if (y < 95) {
      const top = sample(crown,Math.min(964,710-z*2.67),153+x*1.23)
      cap = blend(top,cap,ramp(54,95,y))
    }
    if (dx < -28 && dy > 14) {
      const cheek = sample(crown,418+(dx+194)*1.74,Math.min(1253,717+3.26*dy-.13*dx))
      cap = blend(cap,cheek,(1-ramp(-112,-28,dx))*ramp(14,38,dy))
    }
    const r = cap & 255, g = (cap>>>8) & 255, b = (cap>>>16) & 255
    if (g > r+13 && g > b) cap = rgb(r*.78,g*1.15,b+.23*g)
    else if (b > g*.7+10) cap = rgb(.69*r+48,.88*g+55,.96*b+52)
    return blend(blend(cap,pigment,ramp(76,138,dx)*ramp(58,110,y)),neck,ramp(248,309,y))
  }

  function bill(a, y) {
    const line = y-189+5.5*Math.cos(4.6*a)
    const stria = crown && sample(crown,17+Math.min(2.4,a)*71,792+(y-193)*1.15)
    const horn = blend(rgb(242,216,169),rgb(219,186,141),ramp(183,272,y))
    const grain = stria ? .17+((stria>>>8)&255)*.0041 : 1
    let color = blend(0,horn,Math.min(1,grain)*(1-.29*ramp(.95,2.4,a)))
    if (line < 2) {
      const u = (a-.61)*42, v = y-176+(a-.61)*5
      const gap = (u/5.1)**2+(v/5.9)**2
      const skin = blend(rgb(49,29,21),rgb(178,144,117),ramp(.42,1.3,gap))
      color = blend(skin,color,ramp(-1.3,1.7,line))
    }
    return color
  }

  function triangle(a, b, c, blink) {
    const ax = screen[a], ay = screen[a+1]
    const bx = screen[b]-ax, by = screen[b+1]-ay, cx = screen[c]-ax, cy = screen[c+1]-ay
    const area = bx*cy - by*cx
    if (area <= .0001) return
    const minX = Math.max(0, Math.floor(ax + Math.min(0,bx,cx)))
    const minY = Math.max(0, Math.floor(ay + Math.min(0,by,cy)))
    const maxX = Math.min(frame.width, Math.ceil(ax + Math.max(0,bx,cx)))
    const maxY = Math.min(frame.height, Math.ceil(ay + Math.max(0,by,cy)))
    if (minX >= maxX || minY >= maxY) return
    const id = vertices[a+9]
    const out = frame.data
    for (let y = minY; y < maxY; y++) {
      for (let x = minX; x < maxX; x++) {
        const u = ((x+.5-ax)*cy - (y+.5-ay)*cx)/area
        const v = ((y+.5-ay)*bx - (x+.5-ax)*by)/area
        const w = 1-u-v
        if (u < 0 || v < 0 || w < 0) continue
        const index = y*frame.width+x
        const z = w*screen[a+2]+u*screen[b+2]+v*screen[c+2]
        if (z < depth[index]) continue
        const tx = w*vertices[a+6]+u*vertices[b+6]+v*vertices[c+6]
        const ty = w*vertices[a+7]+u*vertices[b+7]+v*vertices[c+7]
        let lit = w*screen[a+3]+u*screen[b+3]+v*screen[c+3]
        const dx = w*vertices[a+10]+u*vertices[b+10]+v*vertices[c+10]
        const dy = w*vertices[a+11]+u*vertices[b+11]+v*vertices[c+11]
        const lateral = w*vertices[a]+u*vertices[b]+v*vertices[c]
        let pigment = sample(base,tx,ty)
        let alpha = 1
        if (id >= 6) {
          const sx = Math.min(side-1,(.5+.5*dx)*side|0)
          const sy = Math.min(side-1,dy*side|0)
          const i = 4*(sy*side+sx)
          alpha = pixels[i+1]/255
          if (alpha < .08) continue
          const tip = pixels[i+2]/255
          const h = w*vertices[a+1]+u*vertices[b+1]+v*vertices[c+1]
          const bri = ((pigment>>>8)&255)/255
          lit *= pixels[i]/224
          if (id === 6) {
            alpha *= .46+.54*ramp(68,137,h)
            const cap = 1-ramp(100,252,h+.73*(109-Math.abs(lateral)))
            const vane = blend(rgb(117,168,90),rgb(143,166,203),cap)
            pigment = blend(vane,pigment,.235)
            lit *= (.68+.66*bri)*(.56+.44*tip)
          } else if (id === 7) {
            pigment = blend(rgb(117,168,63),rgb(92,143,54),ramp(318,524,h))
            lit *= (.79+.54*bri)*(.54+.46*tip)*(.81+.19*ramp(265,390,h))
          } else {
            pigment = blend(rgb(80,135,47),pigment,.18)
            lit *= (.77+.85*bri)*(.67+.33*tip)
          }
        } else if (id === 1) {
          const z0 = w*vertices[a+2]+u*vertices[b+2]+v*vertices[c+2]
          pigment = face(pigment,dx,dy,lateral,z0)
          lit *= 1-.47*(1-ramp(25,83,Math.abs(lateral)))*ramp(11,55,dy)*(1-ramp(145,208,dy))
        } else if (id === 2) {
          pigment = bill(Math.abs(dx),dy)
          lit *= .68+.34*ramp(161,200,dy)
        } else if (id === 3) {
          const r = dx*dx+dy*dy
          const shut = Math.abs(dy+(3.5-.009*dx*dx)*blink) > 24*(1-blink) && r < 420
          const k = 241/BooModel.iris
          pigment = eye ? sample(eye,618+dx*k,623+(shut ? 27 : dy)*k)
            : sample(base,832+dx,799+dy)
          if (r > 361 && r < 1369) {
            const g = (pigment>>>8)&255
            pigment = blend(pigment,rgb(g*.9,g*.94,g),.78*ramp(361,484,r)*(1-ramp(784,1369,r)))
          }
          if (crown && r > 961) {
            pigment = blend(pigment,face(pigment,dx,dy,lateral,0),ramp(841,1849,r))
          }
          lit = 1
        } else if (id === 4) {
          const z0 = w*vertices[a+2]+u*vertices[b+2]+v*vertices[c+2]
          pigment = blend(rgb(225,188,147),pigment,.25)
          lit *= (.65+.38*ramp(133,175,z0))*(.98-.38*ramp(268,294,dy))
          lit *= (.48+.59*ramp(237,260,dy))*(.37+.63*ramp(.32,1.23,Math.abs(dx)))
        }
        depth[index] = z
        const i = index*4
        out[i] = (pigment & 255)*lit*alpha + out[i]*(1-alpha)
        out[i+1] = ((pigment>>>8)&255)*lit*alpha + out[i+1]*(1-alpha)
        out[i+2] = ((pigment>>>16)&255)*lit*alpha + out[i+2]*(1-alpha)
        out[i+3] = 255
      }
    }
  }
  return (pose, width, height, x, y, scale, blink) => {
    if (!frame || width !== canvas.width || height !== canvas.height) {
      canvas.width = width
      canvas.height = height
      frame = ctx.createImageData(width,height)
      depth = new Float32Array(width*height)
    }
    frame.data.fill(0)
    depth.fill(-Infinity)
    const first = Math.hypot(Math.max(width-x,x),Math.max(height-y,y)) < 32*scale ? parts.at(-1).first : 0
    project(pose,x,y,scale,indices[first]*stride)
    for (let i = first; i < indices.length; i += 3) {
      triangle(indices[i]*stride,indices[i+1]*stride,indices[i+2]*stride,blink)
    }
    ctx.putImageData(frame,0,0)
  }
}
