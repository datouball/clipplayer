'use strict'
function linesFor(ctx, text, width) {
  const out = []
  for (const paragraph of text.split('\n')) {
    const begin = out.length
    let line = ''
    // Keep closing punctuation with the preceding word or Chinese character.
    for (const token of paragraph.match(
      /(?:[\p{Script=Latin}0-9'’_-]+|[^\s])[，。！？：；、）》】”’…,.!?:;)"\]]*|\s+/gu,
    ) || []) {
      if (ctx.measureText(line + token).width <= width) {
        line += token
        continue
      }
      if (line.trim()) out.push(line.trim())
      line = token.trimStart()
      if (ctx.measureText(line).width > width) {
        line = ''
        for (const ch of token) {
          if (ctx.measureText(line + ch).width > width) {
            if (line) out.push(line)
            line = ''
          }
          line += ch
        }
      }
    }
    if (line.trim()) out.push(line.trim())
    // Avoid leaving a single short word on the last line of a quotation.
    if (
      out.length - begin >= 2 &&
      ctx.measureText(out.at(-1)).width < width * 0.38
    ) {
      const i = out.length - 2
      for (;;) {
        const split = out[i].match(/^(.+\S)\s+(\S+)$/u)
        if (!split) break
        const prev = ctx.measureText(out[i]).width
        const tail = split[2] + ' ' + out[i + 1]
        if (ctx.measureText(tail).width >= Math.min(prev, width)) break
        out[i] = split[1]
        out[i + 1] = tail
      }
    }
  }
  return out
}
function paint(canvas, n, frame, flash = null) {
  const o = n.card_options
  const [a, b] = o.aspect_ratio.split(':').map(Number)
  const W = (canvas.width = a > b ? 2400 : 1800),
    H = (canvas.height = Math.round((W * b) / a))
  const ctx = canvas.getContext('2d'),
    cinema = o.template === 'cinema',
    journal = o.template === 'journal'
  const bg = cinema ? '#10141d' : journal ? '#dbe3d5' : '#faf7ef',
    fg = cinema ? '#fffaf1' : journal ? '#243b31' : '#272322'
  const sub = cinema ? '#c4c8da' : journal ? '#3c584c' : '#70685f',
    accent = cinema ? '#d2bdff' : journal ? '#576f51' : '#a75c43'
  const margin = Math.round(W * 0.068),
    max = W - 2 * margin,
    landscape = a > b
  ctx.fillStyle = bg
  ctx.fillRect(0, 0, W, H)
  const hasImage = o.show_frame && frame
  const frameTop = cinema ? 0 : margin * 0.76
  const left = cinema ? 0 : margin * 0.76
  const sw = W - left * 2
  const sh = hasImage
    ? Math.min(H * (landscape ? 0.47 : 0.46), (sw * 9) / 16)
    : 0
  if (hasImage) {
    const s = Math.max(sw / frame.width, sh / frame.height)
    const w = sw / s,
      h = sh / s
    ctx.drawImage(
      frame,
      (frame.width - w) / 2,
      (frame.height - h) / 2,
      w,
      h,
      left,
      frameTop,
      sw,
      sh,
    )
    if (cinema) {
      let g = ctx.createLinearGradient(0, sh * 0.62, 0, sh)
      g.addColorStop(0, '#10141d00')
      g.addColorStop(1, bg)
      ctx.fillStyle = g
      ctx.fillRect(0, sh * 0.62, W, sh * 0.38 + 1)
    }
  }
  const top = hasImage ? frameTop + sh + H * 0.032 : H * 0.075
  const bottom = H - (o.show_source ? H * 0.125 : H * 0.065)
  const cn = '"Microsoft YaHei UI","PingFang SC",sans-serif'
  const quoteFont = journal
    ? '"Segoe UI",' + cn
    : 'Georgia,"Times New Roman",' + cn
  const vocab = words(n)
    .filter((s, i) => o.words.includes(i))
    .slice(0, 3)
  const parts = flash
    ? [[flash.term.replace(/\s+/g, ' '), 'bold', quoteFont, 1, fg]]
    : [[n.quote.trim(), journal ? '600' : 'normal', quoteFont, 1, fg]]
  if (flash) {
    if (flash.meaning) parts.push([flash.meaning, '600', cn, 0.58, accent])
    parts.push([n.quote, 'normal', quoteFont, 0.67, fg, true])
  }
  if (o.show_sentence_trans && n.translation.trim())
    parts.push([n.translation, 'normal', cn, 0.55, sub])
  if (o.show_vocab_notes && vocab.length)
    parts.push([vocab.join('\n'), 'normal', cn, 0.44, sub])
  let chunks,
    required,
    size = W * (landscape ? 0.044 : 0.057)
  do {
    chunks = parts.map(([text, weight, family, ratio, color, example]) => {
      const font = weight + ' ' + size * ratio + 'px ' + family
      ctx.font = font
      return {
        font,
        color,
        example,
        lines: linesFor(ctx, text, max - 2),
        lh: size * ratio * 1.39,
      }
    })
    required =
      chunks.reduce((sum, c) => sum + c.lines.length * c.lh, 0) +
      (chunks.length - 1) * size * 0.52
    if (required <= bottom - top || size < 22) break
    size *= 0.95
  } while (true)
  ctx.textBaseline = 'middle'
  let y = top + (bottom - top - required) / 2
  if (required > bottom - top) {
    ctx.fillStyle = fg
    ctx.font = '46px ' + cn
    ctx.fillText(
      '内容过长，请精简台词或关闭部分内容',
      margin,
      (top + bottom) / 2,
    )
    return false
  }
  if (!flash && !hasImage && y > H * 0.15) {
    ctx.fillStyle = accent
    ctx.font = 'bold ' + W * 0.135 + 'px Georgia'
    ctx.fillText('“', margin - 5, y - W * 0.025)
  }
  for (const chunk of chunks) {
    ctx.font = chunk.font
    ctx.fillStyle = chunk.color
    let cursor = 0
    for (const line of chunk.lines) {
      if (chunk.example) {
        const offset = n.quote.indexOf(line, cursor)
        cursor = offset + line.length
        const start = Math.max(0, flash.before.length - offset)
        const end = Math.min(
          line.length,
          flash.before.length + flash.term.length - offset,
        )
        if (start < end) {
          const x = ctx.measureText(line.slice(0, start)).width
          const width = ctx.measureText(line.slice(0, end)).width - x
          ctx.fillStyle = accent
          ctx.fillRect(margin + x, y + chunk.lh * 0.9, width, chunk.lh * 0.04)
          ctx.fillStyle = chunk.color
        }
      }
      ctx.fillText(line, margin, y + chunk.lh * 0.5, max)
      y += chunk.lh
    }
    y += size * 0.52
  }
  if (o.show_source) {
    const size = W * 0.019
    ctx.fillStyle = accent
    ctx.fillRect(margin, H * 0.905, Math.min(126, W * 0.065), 4)
    ctx.font = '600 ' + size + 'px ' + cn
    ctx.fillText(o.watermark || n.media_title, margin, H * 0.945, max - W * 0.2)
    ctx.fillStyle = sub
    ctx.textAlign = 'right'
    ctx.font = size + 'px Consolas,monospace'
    ctx.fillText(n.timestamp_display, W - margin, H * 0.945)
  }
  return !!n.quote.trim()
}
function words(n) {
  return n.vocab
    .split('\n')
    .map((s) =>
      s
        .replace(/^\s*[-*]\s+/, '')
        .replaceAll('**', '')
        .trim(),
    )
    .filter(Boolean)
}

const cardLayers = {
  frame: '视频画面',
  quote: '原句',
  translation: '整句翻译',
  vocab: '重点词与短语',
  source: '出处或署名',
  time: '时间',
}
const layerOptions = {
  frame: 'show_frame',
  translation: 'show_sentence_trans',
  vocab: 'show_vocab_notes',
  source: 'show_source',
  time: 'show_source',
}
const px = (n, low, high) => Math.max(low, Math.min(high, Math.round(n)))
const layerVisible = (o, key) => key === 'quote' || !!o[layerOptions[key]]
function layerContent(n, key) {
  const o = n.card_options
  switch (key) {
    case 'quote':
      return n.quote.trim()
    case 'translation':
      return n.translation.trim()
    case 'vocab':
      return words(n)
        .filter((_, i) => o.words.includes(i))
        .slice(0, 3)
        .join('\n')
    case 'source':
      return o.watermark || n.media_title
    case 'time':
      return n.timestamp_display
    default:
      return ''
  }
}

function fitLayer(layer, width, height) {
  layer.x = px(layer.x, 0, width - 24)
  layer.y = px(layer.y, 0, height - 24)
  layer.w = px(layer.w, 24, width - layer.x)
  layer.h = px(layer.h, 24, height - layer.y)
}
function customLayout(n, saved) {
  const o = n.card_options
  const ratio = ratios.find(([value]) => value === o.aspect_ratio)?.[0] || '4:5'
  const [a, b] = ratio.split(':').map(Number)
  const number = (value, base) => (Number.isFinite(value) ? value : base)
  const color = (value, base) =>
    typeof value === 'string' && /^#[\da-f]{6}$/i.test(value) ? value : base
  const width = px(number(saved?.width, a > b ? 2400 : 1800), 240, 4096)
  const height = px(number(saved?.height, (width * b) / a), 240, 4096)
  // The note switches to template="custom" after the first edit. Keep its
  // starting style so a later layer reset uses the same colors and fonts.
  const base =
    templates.find(([id]) => id === saved?.base)?.[0] ||
    (saved?.background === '#10141d' ? 'cinema' : '') ||
    (saved?.background === '#dbe3d5' ? 'journal' : '') ||
    templates.find(([id]) => id === o.template)?.[0] ||
    'paper'
  const cinema = base === 'cinema',
    journal = base === 'journal'
  const bg = cinema ? '#10141d' : journal ? '#dbe3d5' : '#faf7ef'
  const fg = cinema ? '#fffaf1' : journal ? '#243b31' : '#272322'
  const sub = cinema ? '#c4c8da' : journal ? '#3c584c' : '#70685f'
  const accent = cinema ? '#b2d9ff' : journal ? '#576f51' : '#a75c43'
  const cn = 'Microsoft YaHei UI'
  const space = Math.min(width, height * 1.14)
  const layers = {}
  function layer(
    key,
    x,
    y,
    w,
    h,
    size,
    ink,
    face = cn,
    bold = false,
    align = 'left',
  ) {
    const value = saved?.layers?.[key] || {}
    const data = {
      x: number(value.x, width * x),
      y: number(value.y, height * y),
      w: number(value.w, width * w),
      h: number(value.h, height * h),
    }
    fitLayer(data, width, height)
    if (key === 'frame')
      data.fit = value.fit === 'contain' ? 'contain' : 'cover'
    else {
      data.size = px(number(value.size, space * size), 8, 512)
      data.font =
        typeof value.font === 'string' && value.font.trim()
          ? value.font.trim().slice(0, 100)
          : face
      data.bold = typeof value.bold === 'boolean' ? value.bold : bold
      data.align = ['left', 'center', 'right'].includes(value.align)
        ? value.align
        : align
      data.color = color(value.color, ink)
    }
    layers[key] = data
  }
  const inset = cinema ? 0 : 0.045
  const photoHeight = Math.min(
    0.435,
    (width * (1 - 2 * inset) * 0.5625) / height,
  )
  layer('frame', inset, inset, 1 - 2 * inset, photoHeight)
  const top = o.show_frame ? inset + photoHeight + 0.015 : 0.1
  const span = 0.88 - top
  layer(
    'quote',
    0.068,
    top,
    0.864,
    span * 0.45,
    0.055,
    fg,
    journal ? 'Segoe UI' : 'Georgia',
    journal,
  )
  layer('translation', 0.068, top + span * 0.46, 0.864, span * 0.22, 0.031, sub)
  layer('vocab', 0.068, top + span * 0.7, 0.864, span * 0.29, 0.024, sub)
  layer('source', 0.068, 0.9, 0.64, 0.065, 0.02, accent, cn, true)
  layer('time', 0.72, 0.9, 0.212, 0.065, 0.02, sub, 'Consolas', false, 'right')
  return {
    version: 1,
    base,
    width,
    height,
    background: color(saved?.background, bg),
    layers,
  }
}

function resizeLayout(layout, width, height) {
  if (layout.width === width && layout.height === height) return
  const sx = width / layout.width,
    sy = height / layout.height
  const scale =
    Math.min(width, height * 1.14) /
    Math.min(layout.width, layout.height * 1.14)
  for (const layer of Object.values(layout.layers)) {
    layer.x *= sx
    layer.w *= sx
    layer.y *= sy
    layer.h *= sy
    if (layer.size) layer.size = px(layer.size * scale, 8, 512)
    fitLayer(layer, width, height)
  }
  layout.width = width
  layout.height = height
}

// Only the canvas is exported. Selection frames, handles and alignment hints
// are DOM elements in the studio, never part of the saved image.
function paintCustom(canvas, n, frame) {
  const o = n.card_options
  const { width, height, background, layers } = o.layout
  if (canvas.width !== width) canvas.width = width
  if (canvas.height !== height) canvas.height = height
  const ctx = canvas.getContext('2d')
  ctx.fillStyle = background
  ctx.fillRect(0, 0, width, height)
  const overflow = []
  for (const key of Object.keys(cardLayers)) {
    if (!layerVisible(o, key)) continue
    const layer = layers[key]
    const { x, y, w, h } = layer
    ctx.save()
    ctx.beginPath()
    ctx.rect(x, y, w, h)
    ctx.clip()
    if (key === 'frame') {
      if (frame) {
        const scale = (layer.fit === 'contain' ? Math.min : Math.max)(
          w / frame.width,
          h / frame.height,
        )
        const dw = frame.width * scale,
          dh = frame.height * scale
        ctx.drawImage(frame, x + (w - dw) / 2, y + (h - dh) / 2, dw, dh)
      }
    } else {
      const text = layerContent(n, key)
      const family = JSON.stringify(layer.font)
      ctx.font =
        (layer.bold ? '700 ' : '400 ') +
        layer.size +
        'px ' +
        family +
        ',"Microsoft YaHei UI","PingFang SC",sans-serif'
      ctx.textAlign = layer.align
      ctx.textBaseline = 'middle'
      ctx.fillStyle = layer.color
      const lines = linesFor(ctx, text, w - 2)
      const lineHeight = layer.size * 1.3
      if (
        lines.length * lineHeight > h ||
        lines.some((s) => ctx.measureText(s).width > w)
      )
        overflow.push(key)
      const left =
        x +
        (layer.align === 'right' ? w - 1 : layer.align === 'center' ? w / 2 : 1)
      let top =
        y + Math.max(0, (h - lines.length * lineHeight) / 2) + lineHeight / 2
      for (const line of lines) {
        ctx.fillText(line, left, top)
        top += lineHeight
      }
    }
    ctx.restore()
  }
  return overflow
}
