'use strict'

let queue = []
const positions = new Map()
let lastSaved = 0
let storageWarning = false
const fileOrder = new Intl.Collator('zh-CN', {
  numeric: true,
  sensitivity: 'base',
})
const subtitleFile = /\.(srt|ass|ssa|vtt|sup|sub)$/i
let cueRequest = null
let cues = []
let highlighted = -1
let follow = true

async function showPane(name) {
  if (view !== 'player' && !(await go('player'))) return
  if (full) await toggleFull()
  rail = true
  tracks = name === 'tracks'
  localStorage.setItem('trackPanel', tracks ? 'open' : 'closed')
  if (!tracks) {
    pane = name
    if (name !== 'chat') localStorage.setItem('pane', name)
  }
  renderRail()
  if (name === 'chat') $('#chatLog').scrollTop = $('#chatLog').scrollHeight
}

function updatePanes() {
  localStorage.setItem('rail', rail ? 'open' : 'closed')
  document.body.classList.toggle(
    'compact',
    !rail && p.loaded && view === 'player',
  )
  const selected = tracks ? 'tracks' : pane
  for (const b of $$('[data-pane]')) {
    const on = b.dataset.pane === selected
    b.classList.toggle('active', on)
    b.setAttribute('aria-pressed', String(on))
  }
  $('#cuePanel').hidden = selected !== 'cues'
  $('#queuePanel').hidden = selected !== 'queue'
  $('#railbody').hidden = !tracks && selected !== 'notes'
  $('#queueButton').classList.toggle(
    'chosen',
    rail && !full && selected === 'queue',
  )
  $('.toolbar [data-act=tracks]').classList.toggle(
    'chosen',
    rail && !full && tracks,
  )
  if (selected !== 'cues' || !rail || full) closeLookup(false)
  loadCues()
  if (rail && !full && view === 'player' && selected === 'queue') renderQueue()
  else suspendPreviews()
}

function setAutoFolder(enabled) {
  $('#autoFolder').checked = enabled
  localStorage.setItem('autoFolder', enabled ? 'on' : 'off')
}

function adjacentVideo(step) {
  const i = queue.indexOf(p.path)
  if (i >= 0) return queue[i + step]
}

function updateTransport() {
  $('[data-act=prevVideo]').disabled = !adjacentVideo(-1)
  $('[data-act=nextVideo]').disabled = !adjacentVideo(1)
}

function saveSession(state = p) {
  if (
    state.loaded &&
    !state.error &&
    state.path &&
    Number.isFinite(state.time)
  ) {
    positions.set(state.path, state.eof ? 0 : Math.max(0, state.time))
    refreshPlayingRow(state.path)
  }
  const current = queue.includes(state.path) ? state.path : queue[0]
  lastSaved = performance.now()
  try {
    localStorage.setItem(
      'playlist',
      JSON.stringify({
        current,
        items: queue.map((path) => [path, positions.get(path) || 0]),
      }),
    )
  } catch {
    if (!storageWarning) toast('本机存储空间不足，无法保存播放列表和进度')
    storageWarning = true
  }
}

function readSession() {
  try {
    const saved = JSON.parse(localStorage.getItem('playlist'))
    for (const [path, time] of saved?.items || []) {
      if (typeof path === 'string' && path)
        positions.set(path, Number.isFinite(time) && time > 0 ? time : 0)
    }
    queue = [...positions.keys()]
    return queue.includes(saved?.current) ? saved.current : queue[0]
  } catch {
    positions.clear()
    toast('上次的播放列表无法读取，请重新打开视频')
  }
}

async function restoreSession(path) {
  // A WebView reload leaves the native player running.
  if (p.path) {
    updateTransport()
    return refreshRail()
  }
  if (cfg.initial) return openFiles([cfg.initial])
  if (!path) return
  // Use the exact saved order, including any manual removals.
  try {
    await open(path, cfg.config.prefs.resume ? positions.get(path) : 0, true)
  } catch (error) {
    await showPane('queue')
    toast('上次的视频无法打开，请从列表选择其他视频。' + error)
  }
}

