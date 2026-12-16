'use strict'

function delayLabel() {
  const delay = p.delay || 0
  if (!delay) return '同步 · 0.0 秒'
  return (delay > 0 ? '延后 ' : '提前 ') + Math.abs(delay).toFixed(1) + ' 秒'
}

async function adjustDelay(step) {
  if (!p.loaded) return toast('请先打开视频')
  const next = step ? (p.delay + step).toFixed(1) : 0
  await ctl('delay', next)
  toast('字幕时间 · ' + delayLabel(), 1500)
}

const menuItem = (id, text, enabled = true, checked) => ({
  id,
  text,
  enabled,
  checked,
})

function playbackMenu() {
  const entries = []
  const item = (op, text, enabled) => choice(text, () => action(op), enabled)
  if (p.loaded) {
    entries.push(
      item('toggle', p.eof ? '重新播放' : p.pause ? '播放' : '暂停'),
      item('prevVideo', '上一集', !!adjacentVideo(-1)),
      item('nextVideo', '下一集', !!adjacentVideo(1)),
      {
        text: '播放速度　' + p.speed + '×',
        items: [0.25, 0.5, 0.75, 1, 1.25, 1.5, 1.75, 2, 2.5, 3, 4].map((rate) =>
          choice(rate + '×', () => ctl('speed', rate), true, p.speed === rate),
        ),
      },
      {
        text: '定位与逐帧',
        items: [
          'skipBack',
          'skipAhead',
          'previous',
          'next',
          'back',
          'forward',
        ].map((k) => item(k, keyNames[k])),
      },
      item('repeat', p.looped ? '停止复读' : '单句复读'),
      item('mute', p.mute ? '取消静音' : '静音'),
      null,
      delayChoices(),
      item('sub', p.visible ? '隐藏字幕' : '显示字幕'),
      ...trackMenus(),
      ...(!full ? [choice('音轨与字幕面板…', () => showPane('tracks'))] : []),
      item('subtitle', '加载外挂字幕…'),
      item('mark', '在当前位置创建笔记　' + cfg.config.keys.mark),
      item('screenshot', '保存截图'),
      null,
    )
  }
  entries.push(
    item('open', '打开视频…'),
    item('queue', '播放列表'),
    item('cues', '字幕列表'),
    item('notes', '笔记'),
    item('full', full ? '退出全屏' : '全屏'),
    item('settings', '设置与快捷键…'),
  )
  return contextMenu(entries)
}

