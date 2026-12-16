'use strict'

const studyModes = {
  dual: '中英双语',
  en: '只看英文',
  zh: '只看中文',
  reveal: '按住 Alt 看中文',
  original: '原始字幕',
}
let studyMode = 'dual',
  showingChinese = false,
  wordPanel = null,
  pendingPair = null,
  replayEnd = null
const paired = { path: '', offset: 0 }
const definitions = new Map()
let tipTimer,
  hoveredWord,
  lastDisplay,
  renderQueueSub = Promise.resolve()

function resetPair() {
  replayEnd = null
  paired.path = ''
  paired.offset = 0
  $('#pairedTrack').hidden = true
  lastDisplay = ''
}

async function pairSub(path, offset = 0) {
  if (!p.loaded) return toast('请先打开视频')
  if (!cues.length && !paired.path && path) return open(path)
  resetCues()
  setPair(path, offset)
  await loadCues()
}

function setPair(path, offset) {
  paired.path = path
  paired.offset = Math.max(-600000, Math.min(600000, Math.round(offset || 0)))
  const row = $('#pairedTrack')
  if (path) {
    row.hidden = false
    row.innerHTML = `<span class="grow" title="${esc(path)}">${esc(basename(path))}</span>
      <label class="row"><input id="pairOffset" aria-label="第二字幕偏移，秒" title="正数延后第二字幕，负数提前" type="number" step="0.1" min="-600" max="600" value="${paired.offset / 1000}">秒</label>
      <button id="removePair" title="移除第二字幕">${icon('x')}</button>`
    $('#pairOffset').onchange = (e) =>
      pairSub(path, Number(e.target.value) * 1000)
    bind('#removePair', () => pairSub(''))
    if (studyMode === 'original' && !pendingPair) studyMode = 'dual'
  }
}

function updateStudyVisibility() {
  const mode =
    p.loaded && !p.visible && (!p.directshow || p.directshow.vobsub)
      ? 'none'
      : studyMode
  if ($('#studyMode').value !== mode) $('#studyMode').value = mode
  $('#cuePanel').dataset.mode = mode
  $('#cuePanel').classList.toggle('revealing', showingChinese)
}

async function applyStudyMode() {
  updateStudyVisibility()
  if (!p.loaded || !cues.length || !cueRequest) return
  const mode =
    studyMode === 'reveal' ? (showingChinese ? 'dual' : 'en') : studyMode
  const request = cueRequest
  const key = JSON.stringify([mode, request, cfg.config.prefs])
  if (lastDisplay === key) return
  lastDisplay = key
  renderQueueSub = renderQueueSub.then(async () => {
    if (request !== cueRequest || key !== lastDisplay) return
    try {
      await invoke('show_subtitles', {
        path: request.path,
        sid: request.sid,
        mode,
      })
    } catch (e) {
      lastDisplay = ''
      toast(e)
    }
  })
  return renderQueueSub
}

