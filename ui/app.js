'use strict'
const $ = (s) => document.querySelector(s),
  $$ = (s) => [...document.querySelectorAll(s)]
const { invoke } = window.__TAURI__.core,
  { listen } = window.__TAURI__.event
const esc = (s) =>
  String(s ?? '').replace(
    /[&<>"']/g,
    (c) =>
      ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[
        c
      ],
  )
const icon = (name) =>
  '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' +
  icons[name] +
  '</svg>'
const clock = (t) =>
  [Math.floor(t / 3600), Math.floor(t / 60) % 60, Math.floor(t) % 60]
    .map((n) => String(n).padStart(2, '0'))
    .join(':')
const basename = (path) => path.split(/[\\/]/).pop()
const options = (list, val) =>
  list
    .map(
      ([key, text]) =>
        '<option value="' +
        esc(key) +
        '" ' +
        (key === val ? 'selected' : '') +
        '>' +
        esc(text) +
        '</option>',
    )
    .join('')
const keyNames = {
  settings: '打开设置',
  screenshot: '保存截图',
  open: '打开视频',
  subtitle: '添加字幕',
  toggle: '播放 / 暂停',
  prevVideo: '上一集',
  nextVideo: '下一集',
  mark: '收藏台词',
  skipBack: '快退 5 秒',
  skipAhead: '快进 5 秒',
  back: '上一帧',
  forward: '下一帧',
  previous: '上一句',
  next: '下一句',
  repeat: '单句复读',
  sub: '显示 / 隐藏字幕',
  mute: '静音',
  louder: '增大音量',
  quieter: '减小音量',
  faster: '加速',
  slower: '减速',
  full: '全屏',
  panel: '展开 / 收起右栏',
}
const templates = [
  ['paper', '拍立得 · 奶白'],
  ['cinema', '宽银幕 · 午夜'],
  ['journal', '杂志 · 鼠尾草'],
]
const ratios = ['1:1', '4:5', '3:4', '16:9'].map((v) => [v, v])
let cfg,
  view = 'player',
  p = { path: '', duration: 0, time: 0, pause: true, tracks: [] },
  current = null,
  all = [],
  clips = [],
  full = false,
  rail = localStorage.getItem('rail') !== 'closed',
  pane =
    ['notes', 'queue', 'cues'].find(
      (key) => key === localStorage.getItem('pane'),
    ) || 'cues',
  tracks = localStorage.getItem('trackPanel') === 'open'
let dragging = false,
  timer,
  toastTimer,
  dirty = false,
  assigned = null,
  reading = false,
  busy = false,
  filter = { path: '', filter: '', tag: '', text: '' }
function toast(text, ms = 3200) {
  const t = $('#toast')
  t.textContent = String(text).slice(0, 290)
  t.hidden = false
  clearTimeout(toastTimer)
  toastTimer = setTimeout(() => (t.hidden = true), ms)
}
window.addEventListener('unhandledrejection', (e) => {
  toast(e.reason, 5200)
  console.error(e.reason)
})
window.addEventListener('error', (e) => toast(e.message, 5000))
function bind(sel, fn) {
  $(sel).onclick = fn
}
function setNavigation(expanded) {
  document.body.classList.toggle('navExpanded', expanded)
  const toggle = $('#navToggle')
  toggle.setAttribute('aria-expanded', String(expanded))
  toggle.title = expanded ? '收起导航' : '展开导航'
  toggle.setAttribute('aria-label', toggle.title)
  localStorage.setItem('navigation', expanded ? 'expanded' : 'icons')
  position()
}
function titles() {
  const markKey = cfg.config.keys.mark || 'B'
  const keycap = $('[data-act=mark] kbd')
  keycap.textContent = markKey
  keycap.classList.toggle('longKey', markKey.length > 2)
  keyNames.skipBack = '快退 ' + cfg.config.prefs.skip + ' 秒'
  keyNames.skipAhead = '快进 ' + cfg.config.prefs.skip + ' 秒'
  $('[data-go=settings]').title = '设置  ' + cfg.config.keys.settings
  $$('[data-act]').forEach((b) => {
    let k = b.dataset.act
    if (keyNames[k]) b.title = keyNames[k] + '  ' + cfg.config.keys[k]
  })
}
let lastRect = ''
function position() {
  const { x, y, width, height } = $('#stage').getBoundingClientRect()
  const data = {
    r: [x, y, width, height],
    scale: devicePixelRatio,
    show: view === 'player' && !!p.loaded && !p.error && width > 0,
  }
  let key = JSON.stringify(data)
  if (key !== lastRect) {
    lastRect = key
    invoke('position', data)
  }
}
function setIcon(el, name) {
  if (el.dataset.icon !== name) {
    el.dataset.icon = name
    el.innerHTML = icon(name)
  }
}
function fill(el) {
  el.style.setProperty('--fill', (el.value / el.max) * 100 + '%')
}
function progress() {
  $('#clock').textContent = clock(dragging ? +$('#seek').value : p.time)
  $('#duration').textContent = clock(p.duration)
  if (!dragging) {
    $('#seek').max = p.duration || 1
    $('#seek').value = p.time
  }
  fill($('#seek'))
}
function renderPlayer() {
  $('#welcome').hidden = !!p.path && !p.error
  $('#loading').hidden = !p.path || p.loaded || !!p.error
  $('#filename').textContent = basename(p.path) || '打开视频'
  setIcon($('#toggle'), !p.loaded || p.pause || p.eof ? 'play' : 'pause')
  setIcon($('[data-act=mute]'), p.mute || !p.volume ? 'volume-x' : 'volume-2')
  $('#rate').textContent = (+p.speed.toFixed(2) || 1) + '×'
  if (document.activeElement !== $('#vol')) {
    $('#vol').value = p.mute ? 0 : p.volume
    fill($('#vol'))
  }
  $('[data-act=repeat]').classList.toggle('chosen', p.looped)
  $('#seek').disabled = !p.loaded
  progress()
  document.body.classList.toggle(
    'compact',
    !rail && p.loaded && view === 'player',
  )
  syncCue()
  updateStudyVisibility()
  position()
}
async function poll() {
  if (reading || view !== 'player') return
  reading = true
  try {
    const s = await invoke('status')
    if (view !== 'player') return
    if (s.path !== p.path && p.path) return
    const changed =
      s.error !== p.error ||
      s.loaded !== p.loaded ||
      s.duration !== p.duration ||
      s.sid !== p.sid ||
      s.aid !== p.aid ||
      s.visible !== p.visible ||
      s.tracks.length !== p.tracks.length
    if (s.error && s.error !== p.error) toast(s.error)
    if (s.notice && s.notice !== p.notice) toast(s.notice, 6500)
    const ended =
      s.loaded && s.eof && !p.eof && p.loaded && !s.error && replayEnd === null
    const delayChanged = p.delay !== s.delay
    const checkpoint =
      !p.loaded ||
      s.pause !== p.pause ||
      s.eof !== p.eof ||
      Math.abs(p.time - s.time) > 1 ||
      (s.time !== p.time && performance.now() - lastSaved >= 1000)
    trackViewing(p, s)
    p = s
    if (replayEnd !== null && (p.time >= replayEnd || p.eof)) {
      replayEnd = null
      if (!p.pause) await invoke('control', { op: 'pause', value: '' })
    }
    if (p.loaded && checkpoint && queue.length) saveSession()
    if (delayChanged) {
      updateCueTimes()
      if ($('#delayValue')) $('#delayValue').textContent = delayLabel()
    }
    renderPlayer()
    if (changed) renderRail()
    if (ended && !s.looped && duet.phase === 'idle' && $('#advance').checked) {
      await open(adjacentVideo(1))
    }
  } finally {
    reading = false
  }
}
async function ctl(op, value = '') {
  if (
    [
      'toggle',
      'pause',
      'seek',
      'skip',
      'repeat',
      'previous',
      'next',
      'back',
      'forward',
      'sid',
      'delay',
    ].includes(op)
  )
    replayEnd = null
  if (
    ['seek', 'skip', 'repeat', 'previous', 'next', 'back', 'forward'].includes(
      op,
    )
  )
    skipViewSample = true
  await invoke('control', { op, value: String(value) })
  await poll()
}
async function open(path, time, paused = false, playlist) {
  if (!path) return
  if (/\.md$/i.test(path)) return openMarkdown(path)
  if (subtitleFile.test(path)) {
    if (!p.loaded) return toast('请先打开视频')
    if (!pendingPair?.manual) pendingPair = null
    await ctl('subtitle', path)
    toast('已加入字幕')
    return
  }
  if (view !== 'player' && !(await go('player'))) return
  time ??= cfg.config.prefs.resume ? positions.get(path) || 0 : 0
  if (duet.phase !== 'idle' && path === p.path && paused) {
    await ctl('pause')
    await ctl('seek', time)
    return
  }
  if (duet.phase !== 'idle' && path === p.path) return
  if (p.loaded) {
    saveSession()
    await flushStudy()
  }
  await invoke('play', { path, time, paused })
  hideCapture()
  if (playlist) queue = playlist
  else if (!queue.includes(path)) queue.push(path)
  resetCues()
  pendingPair =
    path === cfg.sample && cfg.sampleChinese
      ? { path: cfg.sampleChinese }
      : null
  p = {
    ...p,
    path,
    loaded: false,
    eof: false,
    error: '',
    notice: '',
    time,
    duration: 0,
    delay: 0,
    tracks: [],
  }
  if (!paused && cfg.config.prefs.fullscreenOpen && !full) await toggleFull()
  updateTransport()
  saveSession()
  renderPlayer()
  await associateVideo(path)
  await refreshRail()
  await poll()
}
async function toggleFull() {
  const next = !full
  await invoke('screen', { full: next })
  full = next
  revealDeck()
  document.body.classList.toggle('full', full)
  renderRail()
  setIcon($('[data-act=full]'), full ? 'minimize' : 'maximize')
  position()
  requestAnimationFrame(position)
}
async function action(op) {
  if (op === 'screenshot')
    return toast(
      (p.directshow ? '原始视频帧已保存到 ' : '截图已保存到 ') +
        (await invoke('screenshot')),
    )
  if (op === 'settings') return go('settings')
  if (op === 'queue' || op === 'cues' || op === 'notes') return showPane(op)
  if (op === 'prevVideo' || op === 'nextVideo')
    return open(adjacentVideo(op === 'prevVideo' ? -1 : 1))
  if (op === 'folder') return invoke('folder')
  if (op === 'open') return openFiles(await invoke('choose_videos'))
  if (op === 'subtitle') return open(await invoke('choose', { kind: 'sub' }))
  if (op === 'panel') {
    if (full) {
      await toggleFull()
      rail = true
    } else rail = !rail
    renderRail()
    return
  }
  if (op === 'tracks') {
    if (full && p.loaded) return tracksMenu()
    if (full) await toggleFull()
    if (rail && tracks) return showPane(pane)
    return showPane('tracks')
  }
  if (op === 'full') return toggleFull()
  if (op === 'toggle' && !p.loaded) return action('open')
  if (['mute', 'louder', 'quieter'].includes(op)) {
    return op === 'mute'
      ? ctl('mute')
      : ctl(
          'volume',
          p.volume + (op === 'louder' ? 1 : -1) * cfg.config.prefs.volStep,
        )
  }
  if (!p.loaded) return toast('请先打开视频或播放示例')
  switch (op) {
    case 'mark':
      return makeNote()
    case 'speed':
      return ctl(
        'speed',
        [0.5, 0.75, 1, 1.25, 1.5, 1.75, 2].find((x) => x > p.speed + 0.001) ||
          0.5,
      )
    case 'faster':
    case 'slower':
      return ctl('speed', p.speed + (op === 'faster' ? 0.25 : -0.25))
    case 'skipBack':
    case 'skipAhead':
      return ctl('skip', (op === 'skipBack' ? -1 : 1) * cfg.config.prefs.skip)
    default:
      await ctl(op)
      if (op === 'repeat')
        toast(p.looped ? '已开启单句复读' : '已停止复读', 1400)
      if (op === 'sub') toast(p.visible ? '字幕已显示' : '字幕已隐藏', 1400)
  }
}
async function refreshRail() {
  const path = p.path
  const token = ++refreshVersion
  const data = path ? await invoke('list', { query: { path } }) : []
  if (p.path === path && token === refreshVersion) {
    clips =
      pMedia?.path === path
        ? data.filter(
            (n) => !n.media_fingerprint || n.media_fingerprint === pMedia.hash,
          )
        : data
    for (const n of clips) for (const term of termList(n)) studyTerms.add(term)
    syncCapture()
    renderRail()
  }
}
let refreshVersion = 0
function renderRail() {
  const visible = rail && !full
  $('#railDock').classList.toggle('closed', !rail)
  $('#railDock').inert = !visible
  const toggle = $('#panelToggle')
  setIcon(toggle, visible ? 'panel-right-close' : 'panel-right-open')
  toggle.setAttribute('aria-expanded', String(visible))
  toggle.setAttribute('aria-label', visible ? '收起右栏' : '展开右栏')
  toggle.title =
    toggle.getAttribute('aria-label') + '  ' + cfg.config.keys.panel
  updatePanes()
  $('#count').textContent = clips.length
  syncRoomPane()
  const el = $('#railbody')
  el.querySelectorAll('img').forEach((img) => thumbs.unobserve(img))
  if (tracks) {
    const trackOptions = (kind) =>
      options(
        [
          ['no', '关闭'],
          ...p.tracks
            .filter((t) => t.kind === kind)
            .map((t) => [t.id, trackName(t)]),
        ],
        kind === 'audio' ? p.aid : p.sid,
      )
    el.innerHTML =
      '<div class="stack pad"><div class="row"><h3 class="grow">音轨与字幕</h3><button id="closeTracks" title="返回上一面板">' +
      icon('x') +
      '</button></div><label>音轨<select id="aid">' +
      trackOptions('audio') +
      '</select></label><label>字幕轨<select id="sid">' +
      trackOptions('sub') +
      '</select></label><label class="row"><input id="visible" type="checkbox" ' +
      (p.visible ? 'checked' : '') +
      '>显示字幕</label><div class="row">字幕时间<span class="grow"></span><output id="delayValue">' +
      delayLabel() +
      '</output></div><div class="row delayButtons">' +
      '<button class="secondary grow" data-delay="-0.1">提前 0.1 秒</button>' +
      '<button class="secondary" data-delay="0">重置</button>' +
      '<button class="secondary grow" data-delay="0.1">延后 0.1 秒</button></div>' +
      '<button id="loadsub" class="secondary">' +
      icon('plus') +
      '加载外挂字幕</button><button class="secondary" id="languageTracks">' +
      icon('languages') +
      '双语显示与第二字幕</button></div>'
    bind('#languageTracks', () => showPane('cues'))
    bind('#closeTracks', () => showPane(pane))
    bind('#loadsub', () => action('subtitle'))
    for (const b of $$('[data-delay]'))
      b.onclick = () => adjustDelay(Number(b.dataset.delay))
    for (const k of ['sid', 'aid'])
      $('#' + k).onchange = (e) => ctl(k, e.target.value)
    $('#visible').onchange = () => action('sub')
  } else if (pane !== 'notes' || !rail) {
    position()
    return
  } else if (clips.length) {
    el.innerHTML = '<div class="notes"></div>'
    renderList($('#railbody .notes'), clips, false)
  } else {
    const keys = cfg.config.keys
    el.innerHTML =
      '<div class="empty"><div class="paper"></div><h3>还没有笔记</h3><p>看到喜欢的台词时按 <kbd>' +
      esc(keys.mark) +
      '</kbd><br>保存画面、字幕和时间点</p></div><div class="shortcuts">' +
      ['toggle', 'previous', 'repeat']
        .map(
          (k) =>
            '<div class="row">' +
            keyNames[k] +
            '<kbd>' +
            esc(keys[k]) +
            '</kbd></div>',
        )
        .join('') +
      '<div class="row">逐帧微调<span><kbd>' +
      esc(keys.back) +
      '</kbd> <kbd>' +
      esc(keys.forward) +
      '</kbd></span></div></div>'
  }
  position()
}
const thumbs = new IntersectionObserver((entries) => {
  for (const { target, isIntersecting } of entries)
    if (isIntersecting) {
      thumbs.unobserve(target)
      invoke('asset', { kind: 'thumb', id: target.dataset.id })
        .then((src) => {
          if (src && target.isConnected) target.src = src
        })
        .catch(() => {})
    }
})
function renderList(el, notes, book) {
  el.querySelectorAll('img').forEach((x) => thumbs.unobserve(x))
  el.innerHTML =
    notes
      .map(
        (n) =>
          '<button class="item ' +
          (book && n.id === current?.id ? 'current' : '') +
          '" data-id="' +
          esc(n.id) +
          '"><img alt="" data-id="' +
          esc(n.id) +
          '"><div class="grow"><p>' +
          esc(n.quote || '待补充原句') +
          '</p><small><b>' +
          esc(n.timestamp_display) +
          '</b>　' +
          (n.favorite ? icon('star') + ' ' : '') +
          (duet.ids.has(n.id) ? '共看 · ' : '') +
          esc(book ? n.media_title : n.verified ? '已校对' : '待校对') +
          '</small></div></button>',
      )
      .join('') || '<div class="empty muted">没有符合条件的笔记</div>'
  el.querySelectorAll('img').forEach((img) => thumbs.observe(img))
  el.oncontextmenu = (e) => {
    e.preventDefault()
    const id = e.target.closest('button')?.dataset.id
    return noteMenu(
      notes.find((n) => n.id === id),
      book,
    )
  }
  el.onclick = async (e) => {
    const id = e.target.closest('button')?.dataset.id
    if (!id) return
    if (!book) {
      filter = { text: '', path: '', filter: '', tag: '' }
      return go('book', id)
    }
    if (!(await flush())) return
    await loadBook(id)
  }
}
function combo(e) {
  const k =
    e.key === ' ' ? 'Space' : e.key.length === 1 ? e.key.toUpperCase() : e.key
  return [
    e.ctrlKey || e.metaKey ? 'Ctrl' : '',
    e.altKey ? 'Alt' : '',
    e.shiftKey ? 'Shift' : '',
    k,
  ]
    .filter(Boolean)
    .join('+')
}
window.addEventListener('keydown', async (e) => {
  if (e.isComposing || ['Shift', 'Control', 'Alt', 'Meta'].includes(e.key))
    return
  if (assigned) {
    e.preventDefault()
    const k = combo(e)
    if (
      e.key !== 'Escape' &&
      Object.values(assigned.map).some(
        (v) =>
          v.toLowerCase() === k.toLowerCase() &&
          v !== assigned.map[assigned.key],
      )
    )
      return toast('此组合键已占用')
    if (e.key !== 'Escape') {
      assigned.map[assigned.key] = k
      settingsChanged()
    }
    assigned.el.textContent = assigned.map[assigned.key]
    assigned = null
    return
  }
  if (document.querySelector('dialog[open]')) return
  if (view === 'settings' && e.key === 'Escape') {
    const search = $('#prefFind')
    if (search?.value) {
      search.value = ''
      search.oninput()
      return
    }
    return go('player')
  }
  if (e.key === 'Escape' && full) return toggleFull()
  if (
    (e.ctrlKey || e.metaKey) &&
    e.key.toLowerCase() === 's' &&
    view === 'book'
  ) {
    e.preventDefault()
    await flush(true)
    return
  }
  if (
    view !== 'player' ||
    (e.target.id === 'railGrip' &&
      ['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(e.key)) ||
    e.target.matches('textarea,select,input:not([type=range])')
  )
    return
  const k = combo(e).toLowerCase()
  const op = Object.keys(cfg.config.keys).find(
    (a) => cfg.config.keys[a].toLowerCase() === k,
  )
  if (!op) return
  e.preventDefault()
  if (
    e.repeat &&
    !['back', 'forward', 'skipBack', 'skipAhead', 'louder', 'quieter'].includes(
      op,
    )
  )
    return
  await action(op)
})
async function go(page, id) {
  if (view === 'settings') {
    if (page === view) return true
    if (!discardSettings()) return false
  }
  if (!(await flush())) return false
  assigned = null
  if (view === 'player' && page !== 'player') {
    closeLookup(false)
    hideCapture()
    if (full) await toggleFull()
    if (p.loaded && (!p.pause || duet.phase === 'connected')) await ctl('pause')
  }
  $('#listen')?.pause()
  stopReview()
  if (view === 'studio') studio.observer?.disconnect()
  view = page
  document.body.classList.toggle(
    'compact',
    page === 'player' && p.loaded && !rail,
  )
  $$('main').forEach((m) => {
    m.hidden = m.id !== page
    if (m.hidden && m.id !== 'player') {
      m.oncontextmenu = null
      m.replaceChildren()
    }
  })
  for (const b of $$('#modes [data-go]')) {
    const active = b.dataset.go === page
    b.classList.toggle('current', active)
    if (active) b.setAttribute('aria-current', 'page')
    else b.removeAttribute('aria-current')
  }
  position()
  if (page === 'book') await loadBook(id || current?.id)
  else if (page === 'flashcards') await loadFlashcards(id || current?.id)
  else if (page === 'reports') await loadReports(id)
  else if (page === 'studio') await studio(id || current?.id)
  else if (page === 'settings') await settings()
  else {
    await loadTerms()
    await poll()
    await refreshRail()
  }
  return true
}
async function init() {
  $$('i[data-i]').forEach((i) => (i.outerHTML = icon(i.dataset.i)))
  cfg = await invoke('info')
  setNavigation(localStorage.getItem('navigation') === 'expanded')
  bind('#navToggle', () =>
    setNavigation(!document.body.classList.contains('navExpanded')),
  )
  titles()
  $$('[data-act]').forEach((b) => (b.onclick = () => action(b.dataset.act)))
  $$('[data-go]').forEach((b) => (b.onclick = () => go(b.dataset.go)))
  bind('#sample', () => open(cfg.sample))
  $('#seek').oninput = () => {
    dragging = true
    progress()
  }
  $('#seek').onchange = async (e) => {
    try {
      await ctl('seek', e.target.value)
    } finally {
      dragging = false
    }
  }
  $('#seek').onpointercancel = () => (dragging = false)
  $('#vol').oninput = (e) => {
    fill(e.target)
    ctl('volume', e.target.value)
  }
  $('#vol').onchange = (e) => e.target.blur()
  initRail()
  initStudy()
  await applyInterface()
  await initInput()
  await initMenus()
  await listen('tauri://drag-drop', (e) => openFiles(e.payload.paths))
  await listen('notice', (e) => toast(e.payload, 5000))
  await listen('changed', (e) => changed(e.payload))
  await initRoom()
  await loadTerms()
  await window.__TAURI__.window
    .getCurrentWindow()
    .onCloseRequested(async (event) => {
      if (recording) {
        event.preventDefault()
        await invoke('stop_capture')
        toast('正在结束采集，请在保存完成后关闭窗口')
        return
      }
      if (view === 'settings' && !discardSettings())
        return event.preventDefault()
      if (!(await flush())) event.preventDefault()
      else {
        await flushStudy()
        if (p.loaded) saveSession(await invoke('status'))
        if (duet.phase !== 'idle') await invoke('room_leave')
      }
    })
  new ResizeObserver(position).observe($('#stage'))
  new ResizeObserver(() => {
    updateRailBounds()
    // A wide right pane can keep the video size fixed while navigation moves it.
    position()
  }).observe($('#player'))
  window.addEventListener('resize', position)
  const resumePath = cfg.config.prefs.restore ? readSession() : undefined
  renderRail()
  await poll()
  setInterval(() => {
    if (p.path && view === 'player') poll()
  }, 175)
  if (cfg.skipped.length)
    toast(
      '有 ' + cfg.skipped.length + ' 个 Markdown 文件未能索引，请检查笔记目录',
    )
  await restoreSession(resumePath)
  requestAnimationFrame(() => document.body.classList.add('ready'))
}
