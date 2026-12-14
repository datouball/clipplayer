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
  if (p.loaded) {
    entries.push(
      menuItem('toggle', p.eof ? '重新播放' : p.pause ? '播放' : '暂停'),
      menuItem('prevVideo', '上一集', !!adjacentVideo(-1)),
      menuItem('nextVideo', '下一集', !!adjacentVideo(1)),
      {
        text: '播放速度　' + p.speed + '×',
        items: [0.25, 0.5, 0.75, 1, 1.25, 1.5, 1.75, 2, 2.5, 3, 4].map((rate) =>
          menuItem('rate:' + rate, rate + '×', true, p.speed === rate),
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
        ].map((k) => menuItem(k, keyNames[k])),
      },
      menuItem('repeat', p.looped ? '停止复读' : '单句复读'),
      menuItem('mute', p.mute ? '取消静音' : '静音'),
      null,
      {
        text: '字幕时间　' + delayLabel(),
        items: [-1, -0.5, -0.1, 0, 0.1, 0.5, 1].map((step) =>
          menuItem(
            'delay:' + step,
            step
              ? (step < 0 ? '提前 ' : '延后 ') + Math.abs(step) + ' 秒'
              : '重置',
          ),
        ),
      },
      menuItem('sub', p.visible ? '隐藏字幕' : '显示字幕'),
      menuItem('tracks', '音轨与字幕…'),
      menuItem('subtitle', '加载外挂字幕…'),
      menuItem('mark', '在当前位置创建笔记'),
      menuItem('screenshot', '保存截图'),
      null,
    )
  }
  entries.push(
    menuItem('open', '打开视频…'),
    menuItem('queue', '播放列表'),
    menuItem('cues', '字幕轨'),
    menuItem('notes', '笔记'),
    menuItem('full', full ? '退出全屏' : '全屏'),
    menuItem('settings', '设置与快捷键…'),
  )
  return invoke('popup', { entries })
}

async function initMenus() {
  let selection
  await listen('video-context', () => {
    if (view === 'player') return playbackMenu()
  })
  await listen('player-action', ({ payload }) => {
    const [op, value] = payload.split(':')
    if (op === 'rate') return ctl('speed', value)
    if (op === 'delay') return adjustDelay(Number(value))
    if (op === 'cueNote' || op === 'cueSeek') {
      if (!selection || selection.request !== cueRequest)
        return toast('字幕已变更，请重新选择')
      const { request, cue } = selection
      if (op === 'cueSeek') return ctl('seek', cueTime(cue))
      return makeNote({ ...request, start: cue.start, text: cue.text })
    }
    return action(op)
  })
  $('#player').oncontextmenu = (e) => {
    const row = e.target.closest('[data-cue]')
    if (row) {
      e.preventDefault()
      const cue = cues[row.dataset.cue]
      selection = { request: cueRequest, cue }
      return invoke('popup', {
        entries: [
          menuItem('cueNote', '创建笔记　' + clock(cueTime(cue))),
          menuItem('cueSeek', '跳转到这句'),
        ],
      })
    }
    if (e.target.closest('.theater')) {
      e.preventDefault()
      return playbackMenu()
    }
  }
}
