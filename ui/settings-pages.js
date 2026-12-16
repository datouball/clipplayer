'use strict'

const categories = [
  [
    'general',
    '播放器',
    'monitor-play',
    [
      ['interface', '用户界面'],
      ['formats', '格式'],
      ['keys', '按键'],
      ['mouse', '鼠标'],
      ['logo', '标志'],
      ['web', 'Web 界面'],
    ],
  ],
  [
    'playback',
    '回放',
    'circle-play',
    [
      ['dvd', 'DVD'],
      ['output', '输出'],
      ['shaders', '着色器'],
      ['full', '全屏幕'],
      ['sync', '同步渲染器设置'],
      ['capture', '采集'],
    ],
  ],
  [
    'internal',
    '内部滤镜',
    'layers',
    [
      ['switcher', '音频切换器'],
      ['audio', '音频渲染器'],
    ],
  ],
  ['external', '扩展滤镜', 'list-filter'],
  [
    'subs',
    '字幕',
    'captions',
    [
      ['style', '默认样式'],
      ['learning', '双语显示与查词'],
      ['subOther', '其它'],
    ],
  ],
  ['adjust', '调节', 'sliders-horizontal'],
  ['other', '其它', 'squares-exclude'],
  ['advanced', '高级', 'settings-2'],
  [
    'library',
    '笔记与学习',
    'book-open',
    [
      ['cards', '默认卡片'],
      ['speech', '语音与画面识别'],
      ['translation', '翻译与词语解析'],
    ],
  ],
]