// Keep paths, notes and chat text local. Native menu IDs identify a single
// opening, so an old event can never act on a later right-click target.
let menuSerial = 0
let menuActions = new Map()
const choice = (text, run, enabled = true, checked) => ({
  text,
  run,
  enabled,
  checked,
})
function contextMenu(entries) {
  menuSerial++
  menuActions = new Map()
  const page = view,
    root = cfg.root
  function nativeItem(item) {
    if (!item) return null
    if (item.items)
      return { text: item.text, items: item.items.map(nativeItem) }
    const id = 'context:' + menuSerial + ':' + menuActions.size
    menuActions.set(
      id,
      item.enabled
        ? () => {
            if (page === view && root === cfg.root) return item.run()
          }
        : null,
    )
    return menuItem(id, item.text, item.enabled, item.checked)
  }
  return invoke('popup', { entries: entries.map(nativeItem) })
}
async function runContext(id) {
  const fn = menuActions.get(id)
  if (!fn) return
  menuActions.clear()
  await fn()
}
async function copyText(value) {
  await invoke('copy_text', { text: value })
  toast('已复制', 1400)
}
function trackName(t) {
  return [t.id, t.lang, t.title || basename(t.external || ''), t.codec]
    .filter(Boolean)
    .join(' · ')
}
function trackChoices(kind, text, key) {
  const path = p.path
  const select = (id) => () =>
    path === p.path ? ctl(key, id) : toast('影片已切换，请重新选择')
  return {
    text,
    items: [
      choice('关闭', select('no'), p.loaded, p[key] === 'no'),
      ...p.tracks
        .filter((t) => t.kind === kind)
        .map((t) =>
          choice(
            trackName(t).replaceAll('&', '&&'),
            select(t.id),
            true,
            t.id === p[key],
          ),
        ),
    ],
  }
}
function trackMenus() {
  return [
    trackChoices('audio', '音轨', 'aid'),
    trackChoices('sub', '字幕轨', 'sid'),
  ]
}
function delayChoices() {
  return {
    text: '字幕时间　' + delayLabel(),
    items: [-1, -0.5, -0.1, 0, 0.1, 0.5, 1].map((step) =>
      choice(
        step ? (step < 0 ? '提前 ' : '延后 ') + Math.abs(step) + ' 秒' : '重置',
        () => adjustDelay(step),
        p.loaded,
      ),
    ),
  }
}
function tracksMenu() {
  return contextMenu([
    ...trackMenus(),
    choice('显示字幕', () => action('sub'), p.loaded, p.visible),
    choice('加载外挂字幕…', () => action('subtitle'), p.loaded),
    delayChoices(),
    null,
    choice('字幕样式…', () => openSettingsPage('style')),
    choice('音频设置…', () => openSettingsPage('switcher')),
    choice('查看字幕列表', () => showPane('cues')),
  ])
}
function cuesMenu(row) {
  const request = cueRequest
  const cue = row && cues[row.dataset.cue]
  const use = (fn) => () => {
    if (
      !request ||
      request !== cueRequest ||
      p.path !== request.path ||
      p.sid !== request.sid
    )
      return toast('字幕已变更，请重新选择')
    return fn()
  }
  return contextMenu([
    ...(cue
      ? [
          choice(
            '创建笔记　' + clock(cueTime(cue)),
            use(() =>
              makeNote({ ...request, start: cue.start, text: cue.text }),
            ),
          ),
          choice(
            '跳转到这句',
            use(() => ctl('seek', cueTime(cue))),
          ),
          choice('复制台词', () => copyText(cue.text)),
          choice('复制台词与时间', () =>
            copyText(clock(cueTime(cue)) + '　' + cue.text),
          ),
          null,
        ]
      : []),
    choice('跟随当前句', () => $('#follow').click(), true, follow),
    choice('音轨与字幕…', () => showPane('tracks')),
    choice('加载外挂字幕…', () => action('subtitle'), p.loaded),
    choice('字幕样式…', () => openSettingsPage('style')),
  ])
}
function playlistMenu(row) {
  const i = row ? Number(row.dataset.film) : -1
  const path = queue[i]
  const playing = path === p.path && p.loaded
  return contextMenu([
    ...(path
      ? [
          choice(playing && !p.pause && !p.eof ? '暂停' : '播放', () =>
            playVideo(path),
          ),
          choice('从头播放', () =>
            path === p.path && p.loaded ? playFromStart() : open(path, 0),
          ),
          choice('在文件夹中显示', () => invoke('reveal_movie', { path })),
          choice('复制文件路径', () => copyText(path)),
          null,
          choice('上移', () => reorderVideo(path, -1), i > 0),
          choice('下移', () => reorderVideo(path, 1), i < queue.length - 1),
          choice('从列表移除', () => removeVideo(path)),
          null,
        ]
      : []),
    {
      text: '视图',
      items: Object.entries(queueViews).map(([key, title]) =>
        choice(title, () => setQueueView(key), true, key === queueView),
      ),
    },
    choice('添加视频…', () => $('#append').click()),
    choice(
      '自动连播',
      () => $('#advance').click(),
      true,
      $('#advance').checked,
    ),
    choice(
      '加入同目录视频',
      () => $('#autoFolder').click(),
      true,
      $('#autoFolder').checked,
    ),
    choice('清空播放列表…', () => $('#clearQueue').click(), !!queue.length),
  ])
}
async function playFromStart() {
  await ctl('seek', 0)
  if (p.pause) await ctl('toggle')
}
function chatMenu(target) {
  const bubble = target.closest('.bubble')
  const body = bubble?.querySelector('p')
  const idle = duet.phase === 'idle'
  const live = duet.phase === 'connected'
  const entries = []
  if (bubble) {
    entries.push(
      choice('复制消息', () => copyText((body || bubble).textContent)),
    )
    if (body)
      entries.push(
        choice('一起跳转到此处', () => {
          if (bubble.isConnected) bubble.querySelector('button').click()
        }),
      )
    entries.push(null)
  }
  if (idle) {
    entries.push(
      choice('局域网', () => mode(false), true, !duet.wan),
      choice('异地连接', () => mode(true), true, duet.wan),
      choice('创建共看', () => startRoom(true), p.loaded),
      choice('输入邀请口令', () => $('#roomCode').focus()),
      choice(
        '加入共看',
        () => startRoom(false),
        !!$('#roomCode').value.trim() && p.loaded,
      ),
    )
  } else {
    if (duet.phase === 'waiting')
      entries.push(choice('复制邀请口令', () => $('#copyRoom').click()))
    if (live)
      entries.push(
        choice('输入消息', () => $('#message').focus()),
        choice('回到最新消息', () => {
          $('#chatLog').scrollTop = $('#chatLog').scrollHeight
        }),
        choice('查看本片笔记', () => showPane('notes')),
      )
    entries.push(
      choice(live ? '退出共看' : '取消连接', () => $('#leaveRoom').click()),
    )
  }
  return contextMenu(entries)
}
function openSettingsPage(key) {
  settingsPage = key
  return go('settings')
}
async function initMenus() {
  document.addEventListener('contextmenu', (e) => {
    if (
      e.defaultPrevented ||
      e.target.closest('textarea,input,select,audio,dialog')
    )
      return
    if (e.target.closest('#book')) {
      e.preventDefault()
      return noteMenu(e.target.closest('#editor') ? current : null, true)
    }
    if (e.target.closest('#settings')) {
      e.preventDefault()
      const section = e.target.closest('[data-page]')
      const reset = $('#resetPage')
      const apply = $('#apply')
      if (!apply) return
      return contextMenu([
        ...(section
          ? [
              choice('打开「' + section.textContent.trim() + '」', () =>
                section.click(),
              ),
            ]
          : []),
        choice('搜索设置', () => $('#prefFind').focus()),
        choice('应用设置', () => apply.click(), !apply.disabled),
        ...(!reset.hidden
          ? [choice('恢复当前页默认值', () => reset.click())]
          : []),
        null,
        choice('笔记目录…', () => $('[data-jump=library]').click()),
        choice('视频输出与解码…', () => $('[data-jump=output]').click()),
        choice('快捷键…', () => $('[data-jump=keys]').click()),
      ])
    }
    if (e.target.closest('#studio,#flashcards')) {
      e.preventDefault()
      return contextMenu([
        choice('打开笔记本', () => go('book')),
        choice('回到播放器', () => go('player')),
        choice('笔记目录…', () => openSettingsPage('library')),
      ])
    }
  })
  await listen('video-context', () => {
    if (view === 'player') return playbackMenu()
  })
  await listen('player-action', ({ payload }) => runContext(payload))
  $('#player').oncontextmenu = (e) => {
    if (e.defaultPrevented || e.target.closest('textarea, input[type=text]'))
      return
    const tab = e.target.closest('[data-pane]')
    if (tab || e.target.closest('.railhead,#railGrip')) {
      e.preventDefault()
      return contextMenu([
        ...$$('[data-pane]').map((b) =>
          choice(
            b.firstChild.textContent.trim(),
            () => showPane(b.dataset.pane),
            true,
            b.classList.contains('active'),
          ),
        ),
        null,
        choice('恢复自适应宽度', resetRailSize),
        choice('收起右栏', () => action('panel')),
      ])
    }
    if (e.target.closest('#rail')) {
      e.preventDefault()
      if (tracks) return tracksMenu()
      if (pane === 'queue') return playlistMenu(e.target.closest('[data-film]'))
      if (pane === 'cues') return cuesMenu(e.target.closest('[data-cue]'))
      if (pane === 'notes') return noteMenu(null, false)
      if (pane === 'chat') return chatMenu(e.target)
    }
    if (e.target.closest('.theater')) {
      e.preventDefault()
      return playbackMenu()
    }
  }
}
