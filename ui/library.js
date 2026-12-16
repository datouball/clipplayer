'use strict'

async function jumpToNote(note) {
  if (!(await flush())) return
  const path = await invoke('note_target', { id: note.id })
  if (!path) return libraryHealth(note)
  return open(path, note.timestamp_ms / 1000, true)
}

async function openNote(page, id) {
  filter = { text: '', path: '', tag: '', filter: '' }
  return go(page, id)
}

function noteMenu(note, book) {
  const entries = []
  if (note) {
    const id = note.id
    const active = () => (book && current?.id === id ? current : note)
    async function saved(fn) {
      if (await flush()) await fn(active())
    }
    const exportFile = (bundle) =>
      saved(async () => {
        const file = await invoke('export_note', { id, bundle })
        toast('已导出到 ' + file, 6000)
      })
    entries.push(
      choice('编辑笔记', () => openNote('book', id)),
      choice('前往卡片工作台', () => openNote('studio', id)),
      choice('回到影片　' + note.timestamp_display, () => jumpToNote(note)),
      choice('复制原句', () => copyText(active().quote), !!active().quote),
      choice(active().favorite ? '取消收藏' : '收藏', () =>
        saved(async (n) => {
          const updated = await invoke('save', {
            note: { ...n, favorite: !n.favorite },
          })
          if (current?.id === id) current = updated
          await refreshNotes(current?.id)
        }),
      ),
      {
        text: '导出笔记',
        items: [
          choice('Markdown 文件', () => exportFile(false)),
          choice('笔记与素材 ZIP', () => exportFile(true)),
          choice('制作 PNG 卡片…', () => openNote('studio', id)),
        ],
      },
      choice('在文件夹中显示', () => invoke('reveal_note', { id })),
      choice('更改保存位置…', () => saved((n) => moveNoteDialog(n))),
      choice('重新定位原片…', () => saved((n) => libraryHealth(n))),
      choice(
        duet.ids.has(id) ? '共看同步中，退出后可删除' : '删除到回收站',
        () =>
          saved(async (n) => {
            await invoke('trash_note', { id, rev: n.rev })
            if (current?.id === id) current = null
            await refreshNotes(current?.id)
            toast('已移入回收站，可在笔记本恢复')
          }),
        !duet.ids.has(id) && !busy,
      ),
      null,
    )
  }
  if (book) entries.push(choice('重建索引', reindex))
  else
    entries.push(
      choice(
        '在当前位置创建笔记　' + cfg.config.keys.mark,
        () => makeNote(),
        p.loaded,
      ),
      choice('查看全部笔记', () => openNote('book')),
    )
  entries.push(
    choice('打开笔记目录', () => invoke('folder')),
    choice('回收站…', showTrash),
  )
  return contextMenu(entries)
}

async function refreshNotes(id) {
  await refreshRail()
  if (view === 'book') await loadBook(id)
}

async function showTrash() {
  if (!(await flush())) return
  // The native video is a separate window above the WebView. A modal belongs
  // on the notebook or settings page, never behind that surface.
  if (view === 'player' && !(await go('book'))) return
  const root = cfg.root
  const list = await invoke('deleted_notes')
  if (root !== cfg.root || !['settings', 'book'].includes(view) || $('#trash'))
    return
  const dialog = document.createElement('dialog')
  dialog.id = 'trash'
  dialog.setAttribute('aria-labelledby', 'trashTitle')
  dialog.innerHTML =
    '<div class="stack"><div class="row"><h2 id="trashTitle" class="grow">回收站</h2><button aria-label="关闭" id="closeTrash">' +
    icon('x') +
    '</button></div><small>恢复后，笔记会回到原影片目录。原视频、截图和原声一直保留在原处。</small>' +
    '<div class="scroll">' +
    (list
      .map(
        (n, i) =>
          '<div class="row trashRow"><div class="grow"><p>' +
          esc(n.quote || '待补充原句') +
          '</p><small>' +
          esc(n.media_title + ' · ' + n.timestamp_display) +
          '</small></div><button class="secondary" data-restore="' +
          i +
          '">恢复</button></div>',
      )
      .join('') || '<div class="empty muted">回收站为空</div>') +
    '</div><p id="restoreError" role="alert" hidden></p></div>'
  document.body.append(dialog)
  dialog.onclose = () => dialog.remove()
  bind('#closeTrash', () => dialog.close())
  dialog.onclick = async (e) => {
    const button = e.target.closest('[data-restore]')
    if (!button || button.disabled) return
    const { id, rev } = list[Number(button.dataset.restore)]
    button.disabled = true
    try {
      await invoke('restore_note', { id, rev })
      dialog.close()
      if (view === 'book') filter = { text: '', path: '', tag: '', filter: '' }
      await refreshNotes(id)
      toast('笔记已恢复')
    } catch (error) {
      button.disabled = false
      if (!dialog.isConnected) return toast(error)
      $('#restoreError').hidden = false
      $('#restoreError').textContent = String(error)
    }
  }
  dialog.showModal()
}
