let saving = null,
  queryToken = 0,
  roi = [0, 0.75, 1, 0.25]
function modify() {
  dirty = true
  clearTimeout(timer)
  timer = setTimeout(() => flush(), 550)
}
async function flush(manual = false) {
  clearTimeout(timer)
  if (saving && !(await saving)) return false
  if (!dirty || !current) {
    if (manual) toast('笔记已保存')
    return true
  }
  const original = current,
    before = structuredClone(current)
  dirty = false
  saving = invoke('save', { note: before })
    .then((n) => {
      original.rev = n.rev
      const idx = all.findIndex((a) => a.id === n.id)
      if (idx >= 0) all[idx] = original
      if (manual) toast('笔记已保存')
      if (view === 'book') search()
      return true
    })
    .catch((e) => {
      dirty = true
      showConflict(e)
      return false
    })
    .finally(() => (saving = null))
  return saving
}
function showConflict(message) {
  if ($('#conflict')) return
  const dialog = document.createElement('dialog')
  dialog.id = 'conflict'
  dialog.innerHTML =
    '<div class="stack"><h2>暂时无法保存</h2><p></p><small>保留编辑后可手动复制内容。重新加载将放弃本次未保存的修改。</small><div class="row right"><button id="reloadNote">从文件重新加载</button><button id="keepNote" class="primary">保留编辑</button></div></div>'
  dialog.querySelector('p').textContent = String(message)
  document.body.append(dialog)
  dialog.onclose = () => dialog.remove()
  bind('#keepNote', () => dialog.close())
  bind('#reloadNote', async () => {
    await invoke('rebuild')
    dirty = false
    dialog.close()
    await go(view, current.id)
  })
  dialog.showModal()
}
async function changed(n) {
  if (view === 'player') return refreshRail()
  if (current?.id !== n.id) return
  if (saving) await saving
  if (dirty) {
    current.rev = n.rev
    current.audio_clip = n.audio_clip
    current.context_clip = n.context_clip
    current.audio_start_ms = n.audio_start_ms
    current.audio_end_ms = n.audio_end_ms
    if (!current.quote && n.quote) {
      current.quote = n.quote
      current.source_method = n.source_method
      if ($('#quote')) $('#quote').value = n.quote
    }
    return
  }
  current = n
  if (view === 'book') {
    await displayNote()
    search()
  }
  if (view === 'studio') await studio(n.id)
}
function noNotes(el) {
  el.innerHTML =
    '<div class="panel grow"><div class="empty"><div class="paper"></div><h3>还没有笔记</h3><p>打开视频后按 ' +
    esc(cfg.config.keys.mark) +
    ' 保存第一句台词</p><button class="primary">' +
    icon('monitor-play') +
    '去播放器</button></div></div>'
  el.querySelector('button').onclick = () => go('player')
  if (el.id === 'book') {
    const b = document.createElement('button')
    b.id = 'openTrash'
    b.textContent = '查看回收站'
    b.onclick = showTrash
    el.querySelector('.empty').append(b)
    const health = document.createElement('button')
    health.textContent = '检查资源与重新关联'
    health.onclick = () => libraryHealth()
    el.querySelector('.empty').append(health)
  }
}
async function search() {
  const id = ++queryToken
  const data = await invoke('list', { query: filter })
  if (id === queryToken && $('#results')) renderList($('#results'), data, true)
  return data
}
async function loadBook(id) {
  all = await invoke('list', { query: {} })
  if (!all.length) {
    current = null
    noNotes($('#book'))
    return
  }
  current = all.find((n) => n.id === id) || all[0]
  const shows = [
    ...new Map(all.map((n) => [n.media_path, n.media_title])).entries(),
  ]
  const tags = [...new Set(all.flatMap((n) => n.tags))].map((t) => [t, t])
  const scroll = $('#results')?.scrollTop || 0
  $('#book').innerHTML =
    '<div class="panel index"><div class="filters"><div class="row"><h2 class="grow">全部笔记　<small>' +
    all.length +
    '</small></h2><button title="回收站" aria-label="回收站" id="openTrash">' +
    icon('rotate-ccw') +
    '</button><button title="从 Markdown 重建索引" id="rebuild">' +
    icon('refresh-cw') +
    '</button></div><input type="search" class="field" id="q" placeholder="搜索台词、译文或笔记" value="' +
    esc(filter.text) +
    '"><select id="show">' +
    options([['', '全部影片'], ...shows], filter.path) +
    '</select><div class="row"><select id="filter">' +
    options(
      [
        ['', '所有状态'],
        ['favorite', '已收藏'],
        ['todo', '待校对'],
        ['done', '已校对'],
      ],
      filter.filter,
    ) +
    '</select><select id="tag">' +
    options([['', '全部标签'], ...tags], filter.tag) +
    '</select></div></div><div class="notes" id="results"></div></div><div id="editor" class="panel"></div>'
  bind('#rebuild', reindex)
  $('#rebuild').insertAdjacentHTML(
    'beforebegin',
    '<button id="health" title="检查资源与重新关联" aria-label="检查资源与重新关联">' +
      icon('file-video') +
      '</button>',
  )
  bind('#health', () => libraryHealth())
  bind('#openTrash', showTrash)
  for (const [selector, key] of [
    ['#q', 'text'],
    ['#filter', 'filter'],
    ['#tag', 'tag'],
    ['#show', 'path'],
  ]) {
    $(selector).oninput = async (e) => {
      filter[key] = e.target.value
      const found = await search()
      if (
        found.length &&
        !found.some((x) => x.id === current.id) &&
        !busy &&
        (await flush())
      ) {
        current = found[0]
        await displayNote()
        search()
      }
    }
  }
  await search()
  $('#results').scrollTop = scroll
  await displayNote()
}
async function reindex() {
  if (!(await flush())) return
  const skipped = await invoke('rebuild')
  toast(
    skipped
      ? '已重建索引，跳过 ' + skipped + ' 个文件'
      : '已从 Markdown 重建索引',
  )
  if (view === 'book') await loadBook(current?.id)
}
async function preview(n) {
  const src = await invoke('asset', { kind: 'frame', id: n.id })
  if (current !== n || !$('#preview')) return
  const el = $('#preview')
  if (!src) {
    el.innerHTML = '<div class="empty">暂无画面，可尝试重新截帧</div>'
    return
  }
  const img = new Image()
  img.src = src
  await img.decode()
  el.innerHTML = '<img alt="笔记截图"><canvas hidden></canvas>'
  el.querySelector('img').src = src
  const canvas = el.querySelector('canvas')
  canvas.width = img.width
  canvas.height = img.height
  const ctx = canvas.getContext('2d')
  function draw() {
    const [x, y, w, h] = roi
    ctx.drawImage(img, 0, 0)
    ctx.fillStyle = '#06091188'
    ctx.fillRect(0, 0, img.width, img.height)
    ctx.save()
    ctx.beginPath()
    ctx.rect(x * img.width, y * img.height, w * img.width, h * img.height)
    ctx.clip()
    ctx.drawImage(img, 0, 0)
    ctx.restore()
    ctx.lineWidth = img.width / 140
    ctx.strokeStyle = getComputedStyle(document.body).getPropertyValue(
      '--accent',
    )
    ctx.strokeRect(x * img.width, y * img.height, w * img.width, h * img.height)
  }
  const point = (e) =>
    [e.offsetX / canvas.clientWidth, e.offsetY / canvas.clientHeight].map((x) =>
      Math.max(0, Math.min(1, x)),
    )
  let from = null
  canvas.onpointerdown = (e) => {
    canvas.setPointerCapture(e.pointerId)
    from = point(e)
  }
  canvas.onpointermove = (e) => {
    if (!from) return
    const [x, y] = point(e)
    roi = [
      Math.min(x, from[0]),
      Math.min(y, from[1]),
      Math.abs(x - from[0]),
      Math.abs(y - from[1]),
    ]
    draw()
  }
  canvas.onpointerup = canvas.onpointercancel = () => {
    from = null
  }
  bind('#region', () => {
    canvas.hidden = !canvas.hidden
    el.querySelector('img').hidden = !canvas.hidden
    draw()
    if (!canvas.hidden) toast('拖动框选字幕，再点击「识别字幕」')
  })
}
async function displayNote() {
  const n = current,
    m = $('#editor')
  const method = {
    soft_sub: '软字幕',
    asr: '语音识别',
    ocr: '画面识别',
    manual: '手动录入',
  }
  roi = [0, 0.75, 1, 0.25]
  m.innerHTML =
    '<div class="row panehead"><h2 class="grow" title="' +
    esc(n.media_title) +
    '">' +
    esc(n.media_title) +
    '</h2><button id="jump">' +
    icon('circle-play') +
    esc(n.timestamp_display) +
    '</button><button id="fav" title="收藏">' +
    icon('star') +
    '</button><button class="secondary" id="save">保存</button><button id="make" class="primary">' +
    icon('layers') +
    '制作卡片</button></div>' +
    '<div class="editbody scroll"><div><div class="stack"><div class="preview" id="preview"></div><div class="row" id="framebar"><button data-step="-500">−0.5s</button><button data-step="-1" title="上一帧">' +
    icon('step-back') +
    '</button><button data-step="0" title="重抓原始帧" id="frameTime"></button><button data-step="1" title="下一帧">' +
    icon('step-forward') +
    '</button><button data-step="500">+0.5s</button></div>' +
    '<div class="line"><button class="secondary" id="region">' +
    icon('scan-text') +
    '框选区域</button><button class="secondary" data-process="ocr">识别字幕</button><button class="secondary" data-process="asr">' +
    icon('mic') +
    '语音转写</button></div>' +
    '<audio controls id="listen" hidden></audio><label>标签<input type="text" id="tags" placeholder="口语，旅行" value="' +
    esc(n.tags.join('，')) +
    '"></label><label>个人笔记<textarea id="personal" rows="4" placeholder="语境、发音或自己的例句"></textarea></label></div></div>' +
    '<div class="stack"><div class="row"><h3>原句</h3><span class="pill">' +
    esc(method[n.source_method] || '手动录入') +
    '</span><span class="grow"></span><label class="row"><input type="checkbox" id="verified" ' +
    (n.verified ? 'checked' : '') +
    '>已校对</label><button id="pickTerm" class="current" title="在原句里选中单词或短语，或点击后再选词">选词制卡</button></div><textarea id="quote" rows="3" placeholder="输入或校对台词"></textarea>' +
    '<div class="line" id="savedTerms" hidden></div>' +
    '<div class="line"><button class="secondary" data-process="prev">合并上句</button><button class="secondary" data-process="next">合并下句</button><button data-process="ai" class="current">' +
    icon('sparkles') +
    '翻译与解析</button></div>' +
    '<label>整句翻译<textarea id="translation" rows="3" placeholder="添加中文意译"></textarea></label><label>重点词与短语<textarea id="vocab" rows="5" placeholder="每行一条，例如 just in time：正好赶上"></textarea></label><section id="shareEditor" class="stack"><div class="row"><h3 class="grow">共看笔记</h3><button id="shareOne" class="secondary"></button></div><textarea id="shared_comment" rows="3" placeholder="写下想和对方讨论的内容"></textarea><small id="shareHint"></small></section></div></div>'
  renderSharing()
  initNoteTools(n)
  $('#fav').insertAdjacentHTML(
    'beforebegin',
    '<button id="noteLocation" title="更改保存位置" aria-label="更改保存位置">' +
      icon('folder') +
      '</button>',
  )
  bind('#noteLocation', async () => {
    if (await flush()) await moveNoteDialog(n)
  })
  function fav() {
    $('#fav').classList.toggle('chosen', n.favorite)
    $('#fav svg').style.fill = n.favorite ? 'currentColor' : 'none'
  }
  fav()
  bind('#fav', () => {
    n.favorite = !n.favorite
    fav()
    modify()
  })
  bind('#save', () => flush(true))
  bind('#make', () => go('studio', n.id))
  bind('#pickTerm', () => pickTerm(n))
  renderTerms(n)
  bind('#jump', () => jumpToNote(n))
  $('#verified').onchange = (e) => {
    n.verified = e.target.checked
    modify()
  }
  $('#tags').oninput = (e) => {
    n.tags = [
      ...new Set(
        e.target.value
          .split(/[，,;]/)
          .map((s) => s.trim())
          .filter(Boolean),
      ),
    ]
    modify()
  }
  for (const k of [
    'personal',
    'quote',
    'translation',
    'vocab',
    'shared_comment',
  ]) {
    $('#' + k).value = n[k] || ''
    $('#' + k).oninput = (e) => {
      n[k] = e.target.value
      if (k === 'quote') {
        $('#verified').checked = n.verified = false
      }
      modify()
    }
  }
  function frameTime() {
    $('#frameTime').textContent =
      (((n.frame_ms ?? n.timestamp_ms) - n.timestamp_ms) / 1000).toFixed(3) +
      ' s'
  }
  frameTime()
  $$('[data-step]').forEach(
    (b) =>
      (b.onclick = async () => {
        let step = +b.dataset.step
        if (Math.abs(step) === 1)
          step = Math.round((step * 1000) / (n.fps || 24))
        const ms =
          step === 0
            ? n.timestamp_ms
            : Math.max(0, (n.frame_ms ?? n.timestamp_ms) + step)
        await doProcess('frame', ms)
        if (current === n) {
          frameTime()
          await preview(n)
        }
      }),
  )
  $$('[data-process]').forEach(
    (b) =>
      (b.onclick = () =>
        doProcess(
          b.dataset.process,
          b.dataset.process === 'ai' ? n.quote : roi,
        )),
  )
  if (n.audio_clip)
    invoke('asset', { kind: 'audio', id: n.id }).then((src) => {
      if (src && $('#listen') && n === current) {
        $('#listen').src = src
        $('#listen').hidden = false
      }
    })
  await preview(n)
}
async function doProcess(op, input) {
  if (busy || !(await flush())) return
  if (op === 'ai') {
    if (!current.quote.trim()) {
      $('#quote').focus()
      return toast('请先输入原句，或使用本地语音识别')
    }
    if (!cfg.config.ai_model.trim() || !cfg.config.ai_url.trim()) {
      $('#aiHelp').hidden = false
      $('#aiHelp').scrollIntoView({ block: 'nearest' })
      return
    }
  }
  busy = true
  const n = current,
    quote = n.quote
  const old = [n.translation, n.vocab]
  try {
    toast('正在处理…', 90000)
    const result = await invoke('process', { id: n.id, op, input })
    if (current !== n || view !== 'book') {
      toast('已切换笔记')
      return
    }
    if (op === 'frame') {
      n.rev = result.rev
      n.frame_ms = result.frame_ms
      $('#toast').hidden = true
      search()
      return
    }
    if (n.quote !== quote || old[0] !== n.translation || old[1] !== n.vocab)
      return toast('编辑内容已变化，已保留手动修改')
    if (op === 'ai') {
      ;[n.translation, n.vocab] = result
      $('#translation').value = n.translation
      $('#vocab').value = n.vocab
    } else {
      if (op === 'prev' || op === 'next') {
        const merge = (base, extra) =>
          (op === 'prev' ? [extra, base] : [base, extra])
            .filter(Boolean)
            .join(' ')
        n.quote = merge(quote, result.en || result.zh)
        if (result.en && result.zh) {
          n.translation = merge(n.translation, result.zh)
          $('#translation').value = n.translation
        }
      } else n.quote = result
      if (['ocr', 'asr'].includes(op)) n.source_method = op
      n.verified = false
      $('#verified').checked = false
      $('#quote').value = n.quote
    }
    modify()
    if (!(await flush())) return
    if (op === 'ocr' || op === 'asr') await displayNote()
    toast('已更新，请核对内容')
  } finally {
    busy = false
  }
}
init()
