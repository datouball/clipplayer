'use strict'

let capture = null,
  captureTimer,
  clipPlayer,
  preparingMark = false

function hideCapture() {
  clearTimeout(captureTimer)
  capture = null
  $('#captureBar').hidden = true
  $('#captureBar').replaceChildren()
  clipPlayer?.pause()
}
function fadeCapture() {
  clearTimeout(captureTimer)
  if (
    !capture ||
    capture.pending ||
    $('#captureBar').matches(':hover,:focus-within')
  )
    return
  captureTimer = setTimeout(
    hideCapture,
    capture.duplicate || !capture.note.quote ? 12500 : 8000,
  )
}

async function makeNote(cue = null, options = {}, transcribe = false) {
  if (preparingMark) return
  const original = p.path,
    request = cueRequest
  preparingMark = true
  try {
    const { note, duplicate, retry } = await invoke('mark', {
      cue,
      options: { ...options, local_only: transcribe },
    })
    if (original !== p.path || view !== 'player') return
    clipPlayer?.pause()
    capture = { note, duplicate, retry, card: !!options.card, request }
    renderCapture()
    await refreshRail()
    if (transcribe && !note.quote) await recognizeCapture()
    return note
  } finally {
    preparingMark = false
  }
}

function renderCapture() {
  const saved = capture
  if (!saved) return
  const n = saved.note,
    bar = $('#captureBar')
  const i = cues.findIndex(
    (c) => c.start === n.subtitle_ms && c.text === n.subtitle_raw,
  )
  const canEdit = !saved.duplicate && !saved.card && !duet.ids.has(n.id)
  const label = saved.card
    ? '已加入生词本 · 闪卡'
    : saved.duplicate
      ? '这句已收藏'
      : '已收藏台词'
  const button = (id, title, iconName = '') =>
    `<button id="${id}">${iconName ? icon(iconName) : ''}${title}</button>`
  bar.hidden = false
  bar.innerHTML = `<div class="row captureInfo">
    <b>${icon('check')}${label}</b><time>${esc(n.timestamp_display)}</time>
    <span class="grow" title="${esc([n.quote, n.translation].join(' '))}">${esc(n.quote || '未匹配到字幕')}${n.translation ? '　' + esc(n.translation) : ''}</span>
    <button id="closeCapture" aria-label="关闭收藏提示">${icon('x')}</button></div>
    <div class="row captureActions">
    ${saved.duplicate && !saved.card ? button('saveAgain', '再存一份', 'plus') : ''}
    ${canEdit && i > 0 ? button('correctPrev', '上一句', 'arrow-left') : ''}
    ${canEdit && i >= 0 && i + 1 < cues.length ? button('correctNext', '下一句', 'arrow-right') : ''}
    ${!n.quote ? button('localASR', saved.pending ? '识别中…' : '本地语音识别', 'mic') : ''}
    ${n.audio_clip ? button('playSaved', '回听', 'volume-2') : ''}
    ${button('editSaved', '编辑', 'pencil')}
    ${saved.card ? button('viewWord', '查看闪卡') : ''}
    <span class="grow"></span>
    ${canEdit ? button('undoSaved', '撤销', 'rotate-ccw') : ''}</div>`
  bar.onmouseenter = () => clearTimeout(captureTimer)
  bar.onmouseleave = bar.onfocusout = fadeCapture
  bind('#closeCapture', hideCapture)
  bind('#editSaved', () => openNote('book', n.id))
  if ($('#viewWord')) bind('#viewWord', () => go('flashcards', n.id))
  if ($('#playSaved'))
    bind('#playSaved', async () => {
      const src = await invoke('asset', { id: n.id, kind: 'audio' })
      if (!src) return toast('找不到原声文件')
      if (saved !== capture) return
      if (!p.pause) await ctl('pause')
      clipPlayer?.pause()
      clipPlayer = new Audio(src)
      await clipPlayer.play()
      recordListening(n)
    })
  if ($('#saveAgain'))
    bind('#saveAgain', () => {
      if (saved.request !== cueRequest) return toast('字幕轨已切换，请重新选择')
      return makeNote(saved.retry.cue, {
        force: true,
        instant: saved.retry.instant,
      })
    })
  if ($('#localASR')) {
    $('#localASR').disabled = !!saved.pending
    bind('#localASR', recognizeCapture)
  }
  if ($('#undoSaved'))
    bind('#undoSaved', async () => {
      await invoke('trash_note', { id: n.id, rev: n.rev })
      hideCapture()
      await refreshRail()
      toast('已撤销收藏，可在笔记本回收站恢复')
    })
  for (const [id, step] of [
    ['#correctPrev', -1],
    ['#correctNext', 1],
  ]) {
    if ($(id))
      bind(id, () => {
        if (saved.request !== cueRequest)
          return toast('字幕轨已切换，请重新选择')
        return makeNote(activeCue(cues[i + step]), { correct: [n.id, n.rev] })
      })
  }
  fadeCapture()
}

