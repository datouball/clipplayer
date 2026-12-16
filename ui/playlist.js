'use strict'

const queueViews = {
  thumbs: '缩略图',
  details: '详细信息',
  compact: '紧凑列表',
}
let queueView = localStorage.getItem('queueView')
if (!Object.hasOwn(queueViews, queueView)) queueView = 'thumbs'
const previews = new Map()
const waiting = new Set()
let previewJobs = 0
let queueObserver
let drawnQueue = null

function suspendPreviews() {
  waiting.clear()
  queueObserver?.disconnect()
  drawnQueue = null
}
function setQueueView(mode) {
  if (!Object.hasOwn(queueViews, mode)) return
  queueView = mode
  localStorage.setItem('queueView', mode)
  renderQueue()
}
function movieSize(bytes) {
  if (!Number.isFinite(bytes)) return ''
  const units = ['B', 'KB', 'MB', 'GB', 'TB']
  let i = 0
  while (bytes >= 1024 && i < units.length - 1) {
    bytes /= 1024
    i++
  }
  return bytes.toFixed(i && bytes < 100 ? 1 : 0) + ' ' + units[i]
}

function updateMovieProgress(row, path, info) {
  const length = info.duration
  const progress = positions.get(path) || 0
  const label = path === p.path ? '进度 ' : '上次 '
  const summary = [
    queueView === 'details' && length ? clock(length) : '',
    movieSize(info.bytes),
    progress >= 1 ? label + clock(progress) : '',
  ]
    .filter(Boolean)
    .join(' · ')
  const meta = row.querySelector('.filmMeta')
  if (meta.textContent !== summary) meta.textContent = summary
  if (length && progress > 0)
    row.style.setProperty(
      '--seen',
      Math.min(100, (progress * 100) / length) + '%',
    )
  else row.style.removeProperty('--seen')
}

// A seek or a playback checkpoint should not rebuild rows, reload images or
// scroll a user who is browsing a different part of the list.
function refreshPlayingRow(path) {
  if (drawnQueue?.path !== path || !drawnQueue.playing) return
  const { row, info } = drawnQueue.playing
  if (queue[+row.dataset.film] === path) updateMovieProgress(row, path, info)
}

function showMovieInfo(row, info) {
  const path = queue[+row.dataset.film]
  const img = row.querySelector('img')
  if (img && info.image) {
    img.src = info.image
    img.hidden = false
  }
  const time = row.querySelector('time')
  if (time && info.duration)
    time.textContent = clock(info.duration).replace(/^00:/, '')
  if (path === drawnQueue?.path) drawnQueue.playing = { row, info }
  updateMovieProgress(row, path, info)
}

// Decode at most two near-viewport covers at once. Ignore rows recycled during a seek or a view change.
async function nextPreview() {
  while (previewJobs < 2 && waiting.size) {
    const row = waiting.values().next().value
    waiting.delete(row)
    if (!row.isConnected || !drawnQueue || queueView === 'compact') continue
    const path = queue[+row.dataset.film]
    const cover = queueView === 'thumbs'
    const cached = previews.get(path)
    if (cached && (cached.attempted || !cover)) {
      showMovieInfo(row, cached)
      continue
    }
    previewJobs++
    invoke('movie_preview', { path, cover })
      .then((info) => {
        if (!previews.get(path)?.attempted || cover) {
          previews.set(path, { ...info, attempted: cover })
          if (previews.size > 128) previews.delete(previews.keys().next().value)
        }
        if (row.isConnected && path === queue[+row.dataset.film])
          showMovieInfo(row, info)
      })
      .catch(() => {
        if (row.isConnected)
          row.querySelector('.filmMeta').textContent = '无法读取文件'
      })
      .finally(() => {
        previewJobs--
        nextPreview()
      })
  }
}
function renderQueue() {
  const list = $('#videos')
  if (
    drawnQueue &&
    drawnQueue.mode === queueView &&
    drawnQueue.path === p.path &&
    drawnQueue.items.length === queue.length &&
    drawnQueue.items.every((path, i) => queue[i] === path)
  )
    return
  suspendPreviews()
  drawnQueue = { items: queue.slice(), path: p.path, mode: queueView }
  list.dataset.view = queueView
  for (const b of $$('#queueModes button')) {
    b.setAttribute('aria-pressed', String(b.dataset.mode === queueView))
  }
  const counts = new Map()
  for (const path of queue) {
    const name = basename(path)
    counts.set(name, (counts.get(name) || 0) + 1)
  }
  list.innerHTML =
    queue
      .map((path, i) => {
        const name = basename(path)
        const playing = path === p.path
        const lead =
          queueView === 'thumbs'
            ? '<span class="filmCover">' +
              icon('film') +
              '<img hidden alt=""><time></time></span>'
            : '<span class="filmIndex">' +
              (playing ? icon('play') : String(i + 1).padStart(2, '0')) +
              '</span>'
        return (
          '<div class="row filmRow' +
          (playing ? ' playing' : '') +
          '" data-film="' +
          i +
          '">' +
          '<button class="film" data-index="' +
          i +
          '" title="' +
          esc(path) +
          '">' +
          lead +
          '<span class="filmInfo"><span class="filmName">' +
          (playing && queueView === 'thumbs' ? icon('play') + ' ' : '') +
          esc(name) +
          '</span>' +
          (counts.get(name) > 1
            ? '<small class="filmPath">' +
              esc(path.slice(0, -name.length)) +
              '</small>'
            : '') +
          (queueView === 'compact' ? '' : '<small class="filmMeta"></small>') +
          '</span></button><button data-remove="' +
          i +
          '" title="从列表移除" aria-label="从列表移除 ' +
          esc(name) +
          '">' +
          icon('x') +
          '</button></div>'
        )
      })
      .join('') || '<div class="empty">拖入视频，或点击下方「添加视频」</div>'
  $('#clearQueue').disabled = !queue.length
  list.querySelector('.playing')?.scrollIntoView({ block: 'nearest' })
  if (queueView !== 'compact') {
    for (const row of list.querySelectorAll('.filmRow'))
      queueObserver.observe(row)
  }
}
function changeQueue() {
  updateTransport()
  saveSession()
  renderQueue()
}
function removeVideo(path) {
  const i = queue.indexOf(path)
  if (i < 0) return
  queue.splice(i, 1)
  changeQueue()
}
function reorderVideo(path, offset) {
  const i = queue.indexOf(path)
  if (i < 0 || !queue[i + offset]) return
  queue.splice(i, 1)
  queue.splice(i + offset, 0, path)
  changeQueue()
  $('#videos').children[i + offset]?.scrollIntoView({ block: 'nearest' })
}
function playVideo(path) {
  if (path === p.path && p.loaded) return action('toggle')
  return open(path)
}
function initPlaylist() {
  queueObserver = new IntersectionObserver(
    (entries) => {
      for (const { target, isIntersecting } of entries) {
        if (isIntersecting) waiting.add(target)
        else waiting.delete(target)
      }
      nextPreview()
    },
    { root: $('#videos'), rootMargin: '130px' },
  )
  for (const b of $$('#queueModes button'))
    b.onclick = () => setQueueView(b.dataset.mode)
  bind('#clearQueue', () => {
    if (!queue.length || !confirm('清空播放列表？视频文件会保留在原目录。'))
      return
    queue = []
    positions.clear()
    changeQueue()
  })
  bind('#videos', (e) => {
    const b = e.target.closest('button')
    if (!b) return
    if (b.hasAttribute('data-remove'))
      return removeVideo(queue[+b.dataset.remove])
    return playVideo(queue[+b.dataset.index])
  })
}
