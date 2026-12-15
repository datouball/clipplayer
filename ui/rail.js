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
  tracks = false
  pane = name
  if (name !== 'chat') localStorage.setItem('pane', name)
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
  $('#queueButton').classList.toggle('chosen', rail && selected === 'queue')
  $('.toolbar [data-act=panel]').setAttribute(
    'aria-expanded',
    String(rail && !full),
  )
  $('.toolbar [data-act=tracks]').classList.toggle('chosen', tracks)
  if (rail && selected === 'cues') loadCues()
  if (rail && selected === 'queue') renderQueue()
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
  const files = paths.filter((path) => !subtitleFile.test(path))
  if (!files.length) return open(paths[0])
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

function renderQueue() {
  const list = $('#videos')
  const counts = new Map()
  for (const path of queue) {
    const name = basename(path)
    counts.set(name, (counts.get(name) || 0) + 1)
  }
  const label = (path) => {
    const name = basename(path)
    if (counts.get(name) === 1) return esc(name)
    return esc(name) + '<small>' + esc(path.slice(0, -name.length)) + '</small>'
  }
  list.innerHTML =
    queue
      .map(
        (path, i) =>
          '<div class="row filmRow' +
          (p.path === path ? ' playing' : '') +
          '">' +
          '<button class="film" data-index="' +
          i +
          '" title="' +
          esc(path) +
          '"><span>' +
          (p.path === path ? icon('play') : String(i + 1).padStart(2, '0')) +
          '</span><span>' +
          label(path) +
          '</span></button>' +
          '<button data-remove="' +
          i +
          '" title="从列表移除" aria-label="从列表移除 ' +
          esc(basename(path)) +
          '">' +
          icon('x') +
          '</button></div>',
      )
      .join('') || '<div class="empty">拖入视频，或点击下方「添加视频」</div>'
  $('#clearQueue').disabled = !queue.length
  list.querySelector('.playing')?.scrollIntoView({ block: 'nearest' })
}

function resetCues() {
  cueRequest = null
  cues = []
  highlighted = -1
  $('#sentences').replaceChildren()
}

function cueMessage(message) {
  const label = document.createElement('div')
  label.textContent = message
  label.className = 'empty'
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
  resetCues()
  const request = { path: p.path, sid: p.sid }
  cueRequest = request
  cueMessage('正在读取字幕…')
  try {
    const data = await invoke('subtitles', request)
    if (cueRequest !== request) return
    if (!data.length) return cueMessage('当前轨道没有可显示的文本字幕')
    cues = data
    const list = $('#sentences')
    list.innerHTML = cues
      .map(
        (c, i) =>
          '<button class="cue" title="点击跳转，右键创建笔记" data-cue="' +
          i +
          '"><time>' +
          clock(cueTime(c)) +
          '</time><span>' +
          esc(c.text) +
          '</span></button>',
      )
      .join('')
    list.scrollTop = 0
    syncCue(true)
  } catch {
    if (cueRequest !== request) return
    cueRequest = null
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
    list.children[i].firstElementChild.textContent = clock(cueTime(c))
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
  if (follow && active) active.scrollIntoView({ block: 'nearest' })
}

function setLight(light) {
  document.body.classList.toggle('day', light)
  const scheme = $('#scheme')
  scheme.title = light ? '切换到深色模式' : '切换到浅色模式'
  scheme.setAttribute('aria-label', scheme.title)
  setIcon(scheme, light ? 'moon' : 'sun')
  window.__TAURI__.window.getCurrentWindow().setTheme(light ? 'light' : 'dark')
  localStorage.setItem('scheme', light ? 'day' : 'night')
}

function initRail() {
  $('#autoFolder').checked = localStorage.getItem('autoFolder') !== 'off'
  $('#autoFolder').onchange = (e) => setAutoFolder(e.target.checked)
  $('#advance').checked = localStorage.getItem('advance') !== 'off'
  $('#advance').onchange = (e) =>
    localStorage.setItem('advance', e.target.checked ? 'on' : 'off')
  setLight(localStorage.getItem('scheme') === 'day')
  bind('#scheme', () => setLight(!document.body.classList.contains('day')))
  for (const b of $$('[data-pane]')) b.onclick = () => showPane(b.dataset.pane)
  bind('#queueButton', () =>
    rail && !tracks && !full && pane === 'queue'
      ? action('panel')
      : showPane('queue'),
  )
  bind('#append', async () => openFiles(await invoke('choose_videos'), true))
  bind('#clearQueue', () => {
    queue = []
    positions.clear()
    updateTransport()
    saveSession()
    renderQueue()
  })
  bind('#videos', (e) => {
    const b = e.target.closest('button')
    if (!b) return
    if (b.hasAttribute('data-remove')) {
      queue.splice(+b.dataset.remove, 1)
      updateTransport()
      saveSession()
      return renderQueue()
    }
    const path = queue[+b.dataset.index]
    if (path === p.path && p.loaded) return action('toggle')
    return open(path)
  })
  bind('#sentences', (e) => {
    const b = e.target.closest('[data-cue]')
    if (b) return ctl('seek', cueTime(cues[b.dataset.cue]))
  })
  $('#follow').classList.add('chosen')
  bind('#follow', () => {
    follow = !follow
    $('#follow').classList.toggle('chosen', follow)
    syncCue(true)
  })
}
