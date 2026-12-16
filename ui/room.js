'use strict'

const duet = {
  phase: 'idle',
  host: false,
  wan: false,
  unread: 0,
  ids: new Set(),
}

function syncRoomPane() {
  const visible = pane === 'chat' && !tracks
  $('#watchPanel').hidden = !visible
  if (visible && rail && !full && view === 'player') duet.unread = 0
  for (const b of $$('#duet b,#chatTab b')) {
    b.hidden = !duet.unread
    b.textContent = Math.min(duet.unread, 99)
  }
  const live = duet.phase !== 'idle',
    connected = duet.phase === 'connected'
  $('#duet').classList.toggle('online', connected)
  $('#duet span').textContent = connected
    ? '共看中'
    : live
      ? '等待连接'
      : '一起看'
  $('#roomSetup').hidden = live
  $('#roomLive').hidden = !live
  $('#invitation').hidden = duet.phase !== 'waiting'
  $('#conversation').hidden = !connected
  $('#roomStatus').textContent = connected
    ? duet.host
      ? '双人共看 · 房主'
      : '双人共看 · 成员'
    : duet.phase === 'waiting'
      ? '等待对方加入'
      : '正在连接…'
  $('#leaveRoom').textContent = connected ? '退出' : '取消'
}
function mode(wan) {
  duet.wan = wan
  $('#lan').classList.toggle('current', !wan)
  $('#wan').classList.toggle('current', wan)
  $('#networkHelp').textContent = wan
    ? '使用 iroh 公共中继协助连接，可转发加密消息。双方的影片都留在本地。'
    : '适合同一 Wi-Fi 或可互通的虚拟局域网，无需公共中继。'
}
async function startRoom(create) {
  const code = create ? '' : $('#roomCode').value.trim()
  if (!create && !code) return toast('请粘贴邀请口令')
  if (!p.loaded) return toast('请先打开本地视频，或与对方都点击「播放示例」')
  if (duet.phase !== 'idle') return
  duet.phase = 'connecting'
  duet.host = create
  $('#netStatus').textContent = duet.wan ? '异地连接' : '局域网'
  syncRoomPane()
  try {
    await invoke('room_start', { code, wan: duet.wan })
  } catch (e) {
    duet.phase = 'idle'
    syncRoomPane()
    toast(e, 4500)
  }
}
function appendChat(text, ms, kind) {
  const el = document.createElement('div'),
    log = $('#chatLog')
  const nearEnd = log.scrollHeight - log.scrollTop - log.clientHeight < 70
  el.className = 'bubble ' + kind
  if (kind === 'system') el.textContent = text
  else {
    const skip = document.createElement('button')
    skip.textContent =
      (kind === 'mine' ? '我' : kind === 'clip' ? '共享台词' : '对方') +
      ' · ' +
      clock(ms / 1000)
    skip.title = '双方跳转至这条消息的时间点'
    skip.onclick = () => ctl('seek', ms / 1000)
    const body = document.createElement('p')
    body.textContent = text
    el.append(skip, body)
  }
  log.append(el)
  while (log.childElementCount > 500) log.firstElementChild.remove()
  if (nearEnd || kind === 'mine') log.scrollTop = log.scrollHeight
  if (kind === 'other' || kind === 'clip') {
    duet.unread++
    syncRoomPane()
    if (full) toast('共看 · ' + text.slice(0, 45), 2400)
  }
}
function renderSharing() {
  const area = $('#shareEditor')
  if (!area || !current) return
  const available = duet.phase === 'connected' && current.media_path === p.path
  const shared = available && duet.ids.has(current.id)
  area.hidden = !available && !current.shared_comment
  const button = $('#shareOne')
  button.hidden = !available
  button.textContent = shared ? '已同步' : '分享本条'
  button.disabled = shared
  $('#shareHint').textContent = shared
    ? '双方可编辑原句、翻译、词语、校对状态、标签和共看笔记。个人笔记仅自己可见。'
    : available
      ? '点「分享本条」后同步本条内容，不包含个人笔记和媒体文件。'
      : '当前仅保存在本地。'
  button.onclick = async () => {
    if (!(await flush())) return
    const id = current.id
    await invoke('room_share', { id })
    duet.ids.add(id)
    renderSharing()
    toast('已分享这条笔记')
  }
}
async function roomEvent(data) {
  switch (data.type) {
    case 'waiting':
      duet.phase = 'waiting'
      $('#ticket').value = data.code
      break
    case 'connected':
      duet.phase = 'connected'
      duet.host = data.host
      duet.unread = 0
      duet.ids.clear()
      $('#ticket').value = ''
      $('#roomCode').value = ''
      $('#chatLog').replaceChildren()
      $('#netStatus').textContent = '已连接 · 加密传输'
      appendChat(
        '视频已匹配。双方都可控制播放，点击消息时间可一起回看。聊天只在本次共看中保留。',
        0,
        'system',
      )
      toast('已连接，按空格一起播放')
      renderSharing()
      break
    case 'latency':
      $('#netStatus').textContent =
        (data.relay ? '中继' : '直连') + ' · ' + data.ms + ' ms'
      return
    case 'left':
      duet.phase = 'idle'
      duet.ids.clear()
      duet.unread = 0
      $('#ticket').value = ''
      $('#message').value = ''
      $('#chatLog').replaceChildren()
      toast(data.reason, 5000)
      renderSharing()
      await refreshRail()
      break
    case 'chat':
      appendChat(data.text, data.ms, 'other')
      return
    case 'shared':
      duet.ids.add(data.id)
      renderSharing()
      return
    case 'edit': {
      const n = data.note
      duet.ids.add(n.id)
      if (data.new)
        appendChat(n.quote || '新增笔记，等待补充原句', n.timestamp_ms, 'clip')
      if (data.conflict)
        toast('双方同时修改，已保留房主版本和一份「共看冲突副本」', 6000)
      if (view === 'player') await refreshRail()
      else if (current?.id === n.id) {
        if (dirty || saving) {
          toast('对方刚修改了这条笔记，请先保留你的编辑内容')
          return
        }
        await changed(n)
      } else if (view === 'book') {
        if (!current) await loadBook(n.id)
        else await search()
      }
      renderSharing()
      return
    }
  }
  syncRoomPane()
}
async function initRoom() {
  await listen('room', (e) => roomEvent(e.payload))
  bind('#duet', () => showPane('chat'))
  bind('#lan', () => mode(false))
  bind('#wan', () => mode(true))
  mode(false)
  bind('#copyRoom', async () => {
    await invoke('room_copy')
    toast('邀请口令已复制')
  })
  bind('#leaveRoom', () => invoke('room_leave'))
  bind('#createRoom', () => startRoom(true))
  bind('#joinRoom', () => startRoom(false))
  $('#roomCode').oninput = (e) => {
    const v = e.target.value.trim()
    if (v.startsWith('CP1-L-')) mode(false)
    if (v.startsWith('CP1-W-')) mode(true)
  }
  const message = $('#message')
  message.onkeydown = (e) => {
    if (e.key === 'Escape' && !e.isComposing) message.blur()
    if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) {
      e.preventDefault()
      if (!e.repeat) $('#composer').requestSubmit()
    }
  }
  $('#composer').onsubmit = async (e) => {
    e.preventDefault()
    const text = message.value.trim()
    if (!text) return
    message.value = ''
    message.focus()
    try {
      const ms = await invoke('room_chat', { text })
      appendChat(text, ms, 'mine')
    } catch (e) {
      message.value = text
      toast(e)
    }
  }
}
