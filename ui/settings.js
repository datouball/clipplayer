'use strict'

let settingsPage = 'general',
  styleTab = 0,
  settingsDirty = false,
  applying = false,
  recording = false
const localDefaults = {
  autoFolder: true,
  advance: true,
  scheme: 'night',
  palette: 'coast',
}
const currentSettings = () => ({
  ...structuredClone(cfg.config),
  local: {
    autoFolder: $('#autoFolder').checked,
    advance: $('#advance').checked,
    palette: document.body.dataset.palette || 'coast',
    scheme: document.body.classList.contains('day') ? 'day' : 'night',
  },
})
const prefMap = (c, k) =>
  [c.local, c.prefs, c.mpv, c].find((map) => Object.hasOwn(map, k))
function settingsChanged() {
  settingsDirty = true
  $('#apply').disabled = false
  $('#pending').textContent =
    $('#vaultPath').value.trim() === cfg.root
      ? '尚未应用'
      : '切换后，笔记本设置将保存到原目录。'
}
function cancelKey() {
  if (assigned) assigned.el.textContent = assigned.map[assigned.key]
  assigned = null
}
function discardSettings() {
  if (applying) return false
  if (settingsDirty && !confirm('放弃尚未应用的设置？')) return false
  settingsDirty = false
  cancelKey()
  return true
}
function previewSettings(c) {
  const a = c.prefs,
    m = c.mpv
  const samples = $('#palettePreview')
  samples.innerHTML = Object.entries(palettes)
    .map(
      ([key, name]) =>
        '<button type="button" data-palette="' +
        key +
        '" class="schemeSample ' +
        (c.local.scheme === 'day' ? 'day' : '') +
        '" aria-pressed="' +
        (c.local.palette === key) +
        '"><i></i>' +
        name +
        '</button>',
    )
    .join('')
  const box = $('#subPreview'),
    line = box.querySelector('span')
  const color = (k) =>
    a[k] +
    Math.round((a[k + 'Alpha'] * 255) / 100)
      .toString(16)
      .padStart(2, '0')
  const x = (a.alignment - 1) % 3,
    y = Math.floor((a.alignment - 1) / 3)
  box.style.justifyContent = ['start', 'center', 'end'][x]
  box.style.alignItems = ['end', 'center', 'start'][y]
  box.style.padding = [a.top, a.right, a.bottom, a.left]
    .map((v) => Math.min(55, v * 0.35) + 'px')
    .join(' ')
  const outlined = m['sub-border-style'] === 'outline-and-shadow'
  const offset = m['sub-shadow-offset'] * 0.45 + 'px'
  Object.assign(line.style, {
    fontFamily: m['sub-font'],
    fontSize: Math.max(9, m['sub-font-size'] * 0.46) + 'px',
    fontWeight: m['sub-bold'] ? '700' : '400',
    fontStyle: m['sub-italic'] ? 'italic' : 'normal',
    letterSpacing: m['sub-spacing'] * 0.46 + 'px',
    color: color('primary'),
    transform: `rotate(${-a.angle}deg) scale(${a.scaleX / 100},${a.scaleY / 100})`,
    background: outlined ? 'none' : color('shadow'),
    webkitTextStroke: outlined
      ? m['sub-outline-size'] * 0.85 + 'px ' + color('outline')
      : '0',
    textShadow: offset + ' ' + offset + ' ' + color('shadow'),
  })
  line.lang = a.language || 'zh-CN'
  for (const b of $$('[data-align]'))
    b.setAttribute('aria-checked', +b.dataset.align === a.alignment)
  $('#logoPreview').className = 'prefPreview ' + a.logo
  $('#logoPreview').textContent =
    a.logo === 'minimal' ? '打开视频' : a.logoText || document.title
}
async function settings() {
  const engine = await invoke('engine_info').catch(() => ({
    devices: [{ name: 'auto' }],
  }))
  if (view !== 'settings') return
  const c = currentSettings(),
    defaults = { ...cfg.defaults, local: localDefaults }
  const pages = settingsPages(c, engine)
  const names = {},
    parents = {}
  let nav = ''
  for (const [id, name, image, children = []] of categories) {
    names[id] = name
    nav += `<div class="branch" data-group="${id}"><div class="row"><button data-page="${id}">${icon(image)}${name}</button>${children.length ? `<button aria-label="展开或折叠${name}" aria-expanded="true" data-fold="${id}">${icon('chevron-down')}</button>` : ''}</div>`
    for (const [key, text] of children) {
      parents[key] = id
      names[key] = text
      nav += `<button data-page="${key}">${text}</button>`
    }
    nav += '</div>'
  }
  const root = $('#settings')
  root.innerHTML = `<aside class="prefNav"><div class="row"><h2 class="grow">设置</h2><button id="foldAll">全部折叠</button></div><label class="prefSearch">${icon('search')}<input id="prefFind" type="search" aria-label="搜索设置" placeholder="搜索设置"></label><div class="scroll" id="prefList">${nav}<p id="noPrefs" hidden>没有匹配的设置</p></div></aside>
  <div class="prefMain"><div class="prefHeading"><small id="crumb"></small><div class="row"><h2 class="grow" id="prefTitle"></h2><button id="resetPage">${icon('rotate-ccw')}恢复本页默认值</button></div></div>
  <div class="scroll" id="prefBody">${Object.entries(pages)
    .map(
      ([key, content]) =>
        `<article data-section="${key}" hidden>${content}</article>`,
    )
    .join('')}</div>
  <footer class="row"><small class="grow" id="pending"></small><button id="cancelSettings">取消</button><button class="secondary" id="apply" disabled>应用</button><button class="primary" id="okSettings">确定</button></footer></div>`
  settingsDirty = false
  const vaultPath = $('#vaultPath')
  const vaultError = $('#vaultError')
  const changePath = () => vaultPath.value.trim() !== cfg.root
  function pathError(error) {
    vaultError.hidden = !error
    vaultError.textContent = error || ''
    if (!error) return vaultPath.removeAttribute('aria-invalid')
    $('#pending').textContent = '未切换目录，修改尚未保存'
    vaultPath.setAttribute('aria-invalid', 'true')
    search.value = ''
    searchPages()
    show('library')
    vaultPath.focus()
  }
  vaultPath.oninput = () => {
    pathError(null)
    settingsChanged()
  }
  const field = (k) => root.querySelector(`[data-pref="${k}"]`)
  const section = (key) => root.querySelector(`[data-section="${key}"]`)
  field('sub-font').setAttribute('list', 'systemFonts')
  invoke('font_names').then((names) => {
    if (root.contains(search))
      $('#systemFonts').innerHTML = names
        .map((name) => '<option value="' + esc(name) + '"></option>')
        .join('')
  })
  const tabs = ['字体', '位置与边距', '边框', '颜色与透明度', 'Libass']
  const styles = [...section('style').querySelectorAll('section')]
  $('#subPreview').insertAdjacentHTML(
    'afterend',
    `<div class="prefTabs">${tabs.map((name, i) => `<button data-tab="${i}">${name}</button>`).join('')}</div>`,
  )
  function switchTab(index) {
    styleTab = index
    styles.forEach((el, i) => (el.hidden = i !== index))
    for (const el of $$('[data-tab]'))
      el.setAttribute('aria-pressed', +el.dataset.tab === index)
    $('#prefBody').scrollTop = 0
    styles[index].scrollTop = 0
  }
  switchTab(styleTab)
  const search = $('#prefFind')
  function updateFoldLabel() {
    $('#foldAll').textContent = $('[data-fold][aria-expanded=true]')
      ? '全部折叠'
      : '全部展开'
  }
  bind('#foldAll', () => {
    const expand = !$('[data-fold][aria-expanded=true]')
    for (const b of $$('[data-fold]')) b.setAttribute('aria-expanded', expand)
    updateFoldLabel()
  })
  const matches = (el, q) => el.textContent.toLowerCase().includes(q)
  function show(key, scroll = true) {
    cancelKey()
    settingsPage = key
    for (const el of $$('[data-section]'))
      el.hidden = el.dataset.section !== key
    for (const b of $$('[data-page]'))
      b.setAttribute('aria-current', b.dataset.page === key)
    $('#prefTitle').textContent = names[key]
    $('#crumb').textContent = names[parents[key]] || 'Clipplayer'
    $('#resetPage').hidden = key === 'web' || key === 'other'
    const btn = $(`[data-page="${key}"]`)
    btn
      .closest('.branch')
      .querySelector('[data-fold]')
      ?.setAttribute('aria-expanded', 'true')
    updateFoldLabel()
    if (scroll) btn.scrollIntoView({ block: 'nearest' })
    $('#prefBody').scrollTop = 0
    if (key === 'style') styles[styleTab].scrollTop = 0
    const q = search.value.trim().toLowerCase()
    if (q) {
      const hit = [
        ...section(key).querySelectorAll(
          '.prefRow, h3, #keymap .row, .prefHelp',
        ),
      ].find((el) => matches(el, q))
      if (hit) {
        if (key === 'style') switchTab(styles.indexOf(hit.closest('section')))
        hit.scrollIntoView({ block: 'nearest' })
      }
    }
  }
  function searchPages() {
    const q = search.value.trim().toLowerCase()
    $('#foldAll').hidden = !!q
    let first
    for (const branch of $$('.branch')) {
      const parent = branch.dataset.group
      const all = names[parent].toLowerCase().includes(q)
      let found = false
      for (const btn of branch.querySelectorAll('[data-page]')) {
        const key = btn.dataset.page
        const ok =
          all ||
          names[key].toLowerCase().includes(q) ||
          matches(section(key), q)
        if (ok && !first) first = key
        found ||= ok
        btn.hidden = !ok && key !== parent
      }
      branch.hidden = !found
      if (q)
        branch
          .querySelector('[data-fold]')
          ?.setAttribute('aria-expanded', 'true')
    }
    $('#noPrefs').hidden = !!first
    if (first && q) show(first)
    if (!q) show(settingsPage)
  }
  search.oninput = searchPages
  function display(el) {
    const k = el.dataset.pref,
      value = prefMap(c, k)[k]
    if (el.type === 'checkbox') el.checked = value
    else el.value = value
    if (el.type === 'range') {
      el.nextElementSibling.textContent = el.value
      el.style.setProperty(
        '--fill',
        (100 * (+el.value - el.min)) / (el.max - el.min) + '%',
      )
    }
  }
  function mode() {
    if (engine.system) {
      const ds = c.prefs.playbackEngine !== 'mpv'
      const hasLav =
        engine.system.video && engine.system.audio && engine.system.splitter
      for (const option of field('playbackEngine').options) {
        option.disabled =
          option.value !== 'mpv' &&
          (!hasLav || (option.value === 'madvr' && !engine.system.madvr))
      }
      $('#mpvOptions').hidden = ds
      field('lavHwdec').disabled = !ds
      field('directVobSub').disabled = !ds || !engine.system.vobsub
    }
    field('aspect_ratio').disabled = c.template.startsWith('card-')
    $('#customNotes').hidden = c.prefs.noteLocation !== 'custom'
    field('noteFolder').required = c.prefs.noteLocation === 'custom'
    $('#localOpts').hidden = c.asr_mode !== 'local'
    $('#cloudOpts').hidden = c.asr_mode === 'local'
    field('screenshot-jpeg-quality').disabled =
      c.mpv['screenshot-format'] !== 'jpg'
    $('#recordDevice').disabled = recording || !c.prefs.deviceVideo
    $('#stopDevice').hidden = !recording
    $('#captureState').hidden = !$('#captureState').textContent
  }
  function update(k, value) {
    prefMap(c, k)[k] = value
    if (field(k)) display(field(k))
    settingsChanged()
  }
  for (const el of $$('[data-pref]')) {
    const k = el.dataset.pref
    display(el)
    el.oninput = () => {
      const map = prefMap(c, k)
      const value =
        el.type === 'checkbox'
          ? el.checked
          : typeof map[k] === 'number'
            ? Number(el.value)
            : el.value
      map[k] = value
      if (el.type === 'range') display(el)
      if (k.endsWith('Alpha') && c.prefs.linkAlpha) {
        for (const name of ['primary', 'secondary', 'outline', 'shadow'])
          update(
            name + 'Alpha',
            k === 'linkAlpha' ? c.prefs.primaryAlpha : value,
          )
      }
      mode()
      previewSettings(c)
      settingsChanged()
    }
  }
  function reset() {
    cancelKey()
    const page = section(settingsPage)
    for (const el of page.querySelectorAll('[data-pref]')) {
      const k = el.dataset.pref
      update(k, prefMap(defaults, k)[k])
    }
    if (settingsPage === 'style') update('alignment', defaults.prefs.alignment)
    if (settingsPage === 'library') {
      vaultPath.value = cfg.root
      pathError(null)
      settingsChanged()
    }
    if (settingsPage === 'keys') {
      c.keys = structuredClone(defaults.keys)
      for (const el of $$('[data-key]')) el.textContent = c.keys[el.dataset.key]
      settingsChanged()
    }
    mode()
    previewSettings(c)
  }
  root.onclick = (e) => {
    const el = e.target.closest('button')
    if (!el) return
    const d = el.dataset
    if (d.palette) {
      update('palette', d.palette)
      previewSettings(c)
    }
    if (d.page) show(d.page, false)
    if (d.jump) {
      search.value = ''
      searchPages()
      show(d.jump)
    }
    if (d.fold)
      el.setAttribute(
        'aria-expanded',
        el.getAttribute('aria-expanded') !== 'true',
      )
    if (d.fold) updateFoldLabel()
    if (d.align) {
      update('alignment', +d.align)
      previewSettings(c)
    }
    if (d.tab) switchTab(+d.tab)
    if (d.key) {
      cancelKey()
      assigned = { map: c.keys, key: d.key, el }
      el.textContent = '请按键'
    }
  }
  async function apply() {
    cancelKey()
    if (applying) return false
    if (!settingsDirty) return true
    if (!vaultPath.value.trim()) {
      pathError('请填写笔记目录，或点击「浏览」选择文件夹。')
      return false
    }
    if (
      changePath() &&
      duet.phase !== 'idle' &&
      !confirm('切换笔记目录将结束当前共看。继续切换？')
    )
      return false
    const width = field('railWidth')
    if (+width.value > 0 && +width.value < railMin) update('railWidth', railMin)
    const invalid = $$('#settings input').find((el) => !el.checkValidity())
    if (invalid) {
      search.value = ''
      searchPages()
      show(invalid.closest('article').dataset.section)
      const index = styles.indexOf(invalid.closest('section'))
      if (index >= 0) switchTab(index)
      invalid.reportValidity()
      return false
    }
    applying = root.inert = true
    const switched = changePath()
    const aModeBefore = cfg.config.prefs.studyMode
    try {
      const { local, ...config } = c
      await widthWrite
      const changed = JSON.stringify(config) !== JSON.stringify(cfg.config)
      if (switched) {
        try {
          await flushStudy()
          await invoke('switch_vault', {
            path: vaultPath.value.trim(),
            config: changed ? config : null,
          })
        } catch (error) {
          root.inert = false
          pathError(String(error))
          return false
        }
        cfg = await invoke('info')
        if (p.loaded) await associateVideo(p.path)
        current = null
        all = clips = []
        filter = { text: '', path: '', tag: '', filter: '' }
      } else if (changed) {
        await invoke('configure', { config })
        cfg.config = structuredClone(config)
      }
      setAutoFolder(local.autoFolder)
      $('#advance').checked = local.advance
      localStorage.setItem('advance', local.advance ? 'on' : 'off')
      setLight(local.scheme === 'day', local.palette)
      await applyInterface()
      if (switched || cfg.config.prefs.studyMode !== aModeBefore)
        studyMode = cfg.config.prefs.studyMode
      await applyStudyMode()
      titles()
      if (switched) {
        await refreshRail()
        await settings()
        toast(
          cfg.skipped.length
            ? '已切换目录，有 ' + cfg.skipped.length + ' 份文件无法索引'
            : '已切换笔记目录',
        )
      }
      settingsDirty = false
      $('#apply').disabled = true
      $('#pending').textContent = '已应用'
      return true
    } catch (error) {
      toast(error, 5200)
      return false
    } finally {
      applying = root.inert = false
    }
  }
  bind('#resetPage', reset)
  bind('#apply', apply)
  if ($('#reloadOutput'))
    bind('#reloadOutput', async () => {
      if (duet.phase !== 'idle' && !confirm('重新打开影片会结束共看。继续？'))
        return
      if (!(await apply())) return
      const { path, time } = p
      if (duet.phase !== 'idle') await invoke('room_leave')
      await open(path, time, true)
    })
  bind('#cancelSettings', () => {
    if (!applying) {
      settingsDirty = false
      go('player')
    }
  })
  bind('#okSettings', async () => {
    if (await apply()) await go('player')
  })
  bind('#videoTypes', () => update('formats', defaults.prefs.formats))
  bind('#audioTypes', () =>
    update(
      'formats',
      [
        ...new Set([
          ...c.prefs.formats.split(','),
          'mp3',
          'wav',
          'aac',
          'flac',
          'm4a',
          'opus',
          'ogg',
        ]),
      ].join(','),
    ),
  )
  const pick = async (kind, k) => {
    const value = await invoke('choose', { kind })
    if (value) update(k, value)
  }
  bind('#pickShader', () => pick('shader', 'shader'))
  bind('#clearShader', () => update('shader', ''))
  bind('#modelFile', () => pick('model', 'whisper_model'))
  bind('#openRoot', () => invoke('folder'))
  bind('#pickNotes', () => pick('vault', 'noteFolder'))
  bind('#checkFiles', () => libraryHealth())
  bind('#reindex', reindex)
  bind('#deletedNotes', showTrash)
  bind('#changeRoot', async () => {
    const path = await invoke('choose', { kind: 'vault' })
    if (path && vaultPath.isConnected) {
      vaultPath.value = path
      vaultPath.oninput()
    }
  })
  bind('#openDVD', async () => {
    if (
      settingsDirty &&
      (!confirm('应用当前设置并选择 DVD 目录？') || !(await apply()))
    )
      return
    const dir = await invoke('choose', { kind: 'dvd' })
    if (!dir) return
    const files = await invoke('dvd_files', {
      root: dir,
      title: c.prefs.dvdTitle,
    })
    await open(files[0], 0, false, files)
  })
  let url = ''
  async function web(op) {
    url = await invoke('remote', { op })
    if (!root.contains(search)) return
    $('#webStatus').textContent = url || '未启动'
    $('#copyWeb').hidden = !url
    $('#webToggle').textContent = url ? '停止 Web 界面' : '启动 Web 界面'
  }
  bind('#webToggle', () => web(url ? 'stop' : 'start'))
  bind('#copyWeb', async () => {
    await navigator.clipboard.writeText(url)
    toast('已复制本机地址')
  })
  web('status')
  bind('#refreshDevices', async () => {
    const list = await invoke('capture_devices')
    if (!root.contains(search)) return
    for (const [k, type] of [
      ['deviceVideo', 'video'],
      ['deviceAudio', 'audio'],
    ]) {
      const names = list
        .filter((d) => d.kind === type)
        .map((d) => [d.name, d.name])
      field(k).innerHTML = options(
        [['', type === 'video' ? '请选择视频设备' : '不录制声音'], ...names],
        c.prefs[k],
      )
      if (field(k).value !== c.prefs[k]) update(k, '')
    }
    $('#captureState').textContent = list.length
      ? '已刷新设备'
      : '未找到可用的采集设备'
    mode()
  })
  bind('#stopDevice', () => invoke('stop_capture'))
  bind('#recordDevice', async () => {
    if (recording || !field('duration').reportValidity()) return
    const status = $('#captureState')
    recording = true
    document.body.classList.add('recording')
    status.textContent = '正在采集，最多 ' + c.prefs.duration + ' 秒…'
    mode()
    try {
      const file = await invoke('record_device', {
        video: c.prefs.deviceVideo,
        audio: c.prefs.deviceAudio,
        seconds: c.prefs.duration,
      })
      status.textContent = '已保存到 ' + file
      toast(status.textContent)
    } catch (error) {
      status.textContent = String(error)
      toast(error)
    } finally {
      recording = false
      document.body.classList.remove('recording')
      if (root.contains(search)) mode()
      else if (view === 'settings') root.oncaptureend?.()
    }
  })
  root.oncaptureend = mode
  mode()
  previewSettings(c)
  show(settingsPage)
}

