'use strict'

// The same indexed model for browsers without WebGL. Project the joints
// once per vertex, then depth-test textured triangles in a bounded buffer.
function canvasBird(canvas, photo, mesh = BooModel.build()) {
  const ctx = canvas.getContext('2d')
  const {vertices,indices,parts} = mesh
  const stride = BooModel.stride
  const screen = new Float32Array(vertices.length)
  let frame, depth, color, bottom
  const base = new Uint32Array(BooModel.texture(photo).buffer)

  function project(pose, x, y, scale) {
    const {a, b, yaw, orbit, weights, center, focus, pitch, tilt} = pose
    const [w0,w1,w2,w3] = weights
    const uv = 8 + 2*pose.index
    let last = -1, cy, sy, cp, sp, cr, sr
    for (let i = 0; i < vertices.length; i += stride) {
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
  function triangle(a, b, c, f, fringe) {
    const ax = screen[a], ay = screen[a+1]
    const bx = screen[b]-ax, by = screen[b+1]-ay, cx = screen[c]-ax, cy = screen[c+1]-ay
    const area = bx*cy - by*cx
    if (area <= .0001) return
    const inverse = 1/area
    const minX = Math.max(0, Math.floor(ax + Math.min(0,bx,cx)))
    const minY = Math.max(0, Math.floor(ay + Math.min(0,by,cy)))
    const maxX = Math.min(frame.width, Math.ceil(ax + Math.max(0,bx,cx)))
    const maxY = Math.min(frame.height, Math.ceil(ay + Math.max(0,by,cy)))
    if (minX >= maxX || minY >= maxY) return
    const id = vertices[a+7]
    const du = cy*inverse, dv = -by*inverse
    for (let y = minY; y < maxY; y++) {
      let u = ((minX+.5-ax)*cy - (y+.5-ay)*cx)*inverse
      let v = ((y+.5-ay)*bx - (minX+.5-ax)*by)*inverse
      for (let x = minX; x < maxX; x++, u+=du, v+=dv) {
        const w = 1-u-v
        if (u < -1e-8 || v < -1e-8 || w < -1e-8) continue
        const index = y*frame.width+x
        const z = w*screen[a+2]+u*screen[b+2]+v*screen[c+2]
        if (z < depth[index]) continue
        const x1 = w*screen[a+3]+u*screen[b+3]+v*screen[c+3]
        const y1 = w*screen[a+4]+u*screen[b+4]+v*screen[c+4]
        if (y1 >= bottom) continue
        let pigment = sample(base,x1,y1)
        if (f) {
          const x2 = w*screen[a+5]+u*screen[b+5]+v*screen[c+5]
          const y2 = w*screen[a+6]+u*screen[b+6]+v*screen[c+6]
          let right = sample(base,x2,y2)
          let weight = f
          if (((pigment|right)>>>24) && id !== 2 && id !== 4 && id !== 5) {
            const leftMask = (pigment>>>24)/255, rightMask = (right>>>24)/255
            const visibleA = (1-f)*(1-.995*leftMask)
            const visibleB = f*(1-.995*rightMask)
            weight = visibleB/(visibleA+visibleB)
            const shadow = .94*(leftMask-rightMask)
            if (shadow > 0) right = blend(0,right,1-(1-f)*shadow)
            else if (shadow < 0) pigment = blend(0,pigment,1+f*shadow)
          }
          pigment = blend(pigment,right,weight)
        }
        if (id === 5) pigment = blend(0,pigment,fringe)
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
    project(pose,x,y,scale)
    bottom = pose.a.tile[1]+SIDE
    const f = ramp(0,1,pose.f)
    const count = pose.fringe ? indices.length : indices.length-parts[0].count
    for (let i = 0; i < count; i += 3) {
      triangle(indices[i]*stride,indices[i+1]*stride,indices[i+2]*stride,f,pose.fringe)
    }
    ctx.putImageData(frame,0,0)
  }
}

// Both renderers project the crown and cornea onto the plane tangent
// to the eye. Filter the source textures at screen resolution, even
// after the portrait behind them is completely outside the frame.
function eyeDetail(canvas, refresh) {
  const ctx = canvas.getContext('2d')
  if (!ctx) return
  function detail(src, cx, cy, radius, inner, outer, cheekMask = false) {
    const image = new Image()
    const unit = radius/BooModel.iris
    const tile = document.createElement('canvas')
    image.onload = () => {
      tile.width = tile.height = 1254
      const brush = tile.getContext('2d')
      brush.drawImage(image,0,0)
      const pixels = brush.getImageData(0,0,1254,1254)
      for (let y = 0; y < 1254; y++) {
        const dy = (y+.5-cy)/unit
        for (let x = 0; x < 1254; x++) {
          const dx = (x+.5-cx)/unit
          const r = Math.sqrt(dx*dx+dy*dy)
          const cheek = cheekMask ? ramp(48,84,-dx)*ramp(-30,8,dy) : 0
          pixels.data[4*(1254*y+x)+3] = 255*(1-ramp(inner,outer,r))*(1-cheek)
        }
      }
      brush.putImageData(pixels,0,0)
      refresh()
    }
    image.src = src
    return {tile,draw:() => ctx.drawImage(tile,-cx/unit,-cy/unit,1254/unit,1254/unit)}
  }
  const crown = detail('images/boo-crown.webp',648,573,97,64,126,true)
  const eye = detail('images/boo-eye.webp',618,623,241,29,44)

  return (pose, w, h, x, y, scale) => {
    if (eye.tile.width !== 1254 || crown.tile.width !== 1254) return false
    if (canvas.width !== w) canvas.width = w
    if (canvas.height !== h) canvas.height = h
    const foreshortening = Math.cos(pose.yaw-BooModel.gaze)
    const radius = Math.hypot(Math.max(w-x,x),Math.max(h-y,y))/(scale*foreshortening)
    ctx.clearRect(0,0,w,h)
    ctx.save()
    ctx.translate(x,y)
    ctx.rotate(pose.tilt)
    ctx.scale(scale*foreshortening,scale)
    ctx.globalAlpha = pose.macroMix
    if (radius >= 29 || pose.macroMix < 1) crown.draw()
    eye.draw()
    ctx.restore()
    return pose.macroMix === 1 && radius < 48
  }
}
