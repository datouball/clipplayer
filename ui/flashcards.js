'use strict'

const termKey = (s) =>
  s.trim().replace(/\s+/g, ' ').replaceAll('’', "'").toLowerCase()
const exampleOf = (c) => c.before + c.term + c.after
function splitQuote(text, start, end) {
  const selected = text.slice(start, end)
  const term = selected.trim()
  if (!term) return null
  start += selected.indexOf(term)
  return {
    before: text.slice(0, start),
    term,
    after: text.slice(start + term.length),
  }
}

// Follow corrections when the selected occurrence can still be identified.
// Otherwise keep the saved example and its translation together.
function resolveCard(note, saved) {
  if (note.quote === exampleOf(saved))
    return { ...saved, translation: note.translation }
  const i = note.quote.indexOf(saved.term)
  if (i < 0 || i !== note.quote.lastIndexOf(saved.term)) return saved
  return {
    ...saved,
    ...splitQuote(note.quote, i, i + saved.term.length),
    translation: note.translation,
  }
}
function renderTerms(note) {
  const row = $('#savedTerms')
  const cards = note.flashcards || []
  row.hidden = !cards.length
  row.replaceChildren()
  for (const card of cards) {
    const b = document.createElement('button')
    b.className = 'secondary'
    b.textContent = card.term
    b.title = card.meaning || '编辑闪卡'
    b.onclick = () => pickTerm(note, card)
    row.append(b)
  }
  const library = document.createElement('button')
  library.textContent = '查看闪卡 ›'
  library.onclick = () => go('flashcards', note.id)
  row.append(library)
}
function suggestedMeaning(note, term) {
  for (const line of words(note)) {
    const match = line.match(/^(.+?)\s*(?:[：:]|\s+[-—–]\s+)\s*(.+)$/)
    if (match && termKey(match[1]) === termKey(term)) return match[2]
  }
  return ''
}

function pickTerm(note, saved) {
  const quote = $('#quote')
  if (!saved && !quote.value.trim()) {
    quote.focus()
    return toast('请先填写原句，再选词制卡')
  }
  const cards = (note.flashcards ??= [])
  const dialog = document.createElement('dialog')
  dialog.id = 'termDialog'
  dialog.innerHTML =
    '<form class="stack"><div class="row"><h2 class="grow">选词制卡</h2><button type="button" id="closeTerm" aria-label="关闭">' +
    icon('x') +
    '</button></div><small>在台词中双击单词，或拖选连续的短语。整句将作为例句。</small>' +
    '<textarea id="termQuote" rows="3" readonly aria-label="选词原句"></textarea>' +
    '<div id="picked"></div><label>释义（可选）<input id="definition" type="text" placeholder="例如：正好赶上"></label>' +
    '<div class="row"><button type="button" id="removeTerm">删除闪卡</button><span class="grow"></span><button id="saveTerm" class="primary"></button></div></form>'
  document.body.append(dialog)
  const input = $('#termQuote'),
    definition = $('#definition'),
    submit = $('#saveTerm'),
    remove = $('#removeTerm')
  const initial = saved
    ? resolveCard(note, saved)
    : splitQuote(quote.value, quote.selectionStart, quote.selectionEnd)
  input.value = saved ? exampleOf(initial) : quote.value
  let chosen, existing
  function choose(part) {
    chosen = part
    existing = part && cards.find((c) => termKey(c.term) === termKey(part.term))
    $('#picked').textContent = part ? part.term : '尚未选词'
    submit.disabled = !part
    submit.textContent = existing ? '更新闪卡' : '保存闪卡'
    remove.hidden = !existing
    remove.textContent = '删除闪卡'
    definition.value = part
      ? (existing?.meaning ?? suggestedMeaning(note, part.term))
      : ''
  }
  choose(initial)
  function select() {
    const part = splitQuote(
      input.value,
      input.selectionStart,
      input.selectionEnd,
    )
    if (part?.before !== chosen?.before || part?.term !== chosen?.term)
      choose(part)
  }
  input.onselect = input.onmouseup = input.onkeyup = select
  dialog.onclose = () => dialog.remove()
  bind('#closeTerm', () => dialog.close())
  async function persist(deleting) {
    if (
      current?.id !== note.id ||
      view !== 'book' ||
      current.quote !== note.quote ||
      JSON.stringify(current.flashcards || []) !== JSON.stringify(cards)
    ) {
      dialog.close()
      return toast('笔记已更新，请重新选词')
    }
    if (deleting) cards.splice(cards.indexOf(existing), 1)
    else {
      const entry = {
        ...chosen,
        created_at: existing ? existing.created_at : new Date().toISOString(),
        meaning: definition.value.trim(),
        translation:
          input.value === note.quote ? note.translation : initial.translation,
      }
      if (existing) cards[cards.indexOf(existing)] = entry
      else cards.push(entry)
    }
    dialog.close()
    current.flashcards = cards
    renderTerms(current)
    modify()
    if (await flush())
      toast(
        deleting ? '已删除闪卡' : '闪卡已保存，可在「闪卡」中预览和批量导出',
      )
  }
  remove.onclick = () => {
    if (remove.textContent === '确认删除') return persist(true)
    remove.textContent = '确认删除'
  }
  dialog.querySelector('form').onsubmit = (e) => {
    e.preventDefault()
    if (chosen) persist(false)
  }
  dialog.showModal()
  if (initial) {
    input.setSelectionRange(
      initial.before.length,
      initial.before.length + initial.term.length,
    )
    definition.focus()
  } else input.focus()
}