async function applyInterface() {
  const a = cfg.config.prefs
  document.body.classList.toggle('keepHeader', a.compactHeader === false)
  setRailSize(a.railWidth)
  $('#player').style.setProperty('--cueSize', a.cueSize + 'px')
  $('#welcome').className = a.logo
  const title = a.logoText || cfg.defaults.prefs.logoText
  const heading = $('.hero h1')
  heading.textContent = title
  if (title === cfg.defaults.prefs.logoText) {
    const [first, second] = title.split('，')
    heading.replaceChildren(first + '，', document.createElement('br'), second)
  }
  revealDeck()
  await invoke('pin_window', { on: a.onTop })
}
let deckTimer
function revealDeck() {
  clearTimeout(deckTimer)
  document.body.classList.remove('deckHidden')
  if (!full || !cfg.config.prefs.hideDeck) return
  const hide = () => {
    if (!full) return
    if (dragging || $('.deck').matches(':active')) {
      deckTimer = setTimeout(hide, 350)
    } else if (p.loaded) {
      document.body.classList.add('deckHidden')
    } else {
      deckTimer = setTimeout(hide, 1000)
    }
  }
  deckTimer = setTimeout(hide, 2100)
}
async function initInput() {
  bind('#stopRecording', () => invoke('stop_capture'))
  let clickTimer
  const run = (op) => {
    if (view === 'player' && p.loaded && op && op !== 'none') return action(op)
  }
  await listen('remote-action', (e) => run(e.payload))
  await listen('video-click', () => {
    const { click, doubleClick } = cfg.config.prefs
    if (doubleClick === 'none') return run(click)
    if (clickTimer) {
      clearTimeout(clickTimer)
      clickTimer = null
      return run(doubleClick)
    }
    clickTimer = setTimeout(() => {
      clickTimer = null
      run(click)
    }, 300)
  })
  await listen('video-middle', () => run(cfg.config.prefs.middle))
  await listen('video-move', () => {
    if (full) revealDeck()
  })
  for (const [i, direction] of ['up', 'down'].entries()) {
    await listen('video-' + direction, () =>
      run(
        {
          volume: ['louder', 'quieter'],
          seek: ['skipAhead', 'skipBack'],
          speed: ['faster', 'slower'],
          cue: ['previous', 'next'],
        }[cfg.config.prefs.wheel]?.[i],
      ),
    )
  }
  for (const type of ['pointermove', 'pointerdown', 'pointerup', 'wheel'])
    document.addEventListener(
      type,
      () => {
        if (full) revealDeck()
      },
      { passive: true },
    )
  window.addEventListener('keydown', (e) => {
    if (
      full &&
      [
        ' ',
        'ArrowLeft',
        'ArrowRight',
        'ArrowUp',
        'ArrowDown',
        'm',
        'M',
      ].includes(e.key)
    )
      revealDeck()
  })
}