function settingsPages(c, engine) {
  const data = { ...c, ...c.prefs, ...c.mpv, ...c.local }
  const row = (title, control, note = '') =>
    `<label class="prefRow"><span>${title}${note ? `<small>${note}</small>` : ''}</span>${control}</label>`
  const check = (k, title, note) =>
    row(
      title,
      `<input type="checkbox" role="switch" data-pref="${k}" ${data[k] ? 'checked' : ''}>`,
      note,
    )
  const input = (k, title, placeholder = '', note = '') =>
    row(
      title,
      `<input type="text" data-pref="${k}" value="${esc(data[k])}" placeholder="${esc(placeholder)}">`,
      note,
    )
  const select = (k, title, items, note) => {
    const list = Array.isArray(items) ? [...items] : Object.entries(items)
    if (!list.some(([key]) => key === data[k]))
      list.push([data[k], data[k] + '（当前值）'])
    return row(
      title,
      `<select data-pref="${k}">${options(list, data[k])}</select>`,
      note,
    )
  }
  const num = (k, title, min, max, step = 1, unit = '', note) =>
    row(
      title,
      `<span class="prefNumber"><input type="number" required min="${min}" max="${max}" step="${step}" data-pref="${k}" value="${esc(data[k])}">${unit}</span>`,
      note,
    )
  const slider = (k, title, min, max, unit = '') =>
    row(
      title,
      `<span class="prefSlider"><input type="range" min="${min}" max="${max}" data-pref="${k}" value="${esc(data[k])}"><output>${esc(data[k])}</output>${unit}</span>`,
    )
  const group = (title, ...rows) =>
    `<section><h3>${title}</h3><div class="prefGroup">${rows.join('')}</div></section>`
  const help = (text) => `<p class="prefHelp">${text}</p>`
  const button = (id, label, name) =>
    `<button class="secondary" id="${id}">${icon(name)}${label}</button>`
  const buttons = (...items) =>
    `<div class="prefActions">${items.join('')}</div>`
  const clickOps = {
    none: '无操作',
    toggle: '播放 / 暂停',
    full: '切换全屏',
    mark: '创建笔记',
    mute: '静音',
    panel: '展开 / 收起右栏',
    sub: '字幕开关',
    screenshot: '保存截图',
  }
  const color = (k, label) =>
    `<div class="prefRow"><label for="color-${k}">${label}</label><div class="prefColor"><input type="color" id="color-${k}" data-pref="${k}" value="${esc(data[k])}"><input type="range" aria-label="${label}不透明度" min="0" max="100" data-pref="${k}Alpha" value="${esc(data[k + 'Alpha'])}"><output>${esc(data[k + 'Alpha'])}</output>%</div></div>`
  const grid = [7, 8, 9, 4, 5, 6, 1, 2, 3]
    .map(
      (pos, i) =>
        `<button role="radio" aria-label="${['左上', '顶部居中', '右上', '左侧居中', '正中', '右侧居中', '左下', '底部居中', '右下'][i]}" data-align="${pos}"></button>`,
    )
    .join('')
  const devices = engine.devices.map(({ name, description }) => [
    name,
    name === 'auto' ? '系统默认设备' : description,
  ])
  const decoder = !p.loaded
    ? ''
    : {
        no: '软件解码',
        avcodec: '软件解码 · avcodec',
        nvdec: 'NVIDIA NVDEC',
        'nvdec-copy': 'NVIDIA NVDEC 回拷',
        d3d11va: 'D3D11VA',
        'd3d11va-copy': 'D3D11VA 回拷',
        'd3d11 cb direct': 'D3D11 回拷',
        'dxva2cb direct': 'DXVA2 回拷',
      }[engine.hwdec] || engine.hwdec
  const title = (key) => {
    const value =
      key === 'hwdec'
        ? decoder
        : key === 'fps' && Number(engine.fps) > 0
          ? +Number(engine.fps).toFixed(3)
          : engine[key]
    return `<span class="prefValue">${esc(value || '—')}</span>`
  }
  const jump = (key, name) =>
    `<button data-jump="${key}">${name}${icon('chevron-right')}</button>`
  const system = engine.system
  const gpuNames =
    system?.gpus.map((g) => g.name).join('、') || '未读取到显卡信息'
  const installed = (key) => (system?.[key] ? '已注册' : '未检测到')
  const active = [engine.backend, engine.vo, decoder]
    .filter(Boolean)
    .join(' · ')
  const backend = system
    ? group(
        '播放内核',
        select('playbackEngine', '下次打开视频时使用', {
          mpv: 'libmpv · 默认',
          lav: 'DirectShow · LAV + EVR',
          madvr: 'DirectShow · LAV + madVR',
        }),
        row(
          '当前输出',
          `<span class="prefValue">${esc(p.loaded ? active : '尚未打开影片')}</span>`,
        ),
        help('本机显卡　' + esc(gpuNames)),
        engine.notice ? help(esc(engine.notice)) : '',
        p.loaded
          ? buttons(
              button('reloadOutput', '应用并重新打开当前影片', 'refresh-cw'),
            )
          : '',
      )
    : ''
  const directShow = system
    ? group(
        'DirectShow · Windows x64',
        select(
          'lavHwdec',
          'LAV Video 硬件解码',
          {
            system: '沿用 LAV 设置',
            none: '仅软件解码',
            d3d11: 'D3D11',
            dxva2: 'DXVA2 回拷',
            cuda: 'NVIDIA CUVID',
          },
          '按本次播放设置，不修改系统级 LAV 配置。',
        ),
        check(
          'directVobSub',
          '使用 DirectVobSub 显示字幕',
          '关闭时，仍可在右栏阅读和记录内封文本字幕。',
        ),
        help(
          '本机组件　' +
            [
              ['splitter', 'LAV Splitter'],
              ['video', 'LAV Video'],
              ['audio', 'LAV Audio'],
              ['madvr', 'madVR'],
              ['vobsub', 'DirectVobSub'],
            ]
              .map(([k, n]) => n + ' ' + installed(k))
              .join('，') +
            '。',
        ),
        help(
          '连接失败会改用 libmpv。EVR 兼容模式需要回读画面，高分辨率下开销较大。DirectShow 使用 DirectSound 输出，截图保存原始视频帧。画面调节、着色器和字幕样式仅对 libmpv 生效。',
        ),
      )
    : ''
  return {
    general:
      group(
        '启动与播放列表',
        check(
          'restore',
          '启动时恢复上次的播放列表',
          '指定视频启动时，优先打开指定文件。',
        ),
        check('resume', '记住每部视频的播放位置'),
        check(
          'autoFolder',
          '单独打开视频时加入同文件夹视频',
          '按文件名中的数字排序，仅扫描当前目录。',
        ),
        check(
          'advance',
          '当前视频结束后自动播放下一项',
          '共看期间不自动切集。',
        ),
      ) +
      group(
        '常用设置',
        jump('interface', '用户界面'),
        jump('keys', '快捷键'),
        jump('style', '字幕默认样式'),
        jump('library', '笔记目录与学习设置'),
      ),
    interface: group(
      '外观',
      select('scheme', '明暗模式', { night: '深色', day: '浅色' }),
      select('palette', '主题配色', palettes),
      '<div id="palettePreview" class="row" aria-label="配色预览"></div>',
      num(
        'railWidth',
        '右栏宽度',
        0,
        720,
        1,
        'px',
        '拖动右栏左边缘调整，双击恢复自适应。0 表示自适应，最小宽度为 292 像素。',
      ),
      num('cueSize', '右栏字幕字号', 12, 26, 1, 'px'),
      check('compactHeader', '播放时收起右栏一并精简顶栏'),
      check('onTop', '窗口始终置顶'),
    ),
    formats:
      group(
        '文件筛选',
        input('formats', '视频扩展名', 'mkv,mp4,avi', '用英文逗号分隔。'),
        help(
          '用于打开文件窗口和同目录扫描。仍可通过「所有文件」打开其它格式。',
        ),
        buttons(
          button('videoTypes', '常见视频', 'film'),
          button('audioTypes', '加入常见音频', 'audio-lines'),
        ),
      ) +
      group(
        '外挂字幕',
        help(
          '支持拖入或通过字幕菜单选择 SRT、ASS、SSA、VTT、SUP 和 SUB 文件。',
        ),
        jump('subs', '自动加载与语言偏好'),
      ),
    keys: group(
      '播放快捷键',
      help('点击键位后按新组合键。按 Esc 取消录入。'),
      `<div id="keymap">${Object.entries(keyNames)
        .map(
          ([k, label]) =>
            `<div class="row"><span class="grow">${label}</span><button class="secondary" data-key="${k}">${esc(c.keys[k])}</button></div>`,
        )
        .join('')}</div>`,
    ),
    mouse: group(
      '视频画面 · Windows',
      select('click', '单击左键', clickOps),
      select('doubleClick', '双击左键', clickOps),
      select('middle', '单击中键', clickOps),
      select('wheel', '滚轮上下', {
        none: '无操作',
        volume: '调节音量',
        seek: '快进 / 快退',
        speed: '调节倍速',
        cue: '上一句 / 下一句',
      }),
      help('右键打开播放菜单。快进和音量步长可在「回放」中调整。'),
    ),
    logo: group(
      '未打开视频时的画面',
      select('logo', '背景', {
        dusk: '海岸暮色',
        plain: '纯黑',
        minimal: '仅显示打开按钮',
      }),
      input('logoText', '欢迎标题', cfg.defaults.prefs.logoText),
      `<div id="logoPreview" class="prefPreview"></div>`,
    ),
    web: group(
      '浏览器遥控',
      help(
        '仅允许这台电脑上的浏览器访问。启动后打开临时地址，即可控制播放、快进、音量、字幕和全屏。关闭程序后地址失效。',
      ),
      `<div id="webStatus" class="prefHelp"></div>`,
      buttons(
        button('webToggle', '启动 Web 界面', 'monitor-play'),
        button('copyWeb', '复制地址', 'copy'),
      ),
    ),
    playback:
      group(
        '操作步长',
        num('skip', '快进 / 快退', 1, 300, 1, '秒'),
        num('volStep', '音量增减', 1, 50, 1, '%'),
      ) +
      group(
        '画面',
        select('video-aspect-override', '宽高比', {
          '-2': '视频原始比例',
          '16:9': '16∶9',
          '4:3': '4∶3',
          2.35: '2.35∶1',
          '1:1': '1∶1',
        }),
        select('video-rotate', '顺时针旋转', {
          0: '不旋转',
          90: '90°',
          180: '180°',
          270: '270°',
        }),
        jump('output', '视频输出与解码'),
      ),
    dvd: group(
      'DVD 视频目录',
      num(
        'dvdTitle',
        '标题集编号',
        0,
        99,
        1,
        '',
        '0 表示自动选择文件总大小最大的标题集。',
      ),
      check('stretch-dvd-subs', '按视频宽高比拉伸 DVD 字幕'),
      help(
        '选择光盘根目录或 VIDEO_TS 文件夹。按顺序加入未加密的 VTS 分段，开启连播可自动衔接。当前播放库不支持光盘交互菜单。',
      ),
      buttons(button('openDVD', '选择目录并播放', 'folder-open')),
    ),
    output:
      backend +
      '<div id="mpvOptions">' +
      group(
        'libmpv · 渲染与解码',
        select('vo', '视频渲染器', {
          'gpu-next,gpu': '自动 · 优先 GPU Next',
          'gpu-next': 'GPU Next',
          gpu: 'GPU',
        }),
        select('hwdec', '硬件解码', {
          'auto-safe': '自动兼容',
          auto: '自动',
          nvdec: 'NVIDIA NVDEC',
          'nvdec-copy': 'NVIDIA NVDEC 回拷',
          d3d11va: 'D3D11VA',
          'd3d11va-copy': 'D3D11VA 回拷',
          'auto-copy': '自动回拷',
          'dxva2-copy': 'DXVA2 回拷',
          no: '仅软件解码',
        }),
        select('tone-mapping', 'HDR 色调映射', {
          auto: '自动',
          clip: '裁切',
          mobius: 'Mobius',
          reinhard: 'Reinhard',
          hable: 'Hable',
          'bt.2390': 'BT.2390',
        }),
        help(
          'NVIDIA 显卡可选 NVDEC 或 NVDEC 回拷。实际解码取决于显卡、驱动和影片格式，可在「高级」查看。' +
            (system?.gpus.length && !system.gpus.some((g) => g.nvidia)
              ? '本机未检测到 NVIDIA 显卡。'
              : ''),
        ),
      ) +
      group('声音', jump('audio', '选择音频输出设备')) +
      '</div>' +
      directShow,
    shaders:
      group(
        '图像处理',
        select('scale', '放大算法', {
          bilinear: '双线性',
          bicubic_fast: '双三次',
          lanczos: 'Lanczos',
          ewa_lanczos: 'EWA Lanczos',
          spline36: 'Spline 36',
        }),
        check('deband', '减少色带'),
      ) +
      group(
        '自定义 GPU 着色器',
        input('shader', 'GLSL 文件', '留空关闭'),
        buttons(
          button('pickShader', '选择文件', 'folder-open'),
          button('clearShader', '移除', 'x'),
        ),
        help('请选择可信的 mpv 格式 .glsl 文件。实际效果取决于显卡和渲染器。'),
      ),
    full: group(
      '全屏播放',
      check(
        'fullscreenOpen',
        '打开视频时自动进入全屏',
        '启动时恢复暂停的视频除外。',
      ),
      check(
        'hideDeck',
        '全屏播放时自动隐藏控制栏',
        '鼠标静止约 2 秒后隐藏，移动鼠标时显示。',
      ),
      help('按 Esc 退出全屏，或在播放画面单击右键打开菜单。'),
    ),
    sync:
      group(
        '时钟与插帧',
        select('video-sync', '同步方式', {
          audio: '以音频为准',
          'display-resample': '显示器同步 · 音频重采样',
          'display-vdrop': '显示器同步 · 丢视频帧',
          'display-tempo': '显示器同步 · 调整音频速度',
        }),
        check('interpolation', '帧间插值', '需选择显示器同步模式。'),
        select('tscale', '时间缩放算法', {
          oversample: '过采样',
          linear: '线性',
          mitchell: 'Mitchell',
          bicubic: '双三次',
        }),
      ) +
      group(
        '允许的速率变化',
        num('video-sync-max-video-change', '视频', 0, 10, 0.01, '%'),
        num('video-sync-max-audio-change', '音频', 0, 1, 0.001, '%'),
      ),
    capture:
      group(
        '保存当前画面',
        select('shotMode', '截图内容', {
          subtitles: '原尺寸 · 含字幕',
          video: '原尺寸 · 仅画面',
          window: '按播放窗口大小',
        }),
        select('screenshot-format', '图片格式', {
          jpg: 'JPEG',
          png: 'PNG',
          webp: 'WebP',
        }),
        num('screenshot-jpeg-quality', 'JPEG 质量', 1, 100, 1, '%'),
        help(
          '截图保存在笔记本的 screenshots 文件夹中。可使用快捷键或播放菜单截图。',
        ),
      ) +
      group(
        '设备采集 · Windows',
        help(
          '手动刷新后选择摄像头或采集卡。仅在点击开始后录制，自动停止并保存到笔记本的 captures 文件夹。',
        ),
        buttons(button('refreshDevices', '刷新设备', 'refresh-cw')),
        select('deviceVideo', '视频输入', [['', '请选择视频设备']]),
        select('deviceAudio', '音频输入', [['', '不录制声音']]),
        num('duration', '录制时长', 1, 120, 1, '秒'),
        buttons(
          button('recordDevice', '开始定时采集', 'circle-dot'),
          button('stopDevice', '停止采集', 'x'),
        ),
        `<p class="prefHelp" id="captureState"></p>`,
      ),
    internal:
      group(
        '视频解码',
        select('deinterlace', '反交错', {
          no: '关闭',
          auto: '自动',
          yes: '开启',
        }),
        num(
          'vd-lavc-threads',
          '软件解码线程',
          0,
          16,
          1,
          '',
          '0 表示自动分配，重新打开视频后生效。',
        ),
        check('vd-lavc-fast', '快速解码', '可减少部分计算，也可能降低画质。'),
      ) +
      group(
        '音频',
        jump('switcher', '音频切换器'),
        jump('audio', '音频渲染器'),
      ),
    switcher:
      group(
        '轨道选择',
        input(
          'alang',
          '首选音轨语言',
          'eng,en,zh',
          '按优先级用逗号分隔，下次打开视频时生效。',
        ),
        select('audio-channels', '声道布局', {
          'auto-safe': '自动兼容',
          auto: '自动',
          stereo: '立体声',
          mono: '单声道',
          5.1: '5.1 环绕',
          7.1: '7.1 环绕',
        }),
        check('audio-normalize-downmix', '混音时防止削波'),
      ) +
      group(
        '声音处理',
        num(
          'audioDelay',
          '音频偏移',
          -10000,
          10000,
          1,
          '毫秒',
          '正值延后，负值提前。',
        ),
        check('audio-pitch-correction', '倍速播放时保持音调'),
        slider('gain', '数字增益', -20, 12, 'dB'),
      ),
    audio: group(
      '声音输出',
      select('audio-device', '输出设备', devices),
      check('audio-exclusive', '独占设备', '可能暂时阻止其它程序使用该设备。'),
      select('audio-samplerate', '采样率', {
        0: '自动',
        44100: '44.1 kHz',
        48000: '48 kHz',
        96000: '96 kHz',
      }),
      num('audio-buffer', '输出缓冲', 0.05, 2, 0.01, '秒'),
      help('更改声道、采样率或独占模式后请重新打开视频。'),
    ),
    external:
      (system
        ? group('Windows 播放组件', jump('output', '硬件解码、LAV 与 madVR'))
        : '') +
      group(
        'libmpv · FFmpeg 视频滤镜',
        check('flipH', '水平镜像'),
        check('flipV', '垂直翻转'),
        check('sharpen', '锐化 · unsharp'),
        check('denoise', '降噪 · atadenoise'),
        help(
          '启用视频滤镜时，播放器会自动将直接硬解切换为回拷模式。关闭全部视频滤镜后恢复原解码偏好。',
        ),
      ) +
      group(
        'libmpv · FFmpeg 音频滤镜',
        check('normalize', '动态音量均衡 · dynaudnorm'),
        slider('bass', '低音', -12, 12, 'dB'),
        slider('treble', '高音', -12, 12, 'dB'),
      ),
    subs:
      group(
        '加载与显示',
        check('sub-visibility', '显示字幕'),
        input(
          'slang',
          '首选字幕语言',
          'eng,en,zh',
          '按优先级用逗号分隔，下次打开视频时生效。',
        ),
        select('sub-auto', '自动加载外挂字幕', {
          no: '关闭',
          exact: '同名文件',
          fuzzy: '包含视频文件名',
          all: '同目录所有字幕',
        }),
        num(
          'subDelay',
          '默认时间偏移',
          -600000,
          600000,
          1,
          '毫秒',
          '换片时恢复此值，正值延后。',
        ),
      ) +
      group(
        '字幕渲染',
        jump('style', '默认样式'),
        jump('subOther', '其它字幕选项'),
      ),
    style:
      `<div id="subPreview" class="prefPreview"><span>每一句都值得回味<br>Every word matters.</span><small>样式预览</small></div>` +
      group(
        '字体',
        input('sub-font', '字体名称', 'Microsoft YaHei'),
        '<datalist id="systemFonts"></datalist>',
        num('sub-font-size', '字号', 8, 160),
        check('sub-bold', '粗体'),
        check('sub-italic', '斜体'),
        select(
          'sub-codepage',
          '8 位字符集',
          {
            auto: '自动识别',
            'utf-8': 'UTF-8',
            '+gb18030': '简体中文 · GB18030',
            '+big5': '繁体中文 · Big5',
            '+shift_jis': '日语 · Shift JIS',
            '+cp1252': '西欧 · Windows 1252',
          },
          '重新加载外挂字幕后生效。',
        ),
        input('language', 'OpenType 语言', '自动，如 zh、en、ja'),
        num('sub-spacing', '字间距', -10, 50, 0.1),
        num('angle', '旋转角度', -360, 360, 0.1, '°'),
        num('scaleX', '水平比例', 10, 300, 1, '%'),
        num('scaleY', '垂直比例', 10, 300, 1, '%'),
      ) +
      group(
        '屏幕对齐与边距',
        `<div class="prefRow"><span>字幕锚点</span><div class="alignGrid" role="radiogroup" aria-label="字幕锚点">${grid}</div></div>`,
        ...[
          ['left', '左侧'],
          ['right', '右侧'],
          ['top', '顶部'],
          ['bottom', '底部'],
        ].map(([k, t]) => num(k, t, 0, 400, 1, 'px')),
        check(
          'sub-use-margins',
          '允许字幕使用画面外的黑边',
          '关闭时以视频帧为参照。边距按对应的对齐方向生效。',
        ),
      ) +
      group(
        '边框样式',
        select('sub-border-style', '边框', {
          'outline-and-shadow': '轮廓描边',
          'opaque-box': '不透明框',
          'background-box': '背景框',
        }),
        num('sub-outline-size', '描边宽度', 0, 20, 0.1),
        num('sub-shadow-offset', '阴影偏移', 0, 20, 0.1),
      ) +
      group(
        '颜色与不透明度',
        color('primary', '主要'),
        color('secondary', '次要 · 卡拉 OK'),
        color('outline', '轮廓'),
        color('shadow', '阴影与背景'),
        check('linkAlpha', '同步调整不透明度'),
      ) +
      group(
        'Libass 选项',
        select('sub-ass-override', 'SSA / ASS 样式', {
          no: '保留原始脚本',
          scale: '原始样式并允许缩放',
          force: '强制使用默认样式',
          strip: '移除脚本样式',
        }),
        help(
          '播放由 libass 排版。旋转、独立缩放、次要颜色和语言通过 ASS 样式覆盖，可能需要重新加载字幕。脚本内的定位与特效会影响实际效果。',
        ),
      ),
    subOther:
      group(
        '排版',
        check('sub-scale-with-window', '跟随窗口缩放'),
        check('embeddedfonts', '允许使用视频内嵌字体'),
        select('sub-hinting', '字体微调', {
          none: '关闭',
          light: '轻微',
          normal: '常规',
          native: '原生',
        }),
        select('sub-shaper', '文字整形', {
          complex: '复杂排版',
          simple: '简单排版',
        }),
      ) +
      group(
        '文本处理',
        check('sub-fix-timing', '修正相邻字幕的微小间隙与重叠'),
        check(
          'sub-filter-sdh',
          '过滤听障字幕中的声音描述',
          '重新打开视频后生效。',
        ),
      ),
    adjust: group(
      '画面调节',
      ...Object.entries({
        brightness: '亮度',
        contrast: '对比度',
        saturation: '饱和度',
        gamma: '伽马',
        hue: '色相',
      }).map(([k, t]) => slider(k, t, -100, 100)),
    ),
    other:
      group('本地文件', jump('library', '笔记目录与重建索引')) +
      group(
        '程序信息',
        row('Clipplayer', esc(cfg.version)),
        row('播放内核', title('version')),
      ),
    advanced:
      group(
        '读取与缓存',
        select('cache', '缓存策略', { auto: '自动', yes: '开启', no: '关闭' }),
        num('cacheMB', '预读内存上限', 8, 4096, 1, 'MiB'),
        num('demuxer-readahead-secs', '预读时长', 0, 120, 0.1, '秒'),
        select('framedrop', '丢帧策略', {
          no: '不丢帧',
          vo: '渲染端',
          decoder: '解码端',
          'decoder+vo': '解码端与渲染端',
        }),
      ) +
      group(
        '当前播放信息',
        row('播放内核', title('backend')),
        row('视频输出', title('vo')),
        row('实际解码方式', title('hwdec')),
        ...(engine.backend === 'libmpv'
          ? [row('解码偏好', title('requested'))]
          : []),
        row('音频输出', title('ao')),
        row('视频帧率', title('fps')),
        row('音画偏差（秒）', title('sync')),
      ),
    library:
      group(
        '笔记目录',
        `<div class="prefActions"><input type="text" id="vaultPath" aria-label="笔记目录" aria-describedby="vaultError" spellcheck="false" value="${esc(cfg.root)}">${button('changeRoot', '浏览…', 'folder-open')}</div>
        <p role="alert" id="vaultError" hidden></p>`,
        help(
          '填写已有文件夹的完整路径，或浏览选择。应用后加载目标目录的设置并结束共看。原目录的笔记和素材会保留在原处。',
        ),
        buttons(
          button('openRoot', '打开当前目录', 'folder'),
          button('reindex', '重建索引', 'refresh-cw'),
          button('deletedNotes', '回收站', 'rotate-ccw'),
        ),
      ) +
      group(
        '新建笔记',
        select('noteLocation', '保存到', {
          vault: '当前笔记本',
          video: '视频所在文件夹',
          custom: '自选文件夹',
        }),
        `<div id="customNotes">${input('noteFolder', '自选文件夹路径', '选择已有文件夹')}${buttons(button('pickNotes', '选择文件夹…', 'folder-open'))}</div>`,
        help(
          '更改后仅影响新笔记。放在视频旁的 .clipplayer 文件夹包含 Markdown、剧照和原声。一起移动后，重新打开视频即可关联笔记。',
        ),
        buttons(button('checkFiles', '检查资源与重新关联', 'refresh-cw')),
        check('pause_on_mark', '创建笔记时暂停视频'),
        check('capture_audio', '同时保存单句原声和约 8 秒上下文'),
      ) +
      group(
        '学习工具',
        jump('cards', '默认卡片'),
        jump('speech', '语音与画面识别'),
        jump('translation', '翻译与词语解析'),
      ),
    learning:
      group(
        '双语字幕',
        select('studyMode', '默认显示模式', studyModes),
        help(
          '显示位置按画面高度计算，数值越小越靠上。交换两个位置即可切换中英文上下顺序。选择原始字幕可还原字幕文件的排版。',
        ),
        ...[
          ['en', '英文'],
          ['zh', '中文'],
        ].flatMap(([lang, title]) => [
          num(lang + 'Size', title + '字号', 14, 96),
          row(
            title + '颜色',
            '<input type="color" data-pref="' +
              lang +
              'Color" value="' +
              esc(data[lang + 'Color']) +
              '">',
          ),
          num(lang + 'Position', title + '位置', 5, 98, 1, '%'),
        ]),
      ) +
      group(
        '离线英汉词典',
        num(
          'lookupDelay',
          '悬停查词延迟',
          0,
          3000,
          50,
          '毫秒',
          '设为 0 关闭悬停查词',
        ),
        check('resumeLookup', '离开或关闭释义时恢复播放'),
        help(
          '点击英文单词或拖选短语查看释义。加入生词本会把原句和闪卡保存在笔记本里。',
        ),
      ),
    cards: group(
      '制作卡片',
      select('template', '模板', templateList()),
      select('aspect_ratio', '画幅', ratios),
      help(
        '在卡片工作室选择「自定义布局」并存为模板后，可在这里设为默认值。自定义模板沿用保存的像素尺寸。',
      ),
    ),
    speech:
      group(
        '语音转写',
        select('asr_mode', '转写方式', {
          local: '本地 whisper.cpp',
          cloud: '兼容 API',
        }),
        check('auto_asr', '无软字幕时自动转写'),
        `<div id="localOpts">${input('whisper_cli', 'Whisper CLI 路径')}${input('whisper_model', '本地 GGML 模型', cfg.speech ? '内置 Base.en · Q5_1' : '请选择模型文件')}${buttons(button('modelFile', '选择模型文件', 'folder-open'))}</div>`,
        `<div id="cloudOpts">${input('asr_url', '转写 API 地址', 'https://…/v1')}${input('asr_model', '转写模型')}${help('云端转写会发送约 8 秒的音频和提示词。密钥读取环境变量 CLIPPLAYER_ASR_KEY。')}</div>`,
        input('asr_prompt', '提示词', '人名、地点、剧名'),
      ) + group('画面识别', input('ocr_language', 'OCR 语言', 'eng / chi_sim')),
    translation: group(
      '翻译与词语解析',
      check('auto_ai', '创建笔记后自动解析台词'),
      input('ai_url', '兼容 API 地址', 'http://localhost:11434/v1'),
      input('ai_model', '模型名称'),
      help(
        '解析会将原句发送到所填地址。支持本地 Ollama，远程服务需使用 HTTPS。密钥读取环境变量 CLIPPLAYER_AI_KEY。',
      ),
    ),
  }
}