function activeCue(c) {
  return { ...cueRequest, start: c.start, text: c.text }
}
const wordPattern = /[a-zA-Z]+(?:[’'-][a-zA-Z]+)*/g
function tokens(text) {
  let out = '',
    end = 0
  for (const hit of text.matchAll(wordPattern)) {
    out +=
      esc(text.slice(end, hit.index)) +
      `<span class="token" data-start="${hit.index}">${esc(hit[0])}</span>`
    end = hit.index + hit[0].length
  }
  return out + esc(text.slice(end))
}
function renderSentences() {
  const list = $('#sentences')
  list.innerHTML = cues
    .map(
      (c, i) => `<div class="cue" data-cue="${i}">
    <button class="cueClock" title="跳转到这一句"><time>${clock(cueTime(c))}</time></button>
    <div class="cueText">${c.en ? `<span class="english">${tokens(c.en)}</span>` : ''}${c.zh ? `<span class="chinese">${esc(c.zh)}</span>` : ''}${c.zh ? `<span class="raw">${esc(c.text)}</span>` : ''}</div>
    <button class="pinCue" title="收藏整句" aria-label="收藏第 ${i + 1} 句">${icon('bookmark-plus')}</button>
  </div>`,
    )
    .join('')
  list.scrollTop = 0
  syncCue(true)
}

function lookupOffline(term) {
  const key = termKey(term).replaceAll('’', "'")
  if (!definitions.has(key)) {
    if (definitions.size > 500)
      definitions.delete(definitions.keys().next().value)
    definitions.set(
      key,
      invoke('lookup', { term }).catch((e) => {
        definitions.delete(key)
        throw e
      }),
    )
  }
  return definitions.get(key)
}

function hideTip() {
  clearTimeout(tipTimer)
  hoveredWord = null
  $('#definitionTip').hidden = true
}
function hoverWord(e) {
  const target = e.target.closest('.token')
  if (!target || wordPanel || e.buttons || !cfg.config.prefs.lookupDelay) return
  hideTip()
  hoveredWord = target
  tipTimer = setTimeout(async () => {
    const term = target.textContent
    const [hit] = await lookupOffline(term)
    if (target !== hoveredWord || !target.isConnected || wordPanel) return
    const tip = $('#definitionTip')
    tip.textContent = term + '　' + (hit?.meaning || '暂未收录，可点击添加释义')
    tip.hidden = false
    const b = target.getBoundingClientRect(),
      parent = $('#cuePanel').getBoundingClientRect()
    const top = b.top - parent.top - tip.offsetHeight - 6
    tip.style.top = (top > 0 ? top : b.bottom - parent.top + 6) + 'px'
  }, cfg.config.prefs.lookupDelay)
}

async function closeLookup(resume = true) {
  hideTip()
  const panel = wordPanel
  wordPanel = null
  const el = $('#lookup')
  el.hidden = true
  el.replaceChildren()
  if (panel) window.getSelection()?.removeAllRanges()
  if (
    resume &&
    panel?.resume &&
    cfg.config.prefs.resumeLookup &&
    view === 'player' &&
    p.pause &&
    p.path === panel.request.path &&
    p.sid === panel.request.sid &&
    !p.eof &&
    !(panel.marked && cfg.config.pause_on_mark)
  ) {
    await ctl('toggle')
  }
}
function selectedTerm(line, target) {
  const selection = window.getSelection()
  const container = target.closest('.cue')?.querySelector('.english')
  if (!container) return
  if (selection?.rangeCount && !selection.isCollapsed) {
    const range = selection.getRangeAt(0)
    if (
      !container.contains(range.startContainer) ||
      !container.contains(range.endContainer)
    )
      return
    const before = range.cloneRange()
    before.selectNodeContents(container)
    before.setEnd(range.startContainer, range.startOffset)
    let start = before.toString().length
    let end = start + range.toString().length
    while (start < end && !/[A-Za-z]/.test(line.en[start])) start++
    while (end > start && !/[A-Za-z]/.test(line.en[end - 1])) end--
    return splitQuote(line.en, start, end)
  }
  const hit = target.closest('.token')
  if (hit)
    return splitQuote(
      line.en,
      +hit.dataset.start,
      +hit.dataset.start + hit.textContent.length,
    )
}

async function explain(c, part) {
  if (!part || !cueRequest) return
  if (part.term.length > 180) return toast('请选中一个单词或短语')
  hideTip()
  const panel = {
    request: cueRequest,
    resume: wordPanel?.resume ?? !p.pause,
    c,
  }
  wordPanel = panel
  const box = $('#lookup')
  box.hidden = false
  box.innerHTML = `<div class="row"><h3 class="grow">${esc(part.term)}</h3>
    <button id="hearWord" title="回放这句原声">${icon('volume-2')}</button>
    <button id="closeLookup" title="关闭释义">${icon('x')}</button></div>
    <div id="meaning" class="scroll">正在查词…</div>`
  bind('#closeLookup', () => closeLookup())
  bind('#hearWord', async () => {
    panel.resume = false
    await playCue(c)
  })
  if (!p.pause) await ctl('pause')
  const hits = await lookupOffline(part.term)
  if (panel !== wordPanel) return
  const first = hits[0]
  const partial = part.term.trim().includes(' ') && !first?.term.includes(' ')
  const definition = !partial ? first?.meaning || '' : ''
  const explanation = !first
    ? '离线词典暂未收录，可填写释义后收藏。'
    : partial
      ? '未收录完整短语，以下为单词释义。<br>' +
        hits.map((h) => `<b>${esc(h.term)}</b>　${esc(h.meaning)}`).join('<br>')
      : `<small>${esc(first.term)} ${first.phonetic ? '/' + esc(first.phonetic) + '/' : ''}</small><p>${esc(definition)}</p>`
  $('#meaning').innerHTML =
    explanation +
    `<blockquote>${esc(part.before)}<b>${esc(part.term)}</b>${esc(part.after)}${c.zh ? '<small>' + esc(c.zh) + '</small>' : ''}</blockquote>`
  const key = termKey(part.term)
  const source = clips.find(
    (n) => n.subtitle_ms === c.start && n.quote === c.en,
  )
  const existing = source?.flashcards?.find((f) => termKey(f.term) === key)
  const other = cues
    .filter(
      (line) =>
        line !== c &&
        (
          ' ' +
          termKey((line.en.match(wordPattern) || []).join(' ')) +
          ' '
        ).includes(' ' + key + ' '),
    )
    .slice(0, 20)
  if (other.length) {
    $('#meaning').insertAdjacentHTML(
      'beforeend',
      `<details class="examples"><summary>本集其他例句（${other.length}）</summary>${other.map((line, i) => `<button data-example="${i}">${icon('play')}${esc(line.en)}</button>`).join('')}</details>`,
    )
    for (const b of $$('[data-example]'))
      b.onclick = () => {
        panel.resume = false
        return playCue(other[+b.dataset.example])
      }
  }
  box.insertAdjacentHTML(
    'beforeend',
    `<div class="row wordActions">
    <button id="keepWord" class="primary">${existing ? icon('check') + '查看闪卡' : icon('plus') + '加入生词本'}</button>
    <button id="customWord">${existing ? '编辑闪卡' : '制作闪卡'}</button><button id="keepLine">收藏整句</button>
  </div>`,
  )
  const keep = async (meaning) => {
    if (cueRequest !== panel.request) return closeLookup(false)
    const card = { ...part, meaning, translation: c.zh }
    panel.marked = true
    await makeNote(activeCue(c), {
      card,
      replace_card: !!existing && !!$('#customMeaning'),
    })
    await closeLookup()
  }
  bind('#keepWord', () =>
    existing ? go('flashcards', source.id) : keep(definition),
  )
  bind('#keepLine', async () => {
    panel.marked = true
    await makeNote(activeCue(c))
    await closeLookup()
  })
  bind('#customWord', () => {
    if ($('#customMeaning')) return $('#customMeaning').focus()
    box.querySelector('.wordActions').innerHTML =
      `<input type="text" class="grow" id="customMeaning" value="${esc(existing?.meaning ?? definition)}" placeholder="填写释义" aria-label="闪卡释义"><button id="confirmWord" class="primary">保存闪卡</button>`
    $('#customMeaning').focus()
    bind('#confirmWord', () => keep($('#customMeaning').value.trim()))
  })
}
async function playCue(c) {
  await ctl('seek', cueTime(c))
  if (p.pause) await ctl('toggle')
  if (duet.phase === 'idle') replayEnd = c.end / 1000 + p.delay
}
function initStudy() {
  studyMode = cfg.config.prefs.studyMode
  const mode = $('#studyMode')
  mode.innerHTML = options(
    [...Object.entries(studyModes), ['none', '无字幕']],
    studyMode,
  )
  mode.onchange = async () => {
    const selected = mode.value
    if (selected !== 'none') studyMode = selected
    showingChinese = false
    if (p.loaded && (selected === 'none') === p.visible) await ctl('sub')
    await applyStudyMode()
    if (selected === 'reveal') toast('按住 Alt 查看中文，松开即隐藏')
  }
  bind('#pairSub', async () => {
    if (!p.loaded) return toast('请先打开视频')
    const file = await invoke('choose', { kind: 'sub' })
    if (file) await pairSub(file)
  })
  bind('#studySettings', () => openSettingsPage('learning'))
  function peek(active) {
    if (studyMode !== 'reveal' || showingChinese === active) return
    showingChinese = active
    applyStudyMode()
  }
  window.addEventListener('keydown', (e) => {
    if (view !== 'player') return
    if (e.key === 'Alt' && studyMode === 'reveal') {
      e.preventDefault()
      peek(true)
    }
    if (e.key === 'Escape' && wordPanel) closeLookup()
  })
  window.addEventListener('keyup', (e) => {
    if (e.key === 'Alt') peek(false)
  })
  window.addEventListener('blur', () => peek(false))
  const list = $('#sentences')
  list.onmouseover = hoverWord
  list.onmouseout = hideTip
  list.onscroll = hideTip
  list.onpointerdown = hideTip
  list.onclick = async (e) => {
    const row = e.target.closest('[data-cue]')
    if (!row) return
    const c = cues[row.dataset.cue]
    if (e.target.closest('.pinCue')) return makeNote(activeCue(c))
    if (e.target.closest('.cueClock')) {
      closeLookup(false)
      return ctl('seek', cueTime(c))
    }
    const part = selectedTerm(c, e.target)
    if (part) return explain(c, part)
    if (wordPanel) return closeLookup()
  }
  list.ondblclick = (e) => {
    const row = e.target.closest('[data-cue]')
    if (row && !e.target.closest('button,.token') && !getSelection().toString())
      playCue(cues[row.dataset.cue])
  }
  $('#lookup').onmouseleave = (e) => {
    if (
      cfg.config.prefs.resumeLookup &&
      !$('#customMeaning') &&
      !e.buttons &&
      e.relatedTarget &&
      !$('#lookup').contains(getSelection()?.anchorNode)
    )
      closeLookup()
  }
}