async function recognizeCapture() {
  const saved = capture
  if (!saved || saved.pending) return
  saved.pending = true
  renderCapture()
  try {
    saved.note = await invoke('recognize_local', { id: saved.note.id })
    await refreshRail()
  } catch (e) {
    toast('本地识别未完成。' + e, 6000)
  } finally {
    saved.pending = false
    if (saved === capture) renderCapture()
  }
}
function syncCapture() {
  if (!capture) return
  const fresh = clips.find((c) => c.id === capture.note.id)
  if (fresh && fresh.rev !== capture.note.rev) {
    capture.note = fresh
    renderCapture()
  }
}

function initNoteTools(n) {
  const audio = $('#listen')
  audio.insertAdjacentHTML(
    'beforebegin',
    `<div class="line" id="audioTools">
    ${n.context_clip ? '<button class="secondary chosen" id="sentenceSound">单句原声</button><button class="secondary" id="contextSound">上下文</button>' : ''}
    <button class="secondary" id="trimSound">裁剪原声</button></div>`,
  )
  audio.onplay = () => recordListening(n)
  if (n.context_clip) {
    for (const [id, kind] of [
      ['sentenceSound', 'audio'],
      ['contextSound', 'context'],
    ]) {
      bind('#' + id, async () => {
        const src = await invoke('asset', { id: n.id, kind })
        if (!src) return toast('未找到这段音频')
        audio.src = src
        $('#contextSound').classList.toggle('chosen', kind === 'context')
        $('#sentenceSound').classList.toggle('chosen', kind === 'audio')
        await audio.play()
      })
    }
  }
  bind('#trimSound', async () => {
    if (!(await flush())) return
    const dialog = document.createElement('dialog')
    const start = n.audio_start_ms ?? Math.max(0, n.timestamp_ms - 4000)
    const end =
      n.audio_end_ms ?? Math.min(n.media_duration_ms || Infinity, start + 8000)
    dialog.id = 'trimDialog'
    dialog.innerHTML = `<form class="stack"><h2>裁剪单句原声</h2><p>输入原片中的时间，单位为秒。保留已有上下文，单句最长 120 秒。</p>
      <div class="row"><label>开始<input type="number" min="0" step=".001" id="cutStart" value="${start / 1000}" required></label>
      <label>结束<input type="number" min="0" step=".001" id="cutEnd" value="${end / 1000}" required></label></div>
      <small role="status"></small><div class="row right"><button type="button">取消</button><button class="primary" type="submit">保存并回听</button></div></form>`
    document.body.append(dialog)
    dialog.onclose = () => dialog.remove()
    dialog.querySelector('button').onclick = () => dialog.close()
    dialog.querySelector('form').onsubmit = async (e) => {
      e.preventDefault()
      const submit = dialog.querySelector('[type=submit]')
      submit.disabled = true
      try {
        const input = [$('#cutStart'), $('#cutEnd')].map((el) =>
          Math.round(el.valueAsNumber * 1000),
        )
        const saved = await invoke('process', { id: n.id, op: 'trim', input })
        dialog.close()
        if (current?.id !== n.id || view !== 'book') return
        current = saved
        await displayNote()
        await search()
        const src = await invoke('asset', { id: n.id, kind: 'audio' })
        if (current === saved && src) {
          $('#listen').src = src
          await $('#listen').play()
        }
      } catch (e) {
        dialog.querySelector('small').textContent = String(e)
        submit.disabled = false
      }
    }
    dialog.showModal()
  })
  $('[data-process=ai]').parentElement.insertAdjacentHTML(
    'afterend',
    `<section id="aiHelp" hidden>
    <h3>尚未设置整句翻译服务</h3><p>填写服务地址和模型后即可翻译。离线查词和本地英文识别无需配置翻译服务。</p>
    <div class="line"><button class="secondary" id="setupTranslation">设置翻译服务</button><button id="translationHelp">查看使用说明</button></div>
    <small hidden>已使用本地 Ollama 时，保留默认地址，填写已安装的模型名称。使用兼容接口时填写服务商的 HTTPS 地址和模型名称，密钥从环境变量 CLIPPLAYER_AI_KEY 读取。只有执行翻译时才会发送原句。</small>
    </section>`,
  )
  bind('#setupTranslation', () => openSettingsPage('translation'))
  bind('#translationHelp', () => {
    const el = $('#aiHelp small')
    el.hidden = !el.hidden
  })
  if (n.subtitle_raw) {
    $('#quote').insertAdjacentHTML(
      'afterend',
      `<details class="originalSub"><summary>查看原始字幕</summary><div>${esc(n.subtitle_raw)}</div></details>`,
    )
  } else if (!n.quote) {
    $('[data-process=asr]').insertAdjacentHTML(
      'afterend',
      `<button class="primary" id="editorLocal">本地语音识别</button>`,
    )
    bind('#editorLocal', async () => {
      if (!(await flush())) return
      $('#editorLocal').disabled = true
      try {
        const saved = await invoke('recognize_local', { id: n.id })
        await changed(saved)
      } finally {
        if ($('#editorLocal')) $('#editorLocal').disabled = false
      }
    })
  }
}
