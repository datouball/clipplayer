'use strict'
function linesFor(ctx, text, width) {
  const out = []
  for (const paragraph of text.split('\n')) {
    let line = ''
    for (const token of paragraph.match(/[a-zA-Z0-9'’_-]+|\s+|./gu) || []) {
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
            out.push(line)
            line = ''
          }
          line += ch
        }
      }
    }
    if (line.trim()) out.push(line.trim())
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
async function studio(id) {
  all = await invoke('list', { query: {} })
  if (!all.length) {
    noNotes($('#studio'))
    return
  }
  current = all.find((n) => n.id === id) || all[0]
  const n = current
  const o = (n.card_options = {
    show_frame: true,
    show_sentence_trans: true,
    show_vocab_notes: true,
    show_source: true,
    template: 'paper',
    aspect_ratio: '4:5',
    words: words(n)
      .slice(0, 3)
      .map((_, i) => i),
    ...n.card_options,
  })
  if (!ratios.some(([v]) => v === o.aspect_ratio)) o.aspect_ratio = '4:5'
  const check = (k, label) =>
    '<label class="row"><input type="checkbox" data-opt="' +
    k +
    '" ' +
    (o[k] ? 'checked' : '') +
    '>' +
    label +
    '</label>'
  $('#studio').innerHTML =
    '<section class="panel previewarea"><div class="row panehead"><h2>卡片预览</h2><small id="pixels" class="grow"></small><button id="copy" class="secondary">' +
    icon('copy') +
    '复制图片</button><button id="export" class="primary">' +
    icon('download') +
    '导出 PNG</button></div><div class="canvasbox"><canvas id="card"></canvas></div></section><section class="controls panel scroll pad stack">' +
    '<h2>卡片内容</h2><select id="quotes">' +
    options(
      all.map((x) => [
        x.id,
        x.quote || x.media_title + ' · ' + x.timestamp_display,
      ]),
      n.id,
    ) +
    '</select>' +
    '<label>原句<textarea id="sentence" rows="3" placeholder="输入要分享的一句台词"></textarea></label><button id="details" class="secondary">' +
    icon('square-pen') +
    '编辑翻译与词语</button>' +
    '<div class="row"><label class="grow">模板<select data-opt="template">' +
    options(templates, o.template) +
    '</select></label><label>画幅<select data-opt="aspect_ratio">' +
    options(ratios, o.aspect_ratio) +
    '</select></label></div>' +
    check('show_frame', '视频画面') +
    check('show_sentence_trans', '整句翻译') +
    check('show_vocab_notes', '重点词与短语') +
    '<div id="wordlist" class="stack">' +
    words(n)
      .map(
        (s, i) =>
          '<label class="row"><input type="checkbox" data-word="' +
          i +
          '" ' +
          (o.words.includes(i) ? 'checked' : '') +
          '>' +
          esc(s) +
          '</label>',
      )
      .join('') +
    '</div>' +
    check('show_source', '出处与时间') +
    '<input type="text" placeholder="自定义署名，默认显示影片名" id="watermark" value="' +
    esc(o.watermark) +
    '"><small>PNG 保存在笔记的 assets 目录。再次导出会更新同一张图片。</small></section>'
  const canvas = $('#card')
  let frame = null,
    valid = false
  function draw() {
    valid = paint(canvas, n, frame)
    $('#wordlist').hidden = !o.show_vocab_notes || !words(n).length
    $('#watermark').hidden = !o.show_source
    $('#pixels').textContent = canvas.width + ' × ' + canvas.height
  }
  function update() {
    draw()
    modify()
  }
  $('#sentence').value = n.quote
  $('#sentence').oninput = (e) => {
    n.quote = e.target.value
    n.verified = false
    update()
  }
  $('#watermark').oninput = (e) => {
    o.watermark = e.target.value
    update()
  }
  $('#quotes').onchange = async (e) => {
    if (await flush()) studio(e.target.value)
  }
  bind('#details', () => go('book', n.id))
  $$('[data-opt]').forEach(
    (el) =>
      (el.onchange = () => {
        o[el.dataset.opt] = el.type === 'checkbox' ? el.checked : el.value
        update()
      }),
  )
  $$('[data-word]').forEach(
    (el) =>
      (el.onchange = () => {
        const ids = $$('[data-word]:checked').map((e) => +e.dataset.word)
        if (ids.length > 3) {
          el.checked = false
          return toast('最多选 3 条词语解析')
        }
        o.words = ids
        update()
      }),
  )
  async function output(copy) {
    if (!valid) return toast('请检查原句是否为空或内容过长')
    if (o.show_frame && !frame)
      return toast('暂无截图，请先关闭视频画面选项或重新截帧')
    if (!(await flush())) return
    const png = canvas.toDataURL('image/png').split(',')[1]
    const result = await invoke('export', { id: n.id, png, copy })
    toast(copy ? result : '已导出到 ' + result, 5500)
  }
  bind('#export', () => output(false))
  bind('#copy', () => output(true))
  draw()
  const src = await invoke('asset', { kind: 'frame', id: n.id })
  if (src) {
    const img = new Image()
    img.src = src
    await img.decode()
    if (canvas.isConnected && n === current) {
      frame = img
      draw()
    }
  }
}