async function drawFlash(canvas, entry) {
  let frame = null
  const src =
    entry.hasFrame && (await invoke('asset', { kind: 'frame', id: entry.id }))
  if (src) {
    const img = new Image()
    img.src = src
    try {
      await img.decode()
      frame = img
    } catch {
      /* A missing or damaged still should not prevent a text card. */
    }
  }
  const note = {
    quote: exampleOf(entry),
    translation: entry.translation,
    vocab: '',
    media_title: entry.title,
    timestamp_display: entry.time,
    card_options: {
      show_frame: true,
      show_source: true,
      show_sentence_trans: true,
      template: 'paper',
      aspect_ratio: '4:5',
      words: [],
    },
  }
  return paint(canvas, note, frame, entry)
}

async function loadFlashcards(id) {
  const notes = await invoke('list', { query: {} })
  if (view !== 'flashcards') return
  const entries = notes.flatMap((n) =>
    (n.flashcards || []).map((c) => ({
      ...resolveCard(n, c),
      hasFrame: !!n.frame_image,
      id: n.id,
      title: n.media_title,
      time: n.timestamp_display,
      source: n.media_title + ' · ' + n.timestamp_display,
    })),
  )
  const root = $('#flashcards')
  if (!entries.length) {
    root.innerHTML =
      '<div class="panel grow"><div class="empty"><div class="paper"></div><h3>还没有闪卡</h3><p>在「字幕学习」中点击单词或拖选短语，加入生词本。也可在笔记本选词制卡。</p><button class="primary">打开笔记本</button></div></div>'
    root.querySelector('button').onclick = () => go('book', id)
    return
  }
  root.innerHTML =
    '<section class="panel flashIndex"><div class="filters"><div class="row"><h2 class="grow">我的闪卡</h2><small id="flashCount"></small></div>' +
    '<input type="search" class="field" id="flashQuery" placeholder="搜索单词、释义、台词或影片"><select id="flashShow" aria-label="按影片筛选">' +
    options(
      [
        ['', '全部影片'],
        ...[...new Set(entries.map((c) => c.title))].map((t) => [t, t]),
      ],
      '',
    ) +
    '</select><label class="row"><input type="checkbox" id="checkAll">全选当前结果</label></div><div id="flashList" class="notes"></div></section>' +
    '<section class="panel grow"><div class="panehead row"><h2 class="grow">闪卡预览</h2><button id="sourceNote">原笔记</button><button id="flipCard" class="secondary">看正面</button></div>' +
    '<div id="flashStage" class="canvasbox"></div>' +
    '<div class="flashExport stack"><div class="row"><button id="flashFolder" title="打开闪卡导出目录">' +
    icon('folder') +
    '</button><select id="flashFormat" aria-label="导出格式"><option value="apkg">Anki 牌组 (.apkg)</option><option value="tsv">通用文本 (.tsv)</option><option value="png">PNG 图片</option><option value="jpg">JPG 图片</option></select>' +
    '<label class="row" id="frameOption"><input type="checkbox" id="withFrames" checked>剧照</label>' +
    '<select id="ankiAudio" aria-label="Anki 原声音频"><option value="sentence">单句原声</option><option value="context">上下文原声</option><option value="none">无音频</option></select>' +
    '<button id="exportFlash" class="primary"></button></div><small role="status" id="exportHint"></small></div></section>'
  const selected = new Set(entries)
  const list = $('#flashList'),
    check = $('#checkAll'),
    stage = $('#flashStage'),
    format = $('#flashFormat'),
    output = $('#exportFlash'),
    hint = $('#exportHint'),
    flip = $('#flipCard'),
    source = $('#sourceNote')
  let visible,
    active = entries.find((c) => c.id === id),
    front = false,
    exporting = false
  const selection = () => visible.filter((c) => selected.has(c))
  function count() {
    const n = selection().length
    check.checked = n > 0 && n === visible.length
    check.disabled = !visible.length
    check.indeterminate = !!n && !check.checked
    $('#flashCount').textContent = visible.length + ' 张'
    output.disabled = exporting || !n
    if (!exporting) output.textContent = '导出所选 ' + n + ' 张'
  }
  function previewCard() {
    list
      .querySelectorAll('button')
      .forEach((b, i) => b.classList.toggle('current', visible[i] === active))
    source.disabled = flip.disabled = !active
    flip.textContent = front ? '看背面' : '看正面'
    stage.replaceChildren()
    if (!active) return
    if (front) {
      const term = document.createElement('div')
      term.className = 'flashFront'
      term.textContent = active.term
      stage.append(term)
    } else {
      const canvas = document.createElement('canvas')
      stage.append(canvas)
      drawFlash(canvas, active).then((ok) => {
        if (!ok && canvas.isConnected)
          toast('内容过长，仍可导出 Anki 或通用文本')
      })
    }
  }
  function filterList() {
    const query = termKey($('#flashQuery').value),
      title = $('#flashShow').value
    visible = entries.filter(
      (c) =>
        (!title || title === c.title) &&
        termKey(
          [exampleOf(c), c.meaning, c.translation, c.source].join(' '),
        ).includes(query),
    )
    if (!visible.includes(active)) active = visible[0]
    list.innerHTML =
      visible
        .map(
          (c) =>
            '<div class="row"><input type="checkbox" aria-label="选择 ' +
            esc(c.term) +
            '"' +
            (selected.has(c) ? ' checked' : '') +
            '><button class="item grow"><div class="grow"><p>' +
            esc(c.term) +
            '</p><small>' +
            esc(c.meaning || exampleOf(c)) +
            '</small><small>' +
            esc(c.source) +
            '</small></div></button></div>',
        )
        .join('') || '<div class="empty">没有匹配的闪卡</div>'
    list.querySelectorAll('button').forEach(
      (b, i) =>
        (b.onclick = () => {
          active = visible[i]
          previewCard()
        }),
    )
    list.querySelectorAll('input').forEach(
      (el, i) =>
        (el.onchange = () => {
          if (el.checked) selected.add(visible[i])
          else selected.delete(visible[i])
          count()
        }),
    )
    count()
    previewCard()
  }
  $('#flashQuery').oninput = $('#flashShow').onchange = filterList
  check.onchange = () => {
    list.querySelectorAll('input').forEach((el, i) => {
      el.checked = check.checked
      if (el.checked) selected.add(visible[i])
      else selected.delete(visible[i])
    })
    count()
  }
  source.onclick = () => openNote('book', active.id)
  root.oncontextmenu = (e) => {
    if (e.target.closest('select,input[type=search]')) return
    e.preventDefault()
    const row = e.target.closest('#flashList .row')
    const card = row ? visible[[...list.children].indexOf(row)] : active
    return contextMenu([
      ...(card
        ? [
            choice(front ? '查看背面' : '查看正面', () => {
              active = card
              flip.click()
            }),
            choice('复制词语', () => copyText(card.term)),
            choice('复制例句', () => copyText(exampleOf(card))),
            choice('查看原笔记', () => openNote('book', card.id)),
            choice('前往卡片工作台', () => openNote('studio', card.id)),
            choice(
              selected.has(card) ? '取消勾选这张闪卡' : '勾选这张闪卡',
              () => {
                const i = visible.indexOf(card)
                if (i >= 0) list.children[i].querySelector('input').click()
              },
            ),
            null,
          ]
        : []),
      choice(
        check.checked ? '取消全选' : '全选当前结果',
        () => check.click(),
        !check.disabled,
      ),
      choice('导出所选闪卡', () => output.click(), !output.disabled),
      choice('打开导出目录', () => $('#flashFolder').click()),
    ])
  }
  flip.onclick = () => {
    front = !front
    list.classList.toggle('hideMeanings', front)
    previewCard()
  }
  bind('#flashFolder', () => invoke('folder', { flashcards: true }))
  format.onchange = () => {
    $('#frameOption').hidden = format.value !== 'apkg'
    $('#ankiAudio').hidden = format.value !== 'apkg'
    hint.textContent = {
      apkg: '背面包含释义、原句、译文和出处。只有一段原声时使用该段，无音频的笔记仍可导出。',
      tsv: 'UTF-8 文本，两列以制表符分隔，依次为正面和背面。',
      png: '每张闪卡导出一张含原句的 PNG 图片。有截图时自动配图。',
      jpg: '每张闪卡导出一张含原句的 JPG 图片。有截图时自动配图。',
    }[format.value]
  }
  output.onclick = async () => {
    const cards = selection(),
      kind = format.value
    exporting = format.disabled = true
    count()
    output.textContent = '正在导出…'
    let done = 0
    try {
      let path
      if (kind === 'png' || kind === 'jpg') {
        const canvas = document.createElement('canvas')
        for (const c of cards) {
          if (!(await drawFlash(canvas, c)))
            throw '「' + c.term + '」内容过长，请精简后导出图片'
          const image = canvas
            .toDataURL(kind === 'png' ? 'image/png' : 'image/jpeg', 0.93)
            .split(',')[1]
          path = await invoke('export_image', {
            term: c.term,
            image,
            format: kind,
          })
          output.textContent = ++done + ' / ' + cards.length
        }
        if (cards.length > 1) path = path.slice(0, -basename(path).length)
      } else
        path = await invoke('export_deck', {
          cards,
          format: kind,
          frames: $('#withFrames').checked,
          audio: $('#ankiAudio').value,
        })
      hint.textContent = '已导出 ' + cards.length + ' 张 · ' + path
      toast(hint.textContent, 5500)
    } catch (error) {
      hint.textContent = '已导出 ' + done + ' 张 · ' + error
      toast(hint.textContent, 5500)
    } finally {
      exporting = format.disabled = false
      if (output.isConnected) count()
    }
  }
  filterList()
  format.onchange()
  list.querySelector('.current')?.scrollIntoView({ block: 'nearest' })
}
