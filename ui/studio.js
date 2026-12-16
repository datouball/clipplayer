'use strict'

function templateList(studio = false) {
  return [
    ...templates,
    ...(studio ? [['custom', '自定义布局']] : []),
    ...(cfg.templates || []).map((t) => [t.id, '我的 · ' + t.name]),
  ]
}

const cardChecks = {
  show_frame: '视频画面',
  show_sentence_trans: '整句翻译',
  show_vocab_notes: '重点词与短语',
  show_source: '出处与时间',
}
const cardSizes = [
  ['', '自定义尺寸'],
  ['1080x1080', '1:1 · 方形'],
  ['1080x1350', '4:5 · 竖版'],
  ['1080x1440', '3:4 · 竖版'],
  ['1080x1920', '9:16 · 竖屏'],
  ['1920x1080', '16:9 · 横屏'],
]
let studioRequest = 0
async function studio(id) {
  const request = ++studioRequest
  const notes = await invoke('list', { query: {} })
  if (request !== studioRequest || view !== 'studio') return
  all = notes
  if (!all.length) {
    current = null
    noNotes($('#studio'))
    return
  }
  const n = (current = all.find((note) => note.id === id) || all[0])
  const o = (n.card_options = {
    show_frame: true,
    show_sentence_trans: true,
    show_vocab_notes: true,
    show_source: true,
    template: 'paper',
    aspect_ratio: '4:5',
    ...n.card_options,
  })
  if (!ratios.some(([r]) => r === o.aspect_ratio)) o.aspect_ratio = '4:5'
  if (!Array.isArray(o.words))
    o.words = words(n)
      .slice(0, 3)
      .map((_, i) => i)
  if (o.template === 'custom') o.layout = customLayout(n, o.layout)
  else if (!templates.some(([t]) => t === o.template)) o.template = 'paper'
  const custom = () => o.template === 'custom'
  const savedPreset = () => cfg.templates.find((t) => t.id === o.templateId)
  const number = (k, title, min = 0, max = 4096) =>
    `<label>${title}<input type="number" data-dim="${k}" min="${min}" max="${max}" required></label>`
  $('#studio').innerHTML = `
    <section class="panel previewarea">
      <div class="row panehead"><h2>卡片预览</h2><small id="pixels" class="grow"></small>
        <button id="copy" class="secondary">${icon('copy')}复制图片</button>
        <button id="export" class="primary">${icon('download')}导出 PNG</button>
      </div>
      <div class="canvasbox" id="cardStage">
        <div id="artboard"><canvas id="card"></canvas><div id="layerBoxes" hidden></div></div>
      </div>
      <div class="row" id="studioTip"><small class="grow" id="layerStatus" role="status"></small>
        <button id="undoLayout" title="撤销上次布局修改" hidden>${icon('rotate-ccw')}撤销</button>
        <button id="toggleBoxes" hidden>隐藏选框</button>
      </div>
    </section>
    <section class="controls panel scroll pad stack">
      <div class="row"><h2 class="grow">卡片工作室</h2><button id="details" title="编辑翻译与词语">${icon('square-pen')}编辑笔记</button></div>
      <select id="quotes" aria-label="选择笔记">${options(
        all.map((x) => [
          x.id,
          x.quote || x.media_title + ' · ' + x.timestamp_display,
        ]),
        n.id,
      )}</select>
      <div class="row presetChoice">
        <label class="grow">模板<select data-opt="template"></select></label>
        <label id="aspectField">画幅<select data-opt="aspect_ratio">${options(ratios, o.aspect_ratio)}</select></label>
        <button id="saveTemplate" class="secondary" hidden>存为模板</button>
      </div>
      <button id="customize" class="current" title="从当前模板开始自定义布局">${icon('sliders-horizontal')}自定义布局</button>
      <div id="studioTabs" class="row" hidden>
        <button class="grow" data-studio="layout">布局与字体</button>
        <button class="grow" data-studio="content">卡片内容</button>
      </div>
      <div class="stack" id="layoutEditor" hidden>
        <div class="row"><h3>画幅</h3><small class="grow">像素</small>
          <select id="canvasSize" aria-label="常用画幅">${options(cardSizes, '')}</select></div>
        <div class="row dimensions">${number('width', '宽度', 240)}${number('height', '高度', 240)}
          <label>背景<input type="color" id="canvasColor"></label>
        </div>
        <div class="row layerPicker"><h3>图层</h3><select class="grow" id="activeLayer" aria-label="选择图层"></select>
          <button id="resetLayer" title="重置此图层" aria-label="重置此图层">${icon('rotate-ccw')}</button></div>
        <div class="geometry">${number('x', 'X')}${number('y', 'Y')}${number('w', '宽', 24)}${number('h', '高', 24)}</div>
        <label id="fitField">画面缩放<select id="imageFit"><option value="cover">裁切填满</option><option value="contain">显示完整画面</option></select></label>
        <div id="typeFields" class="stack">
          <label>字体<input type="text" list="cardFonts" id="layerFont" maxlength="100" spellcheck="false"></label><datalist id="cardFonts"></datalist>
          <div class="row typeStyles">${number('size', '字号', 8, 512)}<label>对齐<select id="layerAlign"><option value="left">左对齐</option><option value="center">居中</option><option value="right">右对齐</option></select></label>
            <button id="layerBold" class="secondary" title="粗体" aria-label="粗体">B</button>
            <label>字色<input type="color" id="layerColor"></label>
          </div>
        </div>
        <div class="row" id="managePreset" hidden><button id="replaceTemplate" class="secondary grow">更新模板</button><button id="removeTemplate">删除模板</button></div>
      </div>
      <div class="stack" id="studioContent">
        <label>原句<textarea id="sentence" rows="3" placeholder="输入要分享的一句台词"></textarea></label>
        ${Object.entries(cardChecks)
          .map(
            ([key, label]) =>
              `<label class="row"><input type="checkbox" data-opt="${key}">${label}</label>`,
          )
          .join('')}
        <div class="stack" id="wordlist">${words(n)
          .map(
            (word, i) =>
              `<label class="row"><input type="checkbox" data-word="${i}" ${o.words.includes(i) ? 'checked' : ''}>${esc(word)}</label>`,
          )
          .join('')}</div>
        <input type="text" placeholder="自定义署名，默认显示影片名" aria-label="自定义署名" id="watermark" value="${esc(o.watermark)}">
        <small>PNG 保存在笔记的 assets 目录。再次导出会更新同一张图片。</small>
      </div>
    </section>`
  const canvas = $('#card'),
    board = $('#artboard'),
    stage = $('#cardStage')
  const template = $('[data-opt=template]'),
    aspect = $('[data-opt=aspect_ratio]')
  const boxes = $('#layerBoxes'),
    layerSelect = $('#activeLayer')
  const dim = (key) => $('[data-dim="' + key + '"]')
  let active = 'quote',
    tab = 'layout',
    showBoxes = true,
    valid = false
  let frame = null,
    loading = !!n.frame_image,
    overflow = []
  const history = []
  function remember() {
    const last = JSON.stringify(o)
    if (history.at(-1) !== last) history.push(last)
    if (history.length > 40) history.shift()
  }
  function fitBoard() {
    const scale = Math.max(
      0.001,
      Math.min(
        (stage.clientWidth - 48) / canvas.width,
        (stage.clientHeight - 48) / canvas.height,
        1,
      ),
    )
    board.style.width = canvas.width * scale + 'px'
    board.style.height = canvas.height * scale + 'px'
  }
  function message() {
    const label = $('#layerStatus')
    label.classList.toggle(
      'warn',
      !valid || (o.show_frame && !frame && !loading),
    )
    label.textContent = !n.quote.trim()
      ? '请在「卡片内容」中填写原句'
      : overflow.length
        ? '超出选框：' +
          overflow.map((k) => cardLayers[k]).join('、') +
          '。请放大选框或减小字号。'
        : !valid
          ? '内容过长，请精简台词或关闭部分内容'
          : o.show_frame && !frame
            ? loading
              ? '正在读取截图…'
              : '暂无截图，请关闭视频画面或在笔记本重新截帧'
            : custom() && tab === 'layout'
              ? '拖动图层调整位置，拖动右下角调整大小。方向键微调。'
              : '切换模板或调整内容，编辑会自动保存'
  }
  function draw() {
    if (!board.isConnected || current !== n) return
    overflow = custom() ? paintCustom(canvas, n, frame) : []
    valid = custom()
      ? !overflow.length && !!n.quote.trim()
      : paint(canvas, n, frame)
    fitBoard()
    $('#pixels').textContent = canvas.width + ' × ' + canvas.height
    $('#wordlist').hidden = !o.show_vocab_notes || !words(n).length
    $('#watermark').hidden = !o.show_source
    $('#undoLayout').disabled = !history.length
    message()
  }
  function update() {
    draw()
    modify()
  }
  function placeBoxes() {
    const l = o.layout
    for (const box of boxes.children) {
      const key = box.dataset.layer,
        v = l.layers[key]
      box.hidden = !layerVisible(o, key)
      box.classList.toggle('active', key === active)
      box.classList.toggle('overflow', overflow.includes(key))
      box.classList.toggle(
        'emptyLayer',
        key !== 'frame' && !layerContent(n, key),
      )
      box.setAttribute('aria-pressed', String(key === active))
      box.style.left = (v.x / l.width) * 100 + '%'
      box.style.top = (v.y / l.height) * 100 + '%'
      box.style.width = (v.w / l.width) * 100 + '%'
      box.style.height = (v.h / l.height) * 100 + '%'
    }
  }
  function layerFields() {
    if (!custom()) return
    if (!layerVisible(o, active)) active = 'quote'
    layerSelect.value = active
    const l = o.layout,
      v = l.layers[active]
    for (const key of ['width', 'height']) dim(key).value = l[key]
    for (const [key, max] of Object.entries({
      x: l.width - v.w,
      y: l.height - v.h,
      w: l.width - v.x,
      h: l.height - v.y,
    })) {
      dim(key).max = max
      dim(key).value = v[key]
    }
    $('#fitField').hidden = active !== 'frame'
    $('#typeFields').hidden = active === 'frame'
    if (active === 'frame') $('#imageFit').value = v.fit
    else {
      dim('size').value = v.size
      $('#layerFont').value = v.font
      $('#layerColor').value = v.color
      $('#layerAlign').value = v.align
      $('#layerBold').setAttribute('aria-pressed', String(v.bold))
    }
    $('#canvasColor').value = l.background
    const size = l.width + 'x' + l.height
    $('#canvasSize').value = cardSizes.some(([s]) => s === size) ? size : ''
    placeBoxes()
  }
  function fields() {
    const edit = custom(),
      layoutTab = edit && tab === 'layout'
    const preset = edit && savedPreset()
    template.innerHTML = options(templateList(true), preset?.id || o.template)
    aspect.value = o.aspect_ratio
    for (const k in cardChecks) $('[data-opt=' + k + ']').checked = o[k]
    $('#managePreset').hidden = !preset
    $('#aspectField').hidden = $('#customize').hidden = edit
    $('#studioTabs').hidden = $('#saveTemplate').hidden = !edit
    $('#studioContent').hidden = layoutTab
    $('#layoutEditor').hidden =
      $('#undoLayout').hidden =
      $('#toggleBoxes').hidden =
        !layoutTab
    boxes.hidden = !layoutTab || !showBoxes
    $('#toggleBoxes').textContent = showBoxes ? '隐藏选框' : '显示选框'
    for (const b of $$('[data-studio]'))
      b.setAttribute('aria-pressed', String(b.dataset.studio === tab))
    layerSelect.innerHTML = options(
      Object.entries(cardLayers).filter(([k]) => layerVisible(o, k)),
      active,
    )
    layerFields()
    message()
  }
  function refresh() {
    update()
    fields()
  }
  function chooseTemplate(value, fromCurrent = false) {
    remember()
    const preset = cfg.templates.find((t) => t.id === value)
    if (preset || value === 'custom') {
      if (preset) {
        for (const k in cardChecks) o[k] = preset[k]
        o.layout = customLayout(n, preset.layout)
        o.templateId = preset.id
      } else {
        o.layout = customLayout(n, fromCurrent ? null : o.layout)
        delete o.templateId
      }
      o.template = 'custom'
      showBoxes = true
      tab = 'layout'
      active = 'quote'
    } else o.template = value
    refresh()
  }
  template.onchange = () => chooseTemplate(template.value)
  bind('#customize', () => chooseTemplate('custom', true))
  bind('#toggleBoxes', () => {
    showBoxes = !showBoxes
    fields()
  })
  bind('#undoLayout', () => {
    if (!history.length) return
    for (const key in o) delete o[key]
    Object.assign(o, JSON.parse(history.pop()))
    $('#watermark').value = o.watermark || ''
    for (const b of $$('[data-word]'))
      b.checked = o.words.includes(+b.dataset.word)
    refresh()
  })
  for (const b of $$('[data-studio]'))
    b.onclick = () => {
      tab = b.dataset.studio
      fields()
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
    if (await flush()) await studio(e.target.value)
  }
  bind('#details', () => openNote('book', n.id))
  aspect.onchange = () => {
    o.aspect_ratio = aspect.value
    update()
  }
  for (const b of $$('[data-opt][type=checkbox]'))
    b.onchange = () => {
      remember()
      o[b.dataset.opt] = b.checked
      refresh()
    }
  for (const b of $$('[data-word]'))
    b.onchange = () => {
      const ids = $$('[data-word]:checked').map((el) => +el.dataset.word)
      if (ids.length > 3) {
        b.checked = false
        return toast('最多选 3 条词语解析')
      }
      o.words = ids
      update()
    }

  function setCanvasSize(width, height) {
    const l = o.layout
    if (l.width === width && l.height === height) return
    remember()
    resizeLayout(l, width, height)
    refresh()
  }
  $('#canvasSize').onchange = (e) => {
    if (!e.target.value) return dim('width').focus()
    setCanvasSize(...e.target.value.split('x').map(Number))
  }
  for (const input of $$('[data-dim]'))
    input.onchange = () => {
      const key = input.dataset.dim
      if (!input.checkValidity()) {
        toast('请输入 ' + input.min + ' 至 ' + input.max + ' 之间的整数')
        return layerFields()
      }
      if (key === 'width' || key === 'height')
        return setCanvasSize(+dim('width').value, +dim('height').value)
      const l = o.layout,
        v = l.layers[active]
      remember()
      v[key] = +input.value
      fitLayer(v, l.width, l.height)
      refresh()
    }
  function setProperty(key, value) {
    remember()
    if (key === 'background') o.layout.background = value
    else o.layout.layers[active][key] = value
    refresh()
  }
  $('#layerFont').onchange = (e) =>
    setProperty('font', e.target.value.trim() || 'Segoe UI')
  $('#layerColor').onchange = (e) => setProperty('color', e.target.value)
  $('#canvasColor').onchange = (e) => setProperty('background', e.target.value)
  $('#layerAlign').onchange = (e) => setProperty('align', e.target.value)
  $('#imageFit').onchange = (e) => setProperty('fit', e.target.value)
  bind('#layerBold', () => setProperty('bold', !o.layout.layers[active].bold))
  bind('#resetLayer', () => {
    remember()
    const { width, height, base } = o.layout
    const original = customLayout(
      n,
      savedPreset()?.layout || { width, height, base },
    )
    resizeLayout(original, width, height)
    o.layout.layers[active] = original.layers[active]
    refresh()
  })
  layerSelect.onchange = () => {
    active = layerSelect.value
    showBoxes = true
    fields()
  }

  for (const [key, title] of Object.entries(cardLayers)) {
    const box = document.createElement('button')
    box.className = 'layerBox'
    box.dataset.layer = key
    box.setAttribute('aria-label', title)
    box.title = '拖动调整' + title + '的位置'
    box.innerHTML = '<i title="拖动调整大小"></i>'
    boxes.append(box)
    const select = () => {
      active = key
      layerFields()
    }
    box.onfocus = select
    box.onclick = select
    let drag
    box.onpointerdown = (e) => {
      if (e.button !== 0 || !e.isPrimary || drag) return
      box.setPointerCapture(e.pointerId)
      select()
      const rect = board.getBoundingClientRect()
      drag = {
        id: e.pointerId,
        startX: e.clientX,
        startY: e.clientY,
        sx: canvas.width / rect.width,
        sy: canvas.height / rect.height,
        resizing: e.target.tagName === 'I',
        original: { ...o.layout.layers[key] },
        moved: false,
      }
    }
    box.onpointermove = (e) => {
      if (drag?.id !== e.pointerId) return
      const dx = Math.round((e.clientX - drag.startX) * drag.sx)
      const dy = Math.round((e.clientY - drag.startY) * drag.sy)
      if (!drag.moved && !dx && !dy) return
      if (!drag.moved) remember()
      drag.moved = true
      const l = o.layout,
        v = l.layers[key],
        from = drag.original
      if (drag.resizing) {
        v.w = px(from.w + dx, 24, l.width - v.x)
        v.h = px(from.h + dy, 24, l.height - v.y)
      } else {
        v.x = px(from.x + dx, 0, l.width - v.w)
        v.y = px(from.y + dy, 0, l.height - v.h)
      }
      // Move just the DOM outline on every pointer sample. Limit expensive
      // high-resolution canvas paints to the display's frame rate.
      placeBoxes()
      if (!drag.frame)
        drag.frame = requestAnimationFrame(() => {
          if (!drag) return
          drag.frame = null
          if (board.isConnected && current === n) {
            draw()
            layerFields()
          }
        })
    }
    box.onlostpointercapture = (e) => {
      if (drag?.id !== e.pointerId) return
      const { moved, frame: pending } = drag
      drag = null
      cancelAnimationFrame(pending)
      if (moved && board.isConnected && current === n) refresh()
    }
    box.onkeydown = (e) => {
      const step = {
        ArrowLeft: [-1, 0],
        ArrowRight: [1, 0],
        ArrowUp: [0, -1],
        ArrowDown: [0, 1],
      }[e.key]
      if (!step) return
      e.preventDefault()
      if (!e.repeat) remember()
      const v = o.layout.layers[key],
        d = e.shiftKey ? 10 : 1
      v.x = px(v.x + step[0] * d, 0, o.layout.width - v.w)
      v.y = px(v.y + step[1] * d, 0, o.layout.height - v.h)
      refresh()
    }
  }
  function nameTemplate(previous) {
    const dialog = document.createElement('dialog')
    dialog.id = 'nameTemplate'
    dialog.innerHTML = `<form class="stack">
      <h2>${previous ? '更新模板' : '另存为模板'}</h2>
      <label>模板名称<input type="text" id="templateName" maxlength="40" required placeholder="例如，竖版双语台词"></label>
      <small>保存画幅、图层、字体和颜色。其它卡片的内容与排版保持不变。</small>
      <p role="alert" hidden></p>
      <div class="row right"><button type="button">取消</button><button class="primary" type="submit">保存模板</button></div></form>`
    document.body.append(dialog)
    const input = dialog.querySelector('input')
    input.value = previous?.name || ''
    dialog.onclose = () => dialog.remove()
    dialog.querySelector('button').onclick = () => dialog.close()
    dialog.querySelector('form').onsubmit = async (e) => {
      e.preventDefault()
      const button = dialog.querySelector('[type=submit]')
      if (button.disabled) return
      const template = {
        id: previous?.id || '',
        name: input.value.trim(),
        layout: o.layout,
      }
      for (const key in cardChecks) template[key] = o[key]
      button.disabled = true
      try {
        const result = await invoke('save_template', {
          root: cfg.root,
          template,
        })
        cfg.templates = [
          ...cfg.templates.filter((t) => t.id !== result.id),
          result,
        ]
        dialog.close()
        if (board.isConnected && current === n) {
          o.templateId = result.id
          refresh()
          toast('模板已保存，可在「设置 → 笔记与学习 → 默认卡片」中选用')
        }
      } catch (error) {
        const message = dialog.querySelector('[role=alert]')
        message.hidden = false
        message.textContent = String(error)
      } finally {
        button.disabled = false
      }
    }
    dialog.showModal()
    input.focus()
    input.select()
  }
  bind('#saveTemplate', () => nameTemplate())
  bind('#replaceTemplate', () => nameTemplate(savedPreset()))
  bind('#removeTemplate', async () => {
    const t = savedPreset()
    if (
      !t ||
      !confirm('删除模板「' + t.name + '」？现有卡片会保留已保存的排版。')
    )
      return
    await invoke('delete_template', { root: cfg.root, id: t.id })
    cfg.templates = cfg.templates.filter((p) => p.id !== t.id)
    delete o.templateId
    refresh()
    toast('模板已删除')
  })
  async function output(copy) {
    draw()
    if (!valid || (o.show_frame && !frame))
      return toast($('#layerStatus').textContent)
    if (!(await flush()) || current !== n || !canvas.isConnected) return
    const png = canvas.toDataURL('image/png').split(',')[1]
    const result = await invoke('export', { id: n.id, png, copy })
    toast(copy ? result : '已导出到 ' + result, 5500)
  }
  bind('#export', () => output(false))
  bind('#copy', () => output(true))
  $('#studio').oncontextmenu = (e) => {
    if (e.target.closest('textarea,input,select')) return
    e.preventDefault()
    const key = e.target.closest('[data-layer]')?.dataset.layer
    if (key) {
      active = key
      layerFields()
    }
    return contextMenu([
      choice('编辑原笔记', () => openNote('book', n.id)),
      choice('复制图片', () => output(true), valid),
      choice('导出 PNG', () => output(false), valid),
      null,
      ...(custom()
        ? [
            {
              text: '选择图层',
              items: Object.entries(cardLayers)
                .filter(([k]) => layerVisible(o, k))
                .map(([k, title]) =>
                  choice(
                    title,
                    () => {
                      active = k
                      tab = 'layout'
                      showBoxes = true
                      fields()
                    },
                    true,
                    k === active,
                  ),
                ),
            },
            choice('重置「' + cardLayers[active] + '」', () =>
              $('#resetLayer').click(),
            ),
            choice(
              '撤销布局修改',
              () => $('#undoLayout').click(),
              !!history.length,
            ),
            choice('存为模板…', () => nameTemplate()),
          ]
        : [choice('自定义布局', () => chooseTemplate('custom', true))]),
      choice('默认卡片设置…', () => openSettingsPage('cards')),
    ])
  }
  studio.observer?.disconnect()
  studio.observer = new ResizeObserver(fitBoard)
  studio.observer.observe(stage)
  draw()
  fields()
  invoke('font_names').then((names) => {
    if (board.isConnected)
      $('#cardFonts').innerHTML = names
        .map((name) => '<option value="' + esc(name) + '"></option>')
        .join('')
  })
  if (!loading) return
  try {
    const src = await invoke('asset', { kind: 'frame', id: n.id })
    if (src) {
      const img = new Image()
      img.src = src
      await img.decode()
      frame = img
    }
  } catch {
    // A text-only card remains available if the still is missing or damaged.
  } finally {
    loading = false
    draw()
  }
}
