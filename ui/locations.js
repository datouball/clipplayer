'use strict'

async function associateVideo(path) {
  pMedia = null
  try {
    const result = await invoke('associate_video', { path })
    if (path !== p.path) return
    pMedia = { path, hash: result.hash }
    if (result.conflict || result.ambiguous)
      toast('原片与笔记不完全匹配，请在笔记本中检查资源与重新关联。', 6500)
    else if (result.fixed) toast('已重新关联 ' + result.fixed + ' 条笔记')
    if (result.folders || result.fixed) await loadTerms()
  } catch (e) {
    if (path === p.path) toast('关联本地笔记时遇到问题。' + e, 6000)
  }
}
let pMedia = null

async function openMarkdown(path) {
  if (!(await flush())) return
  const n = await invoke('open_markdown', { path })
  if (await invoke('note_target', { id: n.id })) {
    await open(n.media_path, n.timestamp_ms / 1000, true)
    await showPane('notes')
  } else {
    await openNote('book', n.id)
    toast(
      '原片不在原位置。可检查资源与重新关联，笔记和已有素材仍可使用。',
      5500,
    )
  }
}

function fileDialog(title, body) {
  const dialog = document.createElement('dialog')
  dialog.className = 'fileDialog'
  dialog.innerHTML = `<div class="row"><h2 class="grow">${esc(title)}</h2><button title="关闭" aria-label="关闭">${icon('x')}</button></div>
    <div class="fileBody scroll">${body}</div><p class="fileMessage" role="status"></p>`
  dialog.querySelector('button').onclick = () => dialog.close()
  dialog.onclose = () => dialog.remove()
  document.body.append(dialog)
  dialog.showModal()
  return dialog
}

function sourceLabel(movie, items) {
  const samePath = items.some(
    (m) => m.path === movie.path && m.fingerprint !== movie.fingerprint,
  )
  if (!samePath) return esc(movie.path)
  const marker = movie.fingerprint
    ? '指纹 ' + movie.fingerprint.slice(0, 8)
    : '旧笔记，无指纹'
  return esc(movie.path) + '　' + esc(marker)
}

async function moveNoteDialog(note) {
  if (view === 'player' && !(await go('book', note.id))) return
  const dialog = fileDialog(
    '更改保存位置',
    `<p>${esc(note.media_title)}　${esc(note.timestamp_display)}</p>
    <p>移动这条笔记和它的素材。原位置保留 Markdown 备份（.bak）和原有素材，其他笔记不受影响。</p>
    <label>保存到<select id="moveLocation">${options(
      [
        ['video', '视频所在文件夹'],
        ['custom', '自选文件夹'],
        ['vault', '当前笔记本'],
      ],
      cfg.config.prefs.noteLocation,
    )}</select></label>
    <div id="moveCustom" class="row"><input id="moveFolder" class="grow" type="text" aria-label="选择文件夹" value="${esc(cfg.config.prefs.noteFolder)}"><button id="browseMove" class="secondary">浏览…</button></div>
    <div class="row right"><button id="showNoteFile">查看原位置</button><button id="commitMove" class="primary">移动笔记</button></div>`,
  )
  const mode = $('#moveLocation')
  mode.onchange = () => ($('#moveCustom').hidden = mode.value !== 'custom')
  mode.onchange()
  bind('#browseMove', async () => {
    const path = await invoke('choose', { kind: 'vault' })
    if (path && dialog.open) $('#moveFolder').value = path
  })
  bind('#showNoteFile', () => invoke('reveal_note', { id: note.id }))
  bind('#commitMove', async (e) => {
    const button = e.currentTarget
    button.disabled = true
    try {
      const location = mode.value,
        folder = $('#moveFolder').value.trim()
      const dir = await invoke('store_note_at', {
        id: note.id,
        rev: note.rev,
        location,
        folder,
      })
      dialog.close()
      await refreshNotes(note.id)
      toast('笔记保存在 ' + dir, 5500)
    } catch (e) {
      dialog.querySelector('.fileMessage').textContent = String(e)
      button.disabled = false
    }
  })
}

