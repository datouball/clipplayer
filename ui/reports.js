'use strict'

let pendingStudy = {},
  failedStudy = [],
  studyWrite = Promise.resolve(),
  lastSample = 0,
  lastRecord = 0
let studyTerms = new Set(),
  activeLine = null,
  review = null,
  skipViewSample = false
const notePoint = (n) => n.sentence_start_ms ?? n.timestamp_ms
const episodeName = (path) => basename(path).replace(/\.[^.]+$/, '')
const termList = (n) => (n.flashcards || []).map((c) => termKey(c.term))
// The Rust relinker moves exactly this entry in learning.json on a path change.
const episodeKey = (path, hash) => (hash ? JSON.stringify([path, hash]) : path)
const currentHash = (path) => (pMedia?.path === path ? pMedia.hash : '')
function episodeSource(key) {
  if (key.startsWith('[')) {
    try {
      const [path, hash] = JSON.parse(key)
      if (typeof path === 'string' && typeof hash === 'string')
        return { path, hash }
    } catch {}
  }
  return { path: key, hash: '' }
}
async function loadTerms() {
  const root = cfg.root
  const notes = await invoke('list', { query: {} })
  if (root === cfg.root) studyTerms = new Set(notes.flatMap(termList))
}
function progressFor(path, hash) {
  return (pendingStudy[episodeKey(path, hash)] ??= {
    watched: 0,
    played: {},
    words: Object.create(null),
  })
}
function recordListening(n) {
  const played = progressFor(
    n.media_path,
    n.media_fingerprint || currentHash(n.media_path),
  ).played
  const point = notePoint(n)
  played[point] = (played[point] || 0) + 1
  flushStudy()
}
function trackViewing(prev, next) {
  const now = performance.now(),
    dt = now - lastSample
  lastSample = now
  const step = next.time - prev.time
  const elapsed = (step * 1000) / (prev.speed || 1)
  const jumped = skipViewSample || step < -0.02 || Math.abs(elapsed - dt) > 650
  skipViewSample = false
  if (!next.loaded || !prev.loaded || next.path !== prev.path || jumped)
    activeLine = null
  if (
    !next.loaded ||
    !prev.loaded ||
    prev.pause ||
    next.error ||
    prev.path !== next.path ||
    dt > 2000 ||
    jumped ||
    step <= 0
  ) {
    if (next.pause && !prev.pause) flushStudy()
    return
  }
  const delta = progressFor(next.path, currentHash(next.path))
  // Media positions advance in frames. Taking the minimum on every poll
  // systematically loses time. Allow a small amount of frame jitter.
  delta.watched += Math.round(Math.min(dt + 100, elapsed))
  const t = Math.round((next.time - next.delay) * 1000)
  let lo = 0,
    hi = cues.length
  while (lo < hi) {
    const mid = (lo + hi) >>> 1
    if (cues[mid].start <= t) lo = mid + 1
    else hi = mid
  }
  const c = cues[lo - 1]
  const current = c && c.end > t && cueRequest?.sid === next.sid ? c : null
  if (current && current !== activeLine) {
    const point = Math.max(0, Math.round(current.start + next.delay * 1000))
    delta.played[point] = (delta.played[point] || 0) + 1
    const tokens = termKey(current.en).match(wordPattern) || []
    for (let i = 0; i < tokens.length; i++) {
      let word = ''
      for (let j = i; j < Math.min(i + 8, tokens.length); j++) {
        word += (word ? ' ' : '') + tokens[j]
        if (studyTerms.has(word)) (delta.words[word] ??= []).push(point)
      }
    }
  }
  activeLine = current
  if (now - lastRecord > 10000 || next.pause || next.eof) flushStudy()
}
function flushStudy() {
  lastRecord = performance.now()
  if (Object.keys(pendingStudy).length) {
    failedStudy.push({ root: cfg.root, updates: pendingStudy })
    pendingStudy = {}
  }
  studyWrite = studyWrite.then(async () => {
    while (failedStudy.length) {
      const index = failedStudy.findIndex((item) => item.root === cfg.root)
      if (index < 0) break
      const item = failedStudy[index]
      try {
        await invoke('log_progress', item)
        failedStudy.splice(index, 1)
      } catch (e) {
        toast('学习记录未能保存。' + e)
        break
      }
    }
  })
  return studyWrite
}

