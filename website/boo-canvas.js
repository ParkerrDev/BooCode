'use strict'

// The same indexed model for browsers without WebGL. Project the joints
// once per vertex, then depth-test textured triangles in a bounded buffer.
function canvasBird(canvas, photo, refresh) {
  const ctx = canvas.getContext('2d')
  const mesh = BooModel.build()
  const {vertices,indices,parts} = mesh
  const stride = BooModel.stride
  const screen = new Float32Array(vertices.length)
  let frame, depth, color, bottom
  function read(image) {
    const tile = document.createElement('canvas')
    tile.width = tile.height = 1254
    const pen = tile.getContext('2d', {willReadFrequently:true})
    pen.drawImage(image, 0, 0)
    return new Uint32Array(pen.getImageData(0,0,1254,1254).data.buffer)
  }
  const base = new Uint32Array(BooModel.texture(photo).buffer)
  let eye, crown
  function detail(src, accept) {
    const image = new Image()
    image.onload = () => { accept(read(image)); refresh() }
    image.src = src
  }
  detail('images/boo-eye.webp', pixels => {eye = pixels})
  detail('images/boo-crown.webp', pixels => {crown = pixels})

  function project(pose, x, y, scale, start) {
    const {a, b, yaw, orbit, weights, center, focus, pitch, tilt} = pose
    const [w0,w1,w2,w3] = weights
    const uv = 8 + 2*pose.index
    const eyeWidth = Math.cos(yaw-BooModel.gaze)
    const c = Math.cos(tilt), s = Math.sin(tilt)
    let last = -1, cy, sy, cp, sp, cr, sr
    for (let i = start; i < vertices.length; i += stride) {
      const joint = vertices[i+6], studio = vertices[i+7] === 5
      if (joint !== last) {
        const angle = yaw*joint + orbit*(1-joint)
        cy = Math.cos(angle)
        sy = Math.sin(angle)
        cp = Math.cos(pitch*joint)
        sp = Math.sin(pitch*joint)
        cr = Math.cos(tilt*joint)
        sr = Math.sin(tilt*joint)
        last = joint
      }
      const px = vertices[i], py = vertices[i+1], pz = vertices[i+2]
      const dx = w0*vertices[i+16]+w1*vertices[i+17]+w2*vertices[i+18]+w3*vertices[i+19]
      const dy = w0*vertices[i+20]+w1*vertices[i+21]+w2*vertices[i+22]+w3*vertices[i+23]
      const side = px*cy-pz*sy+dx
      const depth = px*sy+pz*cy
      const height = (py-232+dy)*cp-depth*sp
      const tx = studio ? px-center[0] : side*cr-height*sr-focus[0]
      const ty = studio ? py-center[1] : side*sr+height*cr-focus[1]
      screen[i] = x + tx*scale
      screen[i+1] = y + ty*scale
      screen[i+2] = studio ? -650 : (py-232+dy)*sp+depth*cp
      screen[i+3] = vertices[i+uv]+a.tile[0]
      screen[i+4] = vertices[i+uv+1]+a.tile[1]
      screen[i+5] = vertices[i+uv+2]+b.tile[0]
      screen[i+6] = vertices[i+uv+3]+b.tile[1]
      screen[i+7] = (tx*c+ty*s)/eyeWidth
      screen[i+8] = ty*c-tx*s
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
  function triangle(a, b, c, f, macroMix, fringe) {
    const ax = screen[a], ay = screen[a+1]
    const bx = screen[b]-ax, by = screen[b+1]-ay, cx = screen[c]-ax, cy = screen[c+1]-ay
    const area = bx*cy - by*cx
    if (area <= .0001) return
    const minX = Math.max(0, Math.floor(ax + Math.min(0,bx,cx)))
    const minY = Math.max(0, Math.floor(ay + Math.min(0,by,cy)))
    const maxX = Math.min(frame.width, Math.ceil(ax + Math.max(0,bx,cx)))
    const maxY = Math.min(frame.height, Math.ceil(ay + Math.max(0,by,cy)))
    if (minX >= maxX || minY >= maxY) return
    const id = vertices[a+7]
    for (let y = minY; y < maxY; y++) {
      for (let x = minX; x < maxX; x++) {
        const u = ((x+.5-ax)*cy - (y+.5-ay)*cx)/area
        const v = ((y+.5-ay)*bx - (x+.5-ax)*by)/area
        const w = 1-u-v
        if (u < 0 || v < 0 || w < 0) continue
        const index = y*frame.width+x
        const z = w*screen[a+2]+u*screen[b+2]+v*screen[c+2]
        if (z < depth[index]) continue
        const x1 = w*screen[a+3]+u*screen[b+3]+v*screen[c+3]
        const y1 = w*screen[a+4]+u*screen[b+4]+v*screen[c+4]
        const x2 = w*screen[a+5]+u*screen[b+5]+v*screen[c+5]
        const y2 = w*screen[a+6]+u*screen[b+6]+v*screen[c+6]
        if (y1 >= bottom) continue
        const left = sample(base,x1,y1), right = sample(base,x2,y2)
        let weight = f
        if (id !== 2 && id !== 4 && id !== 5) {
          const visibleA = (1-f)*(1-.995*(left>>>24)/255)
          const visibleB = f*(1-.995*(right>>>24)/255)
          weight = visibleB/(visibleA+visibleB)
        }
        let pigment = blend(left,right,weight)
        if (id === 5) pigment = blend(0,pigment,fringe)
        if (macroMix && eye && crown) {
          const dx = w*screen[a+7]+u*screen[b+7]+v*screen[c+7]
          const dy = w*screen[a+8]+u*screen[b+8]+v*screen[c+8]
          const r = Math.sqrt(dx*dx+dy*dy)
          if (r < 126) {
            const k = 97/BooModel.iris
            const mask = (1-ramp(64,126,r))*(1-ramp(48,84,-dx)*ramp(-30,8,dy))
            const feather = sample(crown,648+dx*k,573+dy*k)
            pigment = blend(pigment,feather,mask*macroMix)
          }
          if (r < 44) {
            const k = 241/BooModel.iris
            const iris = sample(eye,618+dx*k,623+dy*k)
            pigment = blend(pigment,iris,(1-ramp(29,44,r))*macroMix)
          }
        }
        depth[index] = z
        color[index] = pigment | 0xff000000
      }
    }
  }
  return (pose, width, height, x, y, scale) => {
    if (!frame || width !== canvas.width || height !== canvas.height) {
      canvas.width = width
      canvas.height = height
      frame = ctx.createImageData(width,height)
      depth = new Float32Array(width*height)
      color = new Uint32Array(frame.data.buffer)
    }
    color.fill(0)
    depth.fill(-Infinity)
    const inside = Math.hypot(Math.max(width-x,x),Math.max(height-y,y)) < 32*scale
    const first = inside ? parts.at(-1).first : pose.fringe ? 0 : parts[1].first
    project(pose,x,y,scale,indices[first]*stride)
    bottom = pose.a.tile[1]+SIDE
    const f = ramp(0,1,pose.f)
    for (let i = first; i < indices.length; i += 3) {
      triangle(indices[i]*stride,indices[i+1]*stride,indices[i+2]*stride,f,pose.macroMix,pose.fringe)
    }
    ctx.putImageData(frame,0,0)
  }
}