async function openFiles(paths, append = false) {
  if (!paths.length) return
  if (/\.md$/i.test(paths[0])) return openMarkdown(paths[0])
  const files = paths.filter((path) => !subtitleFile.test(path))
  if (!files.length) {
    if (paths.length > 1 && p.loaded)
      pendingPair = { path: paths[1], manual: true }
    try {
      return await open(paths[0])
    } catch (error) {
      pendingPair = null
      throw error
    }
  }
  if (!append && view !== 'player' && !(await go('player'))) return
  if (!append && files.length === 1 && $('#autoFolder').checked) {
    let folder
    try {
      folder = await invoke('siblings', { path: files[0] })
      folder.sort((a, b) => fileOrder.compare(basename(a), basename(b)))
    } catch {
      toast('无法读取同文件夹的视频，仅打开所选文件')
    }
    return open(files[0], undefined, false, folder || files)
  }
  const next = [...new Set([...queue, ...files])]
  if (!append || !p.path) await open(files[0], undefined, false, next)
  else {
    queue = next
    saveSession()
    updateTransport()
  }
  if (files.length > 1 || append) await showPane('queue')
}

function resetCues() {
  closeLookup(false)
  resetPair()
  cueRequest = null
  cues = []
  highlighted = -1
  $('#sentences').replaceChildren()
}

function cueMessage(message) {
  const label = document.createElement('div')
  label.textContent = message
  label.className = 'empty'
  if (p.loaded && !cues.length && message !== '正在读取字幕…') {
    const b = document.createElement('button')
    b.className = 'secondary'
    b.id = 'transcribeHere'
    b.innerHTML = icon('mic') + '本地识别并收藏'
    b.onclick = () => makeNote(null, {}, true)
    label.append(b)
  }
  $('#sentences').replaceChildren(label)
}

async function loadCues() {
  const track = p.tracks.find((t) => t.kind === 'sub' && t.id === p.sid)
  if (!p.loaded || !track) {
    resetCues()
    return cueMessage(
      !p.loaded
        ? p.path && !p.error
          ? '正在打开视频…'
          : '打开视频后，在这里查看字幕'
        : '未选择字幕，请选轨或加载外挂字幕',
    )
  }
  if (cueRequest?.path === p.path && cueRequest.sid === p.sid) {
    syncCue(true)
    return
  }
  if (cueRequest) resetCues()
  if (pendingPair) {
    setPair(pendingPair.path, 0)
    pendingPair = null
  }
  const request = {
    path: p.path,
    sid: p.sid,
    second: paired.path,
    offset: paired.offset,
  }
  cueRequest = request
  cueMessage('正在读取字幕…')
  try {
    const data = await invoke('subtitles', request)
    if (cueRequest !== request) return
    if (!data.length) return cueMessage('当前轨道没有可显示的文本字幕')
    cues = data
    renderSentences()
    await applyStudyMode()
  } catch (error) {
    if (cueRequest !== request) return
    if (request.second) {
      toast('第二字幕加载失败，已恢复主字幕。' + error)
      resetCues()
      return loadCues()
    }
    cueMessage(
      '无法读取该轨道的文字。可切换文本字幕轨，或加载 SRT 等外挂字幕。',
    )
  }
}

function cueTime(c) {
  return Math.max(0, c.start / 1000 + p.delay)
}

function updateCueTimes() {
  const list = $('#sentences')
  cues.forEach((c, i) => {
    list.children[i].querySelector('time').textContent = clock(cueTime(c))
  })
  syncCue(true)
}

function syncCue(force = false) {
  if (!cues.length || !rail || tracks || pane !== 'cues' || full || !p.loaded)
    return
  const ms = Math.round((p.time - p.delay) * 1000)
  let lo = 0,
    hi = cues.length
  while (lo < hi) {
    const mid = (lo + hi) >>> 1
    if (cues[mid].start <= ms) lo = mid + 1
    else hi = mid
  }
  const index = lo && cues[lo - 1].end > ms ? lo - 1 : -1
  if (!force && highlighted === index) return
  const list = $('#sentences')
  list.children[highlighted]?.classList.remove('playing')
  highlighted = index
  const active = list.children[index]
  active?.classList.add('playing')
  if (follow && active && !wordPanel && !window.getSelection()?.toString())
    active.scrollIntoView({ block: 'nearest' })
}