function stopReview() {
  if (review?.audio) {
    review.audio.onended = null
    review.audio.pause()
  }
  review = null
  const details = $('#episodeDetails')
  if (details) details.hidden = false
}
function groupEpisodes(notes, history, playing) {
  const versions = new Map(),
    episodes = new Map(),
    first = new Map()
  const sources = Object.entries(history)
    .sort((a, b) => b[1].updated - a[1].updated)
    .map(([key, data]) => ({ ...episodeSource(key), data }))
  const identify = (path, hash) => {
    if (!hash) return
    if (!versions.has(path)) versions.set(path, new Set())
    versions.get(path).add(hash)
  }
  if (playing) identify(playing.path, playing.hash)
  for (const s of sources) identify(s.path, s.hash)
  for (const n of notes) identify(n.media_path, n.media_fingerprint)
  function episode(path, hash) {
    // A legacy note has no fingerprint. Attach it by path only if unambiguous.
    const known = versions.get(path)
    if (!hash && known?.size === 1) hash = known.values().next().value
    const key = episodeKey(path, hash)
    if (!episodes.has(key))
      episodes.set(key, {
        key,
        path,
        hash,
        notes: [],
        name: episodeName(path),
        data: { watched: 0, played: {}, words: Object.create(null) },
      })
    return episodes.get(key)
  }
  if (playing) episode(playing.path, playing.hash)
  for (const { path, hash, data } of sources) {
    const merged = episode(path, hash).data
    merged.watched += data.watched
    for (const [pos, num] of Object.entries(data.played))
      merged.played[pos] = (merged.played[pos] || 0) + num
    for (const [term, times] of Object.entries(data.words))
      merged.words[term] = [
        ...new Set([...(merged.words[term] || []), ...times]),
      ]
  }
  for (const n of notes) {
    const row = episode(n.media_path, n.media_fingerprint)
    row.notes.push(n)
    for (const card of n.flashcards || []) {
      const term = termKey(card.term)
      const when = Date.parse(card.created_at || n.created_at) || 0
      if (!first.has(term) || when <= first.get(term).when)
        first.set(term, { key: row.key, when })
    }
  }
  const rows = [...episodes.values()]
  for (const row of rows) {
    if (versions.get(row.path)?.size > 1)
      row.name += ' · ' + (row.hash ? row.hash.slice(0, 8) : '旧笔记')
  }
  return { rows, first }
}
function reportData(episode, first) {
  const { data, key } = episode
  const selected = episode.notes.sort((a, b) => a.timestamp_ms - b.timestamp_ms)
  const terms = [...new Set(selected.flatMap(termList))]
  const learned = terms.filter((t) => first.get(t)?.key === key)
  const repeated = Object.entries(data.words).filter(
    ([term, times]) =>
      first.has(term) &&
      (times.length > 1 ||
        first.get(term).key !== key ||
        selected.some(
          (n) =>
            termList(n).includes(term) && times.some((t) => t !== notePoint(n)),
        )),
  )
  const loops = Object.entries(data.played)
    .filter(([, v]) => v >= 2)
    .sort((a, b) => b[1] - a[1])
  return { data, selected, terms, learned, repeated, loops }
}
function watched(ms) {
  const seconds = Math.round(ms / 1000)
  return seconds < 60
    ? seconds + ' 秒'
    : Math.floor(seconds / 60) + ' 分 ' + (seconds % 60) + ' 秒'
}