async function libraryHealth(focus) {
  if (!(await flush())) return
  if (view === 'player' && !(await go('book', focus?.id))) return
  const dialog = fileDialog(
    '检查资源与重新关联',
    '正在检查视频、笔记、剧照、音频和外挂字幕…',
  )
  const body = dialog.querySelector('.fileBody')
  const status = dialog.querySelector('.fileMessage')
  try {
    const health = await invoke('library_health')
    if (!dialog.open) return
    const videos = health.videos.sort(
      (a, b) => Number(!!b.problem) - Number(!!a.problem),
    )
    const issues = [
      ...health.offline.map((s) => '外部文件夹不可用 · ' + s),
      ...health.skipped.map((s) => '无法索引 · ' + s),
      ...health.damaged.map(
        (d) =>
          d.title +
          ' · ' +
          d.time +
          ' · ' +
          d.items.join('、') +
          ' 缺失或不可用',
      ),
    ]
    body.innerHTML = `<p>共 ${health.notes} 条笔记，${health.missing} 部影片需要定位，${health.damaged.length} 条笔记缺少素材。</p>
      ${issues.length ? `<details><summary>查看 ${issues.length} 项资源问题</summary>${issues.map((s) => `<small>${esc(s)}</small>`).join('')}</details>` : ''}
      <h3>批量替换影片目录</h3>
      <select id="oldDirectory" aria-label="原影片目录">${options([['', '全部原目录'], ...health.dirs.map((d) => [d, d])], '')}</select>
      <div class="row"><input type="text" class="grow" id="newDirectory" placeholder="新影片目录" aria-label="新影片目录"><button class="secondary" id="pickNewDir">浏览…</button><button class="primary" id="scanDir">查找匹配</button></div>
      <small>按文件大小、名称、时长和采样指纹比对，先预览再更新。不会移动视频文件。</small>
      <h3>逐部定位</h3>
      <div class="fileList">${videos
        .map(
          (
            v,
            i,
          ) => `<div class="row ${v.path === focus?.media_path && v.fingerprint === focus.media_fingerprint ? 'highlight' : ''}">
        <div class="grow"><b>${sourceLabel(v, videos)}</b><small>${v.count} 条笔记　${v.problem || '原片可用'}</small></div>
        <button class="secondary" data-locate="${i}">重新定位</button></div>`,
        )
        .join('')}</div>`
    body.querySelector('.highlight')?.scrollIntoView({ block: 'nearest' })
    const search = async (path, single) => {
      if (!path) return
      status.textContent = '正在匹配本地影片…'
      body.inert = true
      try {
        const source = single ? null : $('#oldDirectory').value || null
        const items = await invoke('find_movies', {
          path,
          source,
          single: single || null,
        })
        if (!dialog.open) return
        status.textContent = items.length
          ? ''
          : '没有找到匹配的影片，可逐部重新定位。'
        if (items.length) previewMatches(dialog, items, focus)
      } catch (e) {
        status.textContent = String(e)
      } finally {
        body.inert = false
      }
    }
    bind('#pickNewDir', async () => {
      const dir = await invoke('choose', { kind: 'vault' })
      if (dir && dialog.open) $('#newDirectory').value = dir
    })
    bind('#scanDir', () => search($('#newDirectory').value.trim()))
    for (const b of $$('[data-locate]'))
      b.onclick = async () => {
        const file = await invoke('choose', { kind: 'movie' })
        if (file && dialog.open) await search(file, videos[+b.dataset.locate])
      }
  } catch (e) {
    body.textContent = String(e)
  }
}

function previewMatches(parent, items, focus) {
  const sources = items.map((c) => c.old)
  const dialog = fileDialog(
    '确认要关联的影片',
    `<p>勾选后将更新对应笔记的原片路径和学习记录。指纹不同时请核对影片内容和时长，剪辑版本可能存在时间差。</p>
    <div class="fileList">${items
      .map(
        (
          c,
          i,
        ) => `<label class="row"><input type="checkbox" data-match="${i}" ${c.exact ? 'checked' : ''}>
      <div class="grow"><small>${sourceLabel(c.old, sources)}</small><b>→ ${esc(c.new)}</b>
      <small>${esc(c.reason)}　${c.duration ? clock(c.duration / 1000) : ''}　${c.count} 条笔记</small></div></label>`,
      )
      .join('')}</div>
      <div class="row right"><button class="primary" id="commitMatch">更新所选笔记</button></div>`,
  )
  for (const b of $$('[data-match]'))
    b.onchange = () => {
      if (b.checked)
        for (const s of $$('[data-match]')) {
          const source = sources[+s.dataset.match],
            chosen = sources[+b.dataset.match]
          if (
            s !== b &&
            source.path === chosen.path &&
            source.fingerprint === chosen.fingerprint
          )
            s.checked = false
        }
    }
  const status = dialog.querySelector('.fileMessage')
  bind('#commitMatch', async (e) => {
    const choices = $$('[data-match]:checked').map(
      (b) => items[+b.dataset.match],
    )
    if (!choices.length) {
      status.textContent = '请先勾选要更新的影片。'
      return
    }
    const button = e.currentTarget
    button.disabled = true
    try {
      await flushStudy()
      const result = await invoke('relink_movies', { root: cfg.root, choices })
      if (result.updated) {
        queue = [...new Set(queue.map((s) => result.moves[s] || s))]
        for (const [before, after] of Object.entries(result.moves)) {
          if (positions.has(before)) positions.set(after, positions.get(before))
          if (before !== after) positions.delete(before)
          if (filter.path === before) filter.path = after
        }
        saveSession()
        await refreshNotes(current?.id)
        if (view === 'reports')
          await loadReports(result.moves[focus?.media_path])
      }
      dialog.close()
      parent.close()
      toast(
        '已更新 ' + result.updated + ' 条笔记。' + result.issues.join('；'),
        6500,
      )
    } catch (error) {
      status.textContent = String(error)
      button.disabled = false
    }
  })
}
