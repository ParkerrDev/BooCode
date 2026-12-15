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
      const magnify = scale * BooModel.distance / (BooModel.distance-z)
      screen[i] = x + magnify*(px*m[0]+py*m[3]+pz*m[6]-pose.focus[0])
      screen[i+1] = y + magnify*(px*m[1]+py*m[4]+pz*m[7]-pose.focus[1])
      screen[i+2] = z
      const nx = vertices[i+3], ny = vertices[i+4], nz = vertices[i+5]
      const light = -.53*(nx*m[0]+ny*m[3]+nz*m[6]) - .73*(nx*m[1]+ny*m[4]+nz*m[7])
        + .53*(nx*m[2]+ny*m[5]+nz*m[8])
      screen[i+3] = (.94+.116*Math.max(0,light))*vertices[i+12]
      screen[i+4] = 1-ramp(490,626,vertices[i+1])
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
  function triangle(a, b, c, blink, macroMix) {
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
        let pigment = sample(base,tx,ty)
        const weight = w*vertices[a+15]+u*vertices[b+15]+v*vertices[c+15]
        if (weight > 0) {
          const sx = w*vertices[a+13]+u*vertices[b+13]+v*vertices[c+13]
          const sy = w*vertices[a+14]+u*vertices[b+14]+v*vertices[c+14]
          pigment = blend(pigment,sample(base,sx,sy),weight)
        }
        let alpha = 1
        if (id >= 6) {
          const sx = Math.min(side-1,(.5+.5*dx)*side|0)
          const sy = Math.min(side-1,dy*side|0)
          const i = 4*(sy*side+sx)
          alpha = pixels[i+1]/255
          if (alpha < .08) continue
          lit *= (.78+.29*pixels[i]/255)*(.93+.07*pixels[i+2]/255)
        } else if (id === 1 || id === 3) {
          const r = Math.sqrt(dx*dx+dy*dy)
          if (crown && macroMix && (r < 139 || dx < -48 && dy < 21)) {
            const k = 97/BooModel.iris
            const brow = ramp(48,107,-dx)
            const cx = 648+dx*k+334*brow*brow*ramp(71,210,-dx)
            const cy = 573+dy*k-160*brow*ramp(-72,22,dy)
            const mask = Math.max(1-ramp(80,139,r),.76*brow*(1-ramp(-3,21,dy)))
            const cover = mask*(1-ramp(50,79,-dx)*ramp(2,26,dy))
            const feather = sample(crown,Math.min(1249,Math.max(3,cx)),Math.min(1249,Math.max(3,cy)))
            pigment = blend(pigment,feather,cover*macroMix)
          }
          if (id === 3) {
            const gap = 26*(1-blink) - Math.abs(dy+(3.5-.009*dx*dx)*blink)
            const shut = blink && gap < 0 && r < 23
            const k = 241/BooModel.iris
            if (eye && shut) pigment = sample(eye,618+dx*k,623+27*k)
            else if (eye && macroMix && r < 44) {
              const iris = sample(eye,618+dx*k,623+dy*k)
              pigment = blend(pigment,iris,(1-ramp(29,44,r))*macroMix)
            }
            lit = 1
          } else {
            const edge = (1-ramp(-135,-73,dx))*ramp(1,33,dy)
            lit *= 1-.54*edge*(1-ramp(133,171,dy))
          }
        } else if (id === 2) {
          lit *= 1-.10*ramp(.39,1.24,Math.abs(dx))
          lit *= (.61+.35*ramp(178,201,dy))*(1-.45*ramp(1.3,2.1,Math.abs(dx)))
        }
        depth[index] = z
        const i = index*4
        const red = pigment & 255, green = (pigment>>>8)&255, blue = (pigment>>>16)&255
        if (id === 1 || id >= 6) alpha *= ramp(.025,.105,Math.max(red,green,blue)/255)
        alpha *= w*screen[a+4]+u*screen[b+4]+v*screen[c+4]
        // ImageData stores straight alpha. Keep the canopy visible through the tips.
        const under = out[i+3]/255 * (1-alpha)
        const coverage = alpha + under
        if (!coverage) continue
        out[i] = (red*lit*alpha + out[i]*under)/coverage
        out[i+1] = (green*lit*alpha + out[i+1]*under)/coverage
        out[i+2] = (blue*lit*alpha + out[i+2]*under)/coverage
        out[i+3] = 255*coverage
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
      triangle(indices[i]*stride,indices[i+1]*stride,indices[i+2]*stride,blink,pose.macroMix)
    }
    ctx.putImageData(frame,0,0)
  }
}