async function loadReports(preferred) {
  stopReview()
  await flushStudy()
  const [history, notes] = await Promise.all([
    invoke('episode_history'),
    invoke('list', { query: {} }),
  ])
  if (view !== 'reports') return
  const root = $('#reports')
  const { rows: episodes, first } = groupEpisodes(
    notes,
    history,
    p.loaded ? { path: p.path, hash: currentHash(p.path) } : null,
  )
  if (!episodes.length) {
    root.innerHTML = `<section class="panel grow"><div class="empty">${icon('audio-lines')}<h2>学习报告</h2><p>播放本地视频后，在这里查看每集观看时长、收藏和回听记录。</p><button class="primary">去播放器</button></div></section>`
    root.querySelector('button').onclick = () => go('player')
    return
  }
  const episode =
    episodes.find((e) => e.key === preferred) ||
    episodes.find((e) => e.path === preferred) ||
    episodes[0]
  const { path } = episode
  const { data, selected, learned, repeated, loops } = reportData(
    episode,
    first,
  )
  const audio = selected.filter((n) => n.audio_clip)
  const rows = selected
    .filter((n) => n.quote)
    .flatMap((n) =>
      n.flashcards?.length
        ? n.flashcards.map((c) => ({ n, card: resolveCard(n, c) }))
        : [{ n }],
    )
  const metric = (name, value) =>
    `<div><small>${name}</small><strong>${esc(value)}</strong></div>`
  root.innerHTML = `<aside class="panel reportIndex"><div class="panehead row"><h2>学习报告</h2></div><div class="notes">
    ${episodes
      .map(
        (
          s,
          i,
        ) => `<button data-episode="${i}" class="item ${s === episode ? 'current' : ''}" title="${esc(s.path)}">
      <div class="grow"><p>${esc(s.name)}</p><small>${watched(s.data.watched)}　·　${s.notes.length} 句</small></div></button>`,
      )
      .join('')}
    </div></aside>
    <section class="panel grow"><div class="panehead row"><h2 class="grow" title="${esc(path)}">${esc(episode.name)}</h2>
      <button id="hearEpisode" class="secondary" ${audio.length ? '' : 'disabled'}>${icon('audio-lines')}回听本集收藏</button>
      <button id="reviewEpisode" class="primary" ${rows.length ? '' : 'disabled'}>${icon('circle-play')}开始复习</button></div>
      <div class="scroll reportBody">
        <div class="metrics">${metric('观看时长', watched(data.watched))}${metric('收藏台词', selected.length + ' 句')}${metric('新增词语', learned.length + ' 个')}${metric('重复遇到的生词', repeated.length + ' 个')}${metric('反复回听', loops.length + ' 段')}</div>
        <div id="session" hidden></div>
        <div id="episodeDetails">
        ${learned.length ? `<h3>本集新增</h3><p class="reportTerms">${learned.map(esc).join('　·　')}</p>` : ''}
        ${repeated.length ? `<h3>再次遇到</h3><p class="reportTerms">${repeated.map(([w]) => esc(w)).join('　·　')}</p>` : ''}
        ${loops.length ? `<h3>反复回听</h3><div class="line">${loops.map(([pos, n]) => `<button data-listen-at="${Number(pos)}" class="secondary">${icon('play')}${clock(pos / 1000)} · ${n} 次</button>`).join('')}</div>` : ''}
        <h3>本集收藏</h3>
        ${
          selected
            .map(
              (
                n,
                i,
              ) => `<div class="row reportRow"><button data-jump-to="${i}" class="current" title="跳到原片">${clock(n.timestamp_ms / 1000)}</button>
          <div class="grow">${esc(n.quote || '待补充原句')}<small>${esc(n.translation)}</small></div>
          ${n.audio_clip ? `<button data-clip="${i}" title="回听原声">${icon('volume-2')}</button>` : ''}
          <button data-edit-note="${i}" title="查看笔记">${icon('book-open')}</button></div>`,
            )
            .join('') ||
          `<p>播放时按 ${esc(cfg.config.keys.mark)} 收藏台词，就能回听或复习。</p>`
        }
        <small class="reportFoot">观看时长按实际播放时间累计。新增词语取自本集首次收藏的闪卡。重复遇到按不同字幕位置计算，回听统计播放两次及以上的片段。</small>
        </div>
      </div>
    </section>`
  for (const b of $$('[data-episode]'))
    b.onclick = () => loadReports(episodes[+b.dataset.episode].key)
  for (const b of $$('[data-edit-note]'))
    b.onclick = () => openNote('book', selected[+b.dataset.editNote].id)
  for (const b of $$('[data-jump-to]'))
    b.onclick = () => jumpToNote(selected[+b.dataset.jumpTo])
  for (const b of $$('[data-listen-at]'))
    b.onclick = async () => {
      const note = selected.find((n) => n.media_fingerprint) || selected[0]
      if (note && !(await invoke('note_target', { id: note.id })))
        return libraryHealth(note)
      return open(path, +b.dataset.listenAt / 1000, false)
    }
  for (const b of $$('[data-clip]'))
    b.onclick = () => listenEpisode([selected[+b.dataset.clip]])
  bind('#hearEpisode', () => listenEpisode(audio))
  bind('#reviewEpisode', () => reviewEpisode(rows))
}