function initRail() {
  $('#autoFolder').checked = localStorage.getItem('autoFolder') !== 'off'
  $('#autoFolder').onchange = (e) => setAutoFolder(e.target.checked)
  $('#advance').checked = localStorage.getItem('advance') !== 'off'
  $('#advance').onchange = (e) =>
    localStorage.setItem('advance', e.target.checked ? 'on' : 'off')
  initRailGrip()
  initPlaylist()
  setLight(
    localStorage.getItem('scheme') === 'day',
    localStorage.getItem('palette'),
  )
  bind('#scheme', () => setLight(!document.body.classList.contains('day')))
  for (const b of $$('[data-pane]')) b.onclick = () => showPane(b.dataset.pane)
  bind('#queueButton', () =>
    rail && !tracks && !full && pane === 'queue'
      ? action('panel')
      : showPane('queue'),
  )
  bind('#append', async () => openFiles(await invoke('choose_videos'), true))
  $('#follow').classList.add('chosen')
  bind('#follow', () => {
    follow = !follow
    $('#follow').classList.toggle('chosen', follow)
    syncCue(true)
  })
}

const palettes = { coast: '海岸蓝', grove: '松林绿', amber: '琥珀橙' }

function setLight(light, palette = document.body.dataset.palette) {
  if (!Object.hasOwn(palettes, palette)) palette = 'coast'
  const body = document.body
  const scheme = $('#scheme')
  const animate =
    body.classList.contains('ready') &&
    (body.classList.contains('day') !== light ||
      body.dataset.palette !== palette) &&
    matchMedia('(prefers-reduced-motion: no-preference)').matches
  if (animate) {
    body.classList.add('switching')
    clearTimeout(setLight.end)
    setLight.end = setTimeout(() => body.classList.remove('switching'), 380)
    scheme.animate(
      [
        { transform: 'rotate(-100deg) scale(.65)', opacity: 0.3 },
        { transform: 'rotate(0) scale(1)', opacity: 1 },
      ],
      { duration: 310, easing: 'ease-out' },
    )
  }
  body.dataset.palette = palette
  body.classList.toggle('day', light)
  scheme.title = light ? '切换到深色模式' : '切换到浅色模式'
  scheme.setAttribute('aria-label', scheme.title)
  setIcon(scheme, light ? 'moon' : 'sun')
  window.__TAURI__.window.getCurrentWindow().setTheme(light ? 'light' : 'dark')
  localStorage.setItem('scheme', light ? 'day' : 'night')
  localStorage.setItem('palette', palette)
}
const railMin = 292
const railMax = () =>
  Math.max(railMin, Math.min(720, $('#player').clientWidth - 432))
const clampRail = (size) =>
  Math.max(railMin, Math.min(railMax(), Math.round(size)))
function setRailSize(size) {
  $('#player').style.setProperty(
    '--railWidth',
    size ? Math.max(railMin, size) + 'px' : '',
  )
  updateRailBounds()
}
function updateRailBounds() {
  const grip = $('#railGrip')
  grip.setAttribute('aria-valuemin', railMin)
  grip.setAttribute('aria-valuemax', railMax())
  grip.setAttribute('aria-valuenow', clampRail($('#rail').offsetWidth))
}
let widthWrite = Promise.resolve()
function rememberRail(size) {
  const root = cfg.root
  if (size === cfg.config.prefs.railWidth) return
  cfg.config.prefs.railWidth = size
  widthWrite = widthWrite
    .then(() => invoke('set_rail_width', { root, width: size }))
    .catch(async (error) => {
      if (root !== cfg.root) return
      const saved = (await invoke('info')).config.prefs.railWidth
      cfg.config.prefs.railWidth = saved
      setRailSize(saved)
      toast('未能保存右栏宽度。' + error)
    })
}
function resetRailSize() {
  setRailSize(0)
  rememberRail(0)
}
function initRailGrip() {
  const grip = $('#railGrip')
  let drag
  grip.onpointerdown = (e) => {
    if (e.button !== 0 || drag) return
    grip.setPointerCapture(e.pointerId)
    document.body.classList.add('sizing')
    drag = { id: e.pointerId, x: e.clientX, width: $('#rail').offsetWidth }
  }
  grip.onpointermove = (e) => {
    if (drag?.id !== e.pointerId) return
    drag.size = clampRail(drag.width + drag.x - e.clientX)
    setRailSize(drag.size)
  }
  grip.onlostpointercapture = (e) => {
    if (drag?.id !== e.pointerId) return
    document.body.classList.remove('sizing')
    if (drag.size && drag.size !== drag.width) rememberRail(drag.size)
    drag = null
  }
  grip.ondblclick = resetRailSize
  grip.onkeydown = (e) => {
    const delta = { ArrowLeft: 12, ArrowRight: -12, Home: -720, End: 720 }[
      e.key
    ]
    if (!delta) return
    e.preventDefault()
    const size = clampRail($('#rail').offsetWidth + delta)
    setRailSize(size)
    rememberRail(size)
  }
}
