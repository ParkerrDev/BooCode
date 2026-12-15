'use strict'

// The same indexed model for browsers without WebGL. Project the joints
// once per vertex, then depth-test textured triangles in a bounded buffer.
function canvasBird(canvas, photo, refresh) {
  const ctx = canvas.getContext('2d')
  const {vertices, indices, parts} = BooModel.build()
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
  function face(pigment, dx, dy, x) {
    if (dx < -12) {
      const front = sample(base,320+.81*x,Math.max(56,169+dy))
      const cheek = sample(base,943+Math.abs(x)*.65,Math.min(592,229+dy*.77))
      const brow = blend(front,cheek,ramp(-6,9,dy))
      const edge = -12 - 47*ramp(-68,-10,dy)
      pigment = blend(brow,pigment,ramp(edge-62,edge,dx))
    }
    if (dy > 103) {
      const ruff = sample(base,315+127*Math.sin(dx/178+1.038),Math.min(597,75+(173+dy)*.87))
      pigment = blend(pigment,ruff,ramp(103,180,dy))
    }
    const r = dx*dx+dy*dy
    if (!crown || r >= 9801) return pigment
    const detail = sample(crown,648+dx*97/22,573+dy*97/22)
    return blend(detail,pigment,ramp(2809,9801,r))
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
        depth[index] = z
        const tx = w*vertices[a+6]+u*vertices[b+6]+v*vertices[c+6]
        const ty = w*vertices[a+7]+u*vertices[b+7]+v*vertices[c+7]
        let lit = w*screen[a+3]+u*screen[b+3]+v*screen[c+3]
        const dx = w*vertices[a+10]+u*vertices[b+10]+v*vertices[c+10]
        const dy = w*vertices[a+11]+u*vertices[b+11]+v*vertices[c+11]
        const lateral = w*vertices[a]+u*vertices[b]+v*vertices[c]
        let pigment = sample(base,tx,ty)
        if (id === 1) {
          pigment = face(pigment,dx,dy,lateral)
        } else if (id === 2) {
          const horn = sample(base,320+.88*lateral,Math.max(222,177+(dy-174)*1.095))
          pigment = blend(horn,pigment,ramp(.18,1.15,Math.abs(dx)))
        } else if (id === 3) {
          const r = dx*dx+dy*dy
          const shut = Math.abs(dy+3.5*blink) > 24*(1-blink) && r < 490
          pigment = eye ? sample(eye,618+dx*241/22,623+(shut ? 27 : dy)*241/22)
            : sample(base,832+dx,799+dy)
          if (crown && r > 961) {
            const skin = sample(crown,648+dx*97/22,573+dy*97/22)
            pigment = blend(pigment,skin,ramp(961,2025,r))
          }
          lit = 1
        } else if (id === 5 && crown) {
          pigment = sample(crown,tx,ty)
          lit *= .86
        }
        out[index*4] = (pigment & 255)*lit
        out[index*4+1] = ((pigment >>> 8) & 255)*lit
        out[index*4+2] = ((pigment >>> 16) & 255)*lit
        out[index*4+3] = 255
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