async function playOriginal(session, n) {
  const index = session.index
  const src = await invoke('asset', { id: n.id, kind: 'audio' })
  if (!src || session !== review || session.index !== index) return false
  const player = new Audio(src)
  session.audio?.pause()
  session.audio = player
  await player.play()
  if (session !== review || session.index !== index) {
    player.pause()
    return false
  }
  recordListening(n)
  return true
}
function reviewBox() {
  stopReview()
  const box = $('#session')
  box.hidden = false
  box.closest('.scroll').scrollTop = 0
  return box
}
function listenEpisode(notes) {
  const box = reviewBox()
  const session = (review = { index: 0 })
  async function next() {
    if (session !== review) return
    session.audio?.pause()
    while (session.index < notes.length) {
      const n = notes[session.index]
      box.innerHTML = `<div class="row"><small>原声回听　${session.index + 1} / ${notes.length}</small><span class="grow"></span><button id="pauseClips">暂停</button><button id="nextClip">下一句</button><button id="endClips">结束</button></div>
        <p>${esc(n.quote)}</p><small>${esc(n.translation)}</small>`
      bind('#endClips', () => {
        stopReview()
        box.hidden = true
      })
      const index = session.index
      $('#nextClip').disabled = $('#pauseClips').disabled = true
      const ok = await playOriginal(session, n).catch(() => false)
      if (session !== review || session.index !== index) return
      if (!ok) {
        session.index++
        toast('这段原声不可用，已跳过')
        continue
      }
      $('#nextClip').disabled = $('#pauseClips').disabled = false
      session.audio.onended = () => {
        session.index++
        next()
      }
      bind('#nextClip', session.audio.onended)
      bind('#pauseClips', async () => {
        const a = session.audio
        if (a.paused) await a.play()
        else a.pause()
        $('#pauseClips').textContent = a.paused ? '继续' : '暂停'
      })
      return
    }
    stopReview()
    box.textContent = '本集回听结束'
  }
  next()
}
function reviewEpisode(rows) {
  const box = reviewBox()
  $('#episodeDetails').hidden = true
  const session = (review = { queue: [...rows], done: 0, index: 0 })
  function draw() {
    session.index++
    session.audio?.pause()
    if (!session.queue.length) {
      stopReview()
      box.textContent = '本集复习完成，共 ' + session.done + ' 项。'
      return
    }
    const { n, card } = session.queue[0]
    const question = card
      ? card.before + ' ______ ' + card.after
      : n.translation ||
        (n.audio_clip
          ? '播放原声，试着复述这句台词。'
          : n.quote.replace(/[a-zA-Z]{3,}/, '______'))
    const answer = card ? card.term + '　' + card.meaning : n.quote
    box.innerHTML = `<div class="row"><small>本集复习　已完成 ${session.done} / ${rows.length}</small><span class="grow"></span>
      ${n.audio_clip ? '<button id="hearReview">播放原声</button>' : ''}<button id="endClips">结束</button></div>
      <p>${esc(question)}</p><button class="primary" id="revealAnswer">显示答案</button>
      <div id="answer" hidden><p>${esc(answer)}</p><small>${esc(card ? exampleOf(card) : n.translation)}</small>
        ${card && card.translation ? `<small>${esc(card.translation)}</small>` : ''}
        <div class="line"><button class="secondary" id="again">再来一次</button><button class="primary" id="remember">记住了</button></div></div>`
    bind('#revealAnswer', () => {
      $('#answer').hidden = false
      $('#revealAnswer').hidden = true
    })
    bind('#again', () => {
      session.queue.push(session.queue.shift())
      draw()
    })
    bind('#remember', () => {
      session.queue.shift()
      session.done++
      draw()
    })
    bind('#endClips', () => {
      stopReview()
      box.hidden = true
    })
    if ($('#hearReview'))
      bind('#hearReview', async () => {
        const index = session.index
        const ok = await playOriginal(session, n).catch(() => false)
        if (!ok && review === session && session.index === index)
          toast('这段原声不可用，请检查笔记素材')
      })
  }
  draw()
}
