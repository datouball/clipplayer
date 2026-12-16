"""Exercise a built Clipplayer on an interactive Windows desktop.

Install playwright and pillow into a test venv. No browser download is needed.
Run python scripts/test-windows-ui.py path/to/clipplayer.exe [--directshow].
Only the test copy of Dusk.mkv, a temporary notebook and a fresh WebView2
profile are used. The app is visible during the test. Leave it unobstructed.
"""
import argparse
import ctypes as ct
import os
import shutil
import socket
import subprocess
import tempfile
import time
import zipfile
from contextlib import contextmanager
from ctypes.wintypes import POINT, RECT
from pathlib import Path

from PIL import Image, ImageGrab
from playwright.sync_api import sync_playwright


user = ct.windll.user32
user.SetThreadDpiAwarenessContext(ct.c_void_p(-4))


def window(pid, window_class=None, title=None):
    result = 0
    while True:
        result = user.FindWindowExW(0, result, window_class, title)
        if not result:
            return None
        owner = ct.c_ulong()
        user.GetWindowThreadProcessId(result, ct.byref(owner))
        if owner.value == pid and user.IsWindowVisible(result):
            return result


def connect(playwright, port, app):
    for _ in range(100):
        if app.poll() is not None:
            raise RuntimeError(f"Clipplayer exited with code {app.returncode}")
        hwnd = window(app.pid, title="Clipplayer")
        if hwnd:
            try:
                browser = playwright.chromium.connect_over_cdp(
                    f"http://127.0.0.1:{port}", timeout=1500
                )
                return hwnd, browser.contexts[0].pages[0]
            except Exception:
                pass
        time.sleep(0.15)
    raise TimeoutError("Could not attach to the test WebView2 instance")


def select_menu(page, app, hwnd, selector, *labels, button="right"):
    """Read native menu captions and navigate the test window by keyboard."""
    page.evaluate("invoke('pin_window',{on:true})")
    page.wait_for_timeout(200)
    def press(key):
        user.PostMessageW(hwnd, 0x100, key, 1)
        user.PostMessageW(hwnd, 0x101, key, 0xC0000001)
        time.sleep(0.055)

    page.locator(selector).first.click(button=button)
    previous = None
    for level, label in enumerate(labels):
        for _ in range(70):
            menu = window(app.pid, "#32768")
            if menu and menu != previous:
                handle = user.SendMessageW(menu, 0x1E1, 0, 0)
                count = user.GetMenuItemCount(handle)
                if count > 0:
                    break
            time.sleep(0.025)
        else:
            raise AssertionError(f"Missing native menu for {selector}")
        names = []
        for index in range(count):
            buf = ct.create_unicode_buffer(512)
            user.GetMenuStringW(handle, index, buf, len(buf), 0x400)
            names.append(buf.value)
        target = next((i for i, name in enumerate(names) if name.startswith(label)), None)
        assert target is not None, (label, names)
        for _ in range(count + 2):
            if user.GetMenuState(handle, target, 0x400) & 0x80:
                break
            press(0x28)  # Down
        else:
            raise AssertionError(f"Cannot highlight {label}")
        previous = menu
        press(0x27 if level < len(labels) - 1 else 0x0D)
    page.wait_for_timeout(180)


def drag(page, selector, dx, dy):
    box = page.locator(selector).bounding_box()
    x, y = box["x"] + box["width"] / 2, box["y"] + box["height"] / 2
    page.mouse.move(x, y)
    page.mouse.down()
    page.mouse.move(x + dx, y + dy, steps=8)
    page.mouse.up()


def check_fullscreen(page, hwnd, app=None):
    # Applying settings can reset the test window's topmost state.
    page.evaluate("invoke('pin_window',{on:true})")
    page.wait_for_function("()=>view==='player' && p.loaded && !full && !dragging")
    page.wait_for_timeout(200)
    page.click("[data-act=full]")
    page.wait_for_function("()=>full && document.body.classList.contains('full')")
    assert page.evaluate("cfg.config.prefs.hideDeck")
    hidden = "document.body.classList.contains('deckHidden')"
    page.wait_for_function(f"()=>{hidden}")
    if app:
        # Start from a confirmed hidden state. Keep sending the same
        # WM_MOUSEMOVE until the controls hide again, including on busy PCs.
        stationary = (161 << 16) + 250
        user.PostMessageW(hwnd, 0x200, 0, (161 << 16) + 220)
        page.wait_for_timeout(100)
        user.PostMessageW(hwnd, 0x200, 0, stationary)
        page.wait_for_function(f"()=>!{hidden}")
        deadline = time.monotonic() + 15
        while time.monotonic() < deadline:
            assert user.PostMessageW(hwnd, 0x200, 0, stationary)
            page.wait_for_timeout(100)
            if page.evaluate(hidden):
                break
        else:
            raise AssertionError("Stationary mouse messages prevented fullscreen controls from hiding")
    page.wait_for_timeout(400)
    host = user.FindWindowExW(hwnd, 0, "Static", None)
    assert host and user.IsWindowVisible(host)
    frame, area, origin = RECT(), RECT(), POINT()
    user.GetWindowRect(host, ct.byref(frame))
    user.GetClientRect(hwnd, ct.byref(area))
    user.ClientToScreen(hwnd, ct.byref(origin))
    bounds = (frame.left, frame.top, frame.right, frame.bottom)
    assert bounds == (origin.x, origin.y, origin.x + area.right, origin.y + area.bottom)
    assert not page.is_visible(".deck")
    assert all(
        user.GetAncestor(user.WindowFromPoint(POINT(x, y)), 2) == hwnd
        for x in range(frame.left + 4, frame.right, 40)
        for y in range(frame.top + 4, frame.bottom, 40)
    ), "Test window is obscured"
    image = ImageGrab.grab(bbox=bounds, all_screens=True)
    w, h = image.size
    # Dusk is a blue, non-white frame. A black or unpainted surface is a failure.
    r, _, b = image.getpixel((w // 2, h // 2))[:3]
    assert b > 95 and b - r > 45, (r, b)
    for edge in [
        [(x, y) for x in range(w)] for y in (0, h - 1)
    ] + [
        [(x, y) for y in range(h)] for x in (0, w - 1)
    ]:
        assert sum(min(image.getpixel(xy)[:3]) > 230 for xy in edge) < len(edge) * 0.01
    # Move between two points even if a previous renderer left the cursor
    # at the same destination. Allow for the native 50 ms motion throttle.
    user.PostMessageW(hwnd, 0x200, 0, (161 << 16) + 270)
    page.wait_for_timeout(100)
    user.PostMessageW(hwnd, 0x200, 0, (161 << 16) + 298)
    page.wait_for_function("()=>!document.body.classList.contains('deckHidden')")
    if app:
        # The native video covers the WebView in fullscreen. Both menu routes
        # must work in place without forcing the viewer back to windowed mode.
        select_menu(page, app, hwnd, ".toolbar [data-act=tracks]", "字幕轨", "关闭", button="left")
        page.wait_for_function("()=>p.sid==='no' && full")
        user.PostMessageW(hwnd, 0x200, 0, (161 << 16) + 312)
        select_menu(page, app, hwnd, "#clock", "字幕轨", "1")
        page.wait_for_function("()=>p.sid==='1' && full")
    page.keyboard.press("Escape")
    page.wait_for_function("()=>!full")


def exercise(page, app, hwnd, root, directshow):
    wait, click, js = page.wait_for_function, page.click, page.evaluate
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.set_default_timeout(15000)
    wait("()=>document.body.classList.contains('ready')")
    assert Path(js("cfg.root")) == root / "notes"
    click("#navToggle")
    click("#scheme")
    page.wait_for_timeout(480)
    assert js("document.body.matches('.day.navExpanded')")
    js("ctl('mute')")
    js("path=>openFiles([path])", str(root / "剧集" / "第1集.mkv"))
    wait("()=>p.loaded && cues.length===4")
    js("ctl('pause')")
    js("ctl('seek',2.6)")
    wait("()=>p.pause && p.time>2.5")
    click("[data-pane=queue]")
    wait("()=>document.querySelectorAll('.filmCover img:not([hidden])').length===3")
    assert [Path(p).stem for p in js("queue")] == ["第1集", "第2集", "第10集"]
    original = page.locator(".filmRow.playing img").element_handle()
    js("ctl('seek',12.7)")
    wait("()=>$('.filmRow.playing .filmMeta').textContent.includes('进度 00:00:12')")
    assert js("parseFloat($('.filmRow.playing').style.getPropertyValue('--seen'))") > 60
    assert original.evaluate("img=>img.isConnected")
    js("ctl('seek',0)")
    wait("()=>!$('.filmRow.playing').style.getPropertyValue('--seen')")
    select_menu(page, app, hwnd, '[data-film="1"]', "上移")
    assert Path(js("queue[0]")).stem == "第2集"
    for view in ["compact", "details", "thumbs"]:
        click(f"[data-mode={view}]")
        assert js("document.querySelector('#videos').dataset.view") == view
        if view == "details":
            js("ctl('seek',2.6)")
            wait("()=>$('.filmRow.playing .filmMeta').textContent.includes('进度 00:00:02')")
    grip = page.locator("#railGrip")
    before = page.locator("#rail").bounding_box()["width"]
    drag(page, "#railGrip", -60, 0)
    wait("()=>cfg.config.prefs.railWidth>292")
    assert abs(js("cfg.config.prefs.railWidth") - before - 60) < 2
    grip.press("ArrowLeft")
    assert abs(js("cfg.config.prefs.railWidth") - before - 72) < 2
    grip.dblclick()
    wait("()=>cfg.config.prefs.railWidth===0")
    click("#panelToggle")
    page.wait_for_selector("#rail", state="hidden")
    assert page.is_visible("#panelToggle")
    click("#panelToggle")
    click(".toolbar [data-act=tracks]")
    assert page.is_visible("#aid") and page.is_visible("#sid")
    page.keyboard.press("Tab")
    page.wait_for_selector("#rail", state="hidden")
    click("#panelToggle")
    page.wait_for_selector("#aid")
    select_menu(page, app, hwnd, "#railbody h3", "字幕时间", "延后 0.5")
    wait("()=>Math.abs(p.delay-0.5)<0.01")
    click('[data-delay="0"]')
    wait("()=>p.delay===0")
    check_fullscreen(page, hwnd, app)
    assert page.is_visible("#sid") and js("tracks")
    click("#closeTracks")
    assert page.is_visible("#videos")
    click("[data-pane=chat]")
    select_menu(page, app, hwnd, "#networkHelp", "异地连接")
    assert js("duet.wan")
    click("[data-pane=cues]")
    wait("()=>cues.length===4")
    select_menu(page, app, hwnd, '[data-cue="1"]', "创建笔记")
    wait("()=>clips.length===1 && !!clips[0].audio_clip")
    assert js("clips[0].quote===cues[1].text")
    click("#notesTab")
    select_menu(page, app, hwnd, "#railbody .item", "导出笔记", "笔记与素材 ZIP")
    with zipfile.ZipFile(next((root / "notes" / "exports").glob("*.zip"))) as bundle:
        assert bundle.testzip() is None
        assert {Path(f).suffix for f in bundle.namelist()} == {".md", ".jpg", ".mp3"}
    select_menu(page, app, hwnd, "#railbody .item", "前往卡片工作台")
    page.select_option("[data-opt=template]", "cinema")
    click("#customize")
    cinema = js("current.card_options.layout.layers.quote")
    click("#layerBold")
    click("#resetLayer")
    assert js("current.card_options.layout.layers.quote") == cinema
    page.select_option("[data-opt=template]", "paper")
    click("#customize")
    assert js("current.card_options.layout.layers.quote.color") != cinema["color"]
    box = page.locator('[data-layer="quote"]')
    x = js("current.card_options.layout.layers.quote.x")
    box.press("Shift+ArrowRight")
    assert js("current.card_options.layout.layers.quote.x") == x + 10
    click("#undoLayout")
    assert js("current.card_options.layout.layers.quote.x") == x
    page.select_option("#canvasSize", "1080x1350")
    before = js("current.card_options.layout.layers.quote")
    drag(page, '[data-layer="quote"]', 8, 5)
    drag(page, '[data-layer="quote"] i', -10, 7)
    after = js("current.card_options.layout.layers.quote")
    assert after["x"] > before["x"] and after["y"] > before["y"]
    assert after["w"] < before["w"] and after["h"] > before["h"]
    page.fill("#layerFont", "Arial")
    page.locator("#layerFont").blur()
    page.fill('[data-dim="size"]', "40")
    page.locator('[data-dim="size"]').blur()
    assert js("current.card_options.layout.layers.quote.font==='Arial'")
    click("#saveTemplate")
    page.fill("#templateName", "回归测试")
    click("#nameTemplate [type=submit]")
    wait("()=>cfg.templates.length===1")
    saved = js("current.card_options.layout.layers.quote")
    page.select_option("#canvasSize", "1920x1080")
    scaled = js("current.card_options.layout.layers.quote")
    click("#layerBold")
    click("#resetLayer")
    assert js("current.card_options.layout.layers.quote") == scaled
    page.select_option("#canvasSize", "1080x1350")
    click("#resetLayer")
    assert js("current.card_options.layout.layers.quote") == saved
    click("#export")
    wait("()=>document.querySelector('#toast').textContent.includes('_card.png')")
    with Image.open(next((root / "notes").rglob("*_card.png"))) as image:
        assert image.size == (1080, 1350)
    click("[data-go=book]")
    select_menu(page, app, hwnd, "#results .item", "删除到回收站")
    wait("()=>!current && clips.length===0")
    click("#openTrash")
    click("[data-restore]")
    wait("()=>!!current && clips.length===1")
    click("[data-go=settings]")
    click("[data-page=interface]")
    page.select_option("[data-pref=palette]", "amber")
    page.fill("[data-pref=cueSize]", "19")
    click("[data-page=library]")
    initial = (root / "notes" / "config.toml").read_bytes()
    page.fill("#vaultPath", str(root / "missing"))
    click("#apply")
    page.wait_for_selector("#vaultError")
    assert page.is_visible("#vaultError") and "文件夹" in page.inner_text("#vaultError")
    assert Path(js("cfg.root")) == root / "notes"
    assert js("cfg.config.prefs.cueSize===14 && document.body.dataset.palette==='coast'")
    assert (root / "notes" / "config.toml").read_bytes() == initial
    other = root / "另一份笔记"
    other.mkdir()
    page.fill("#vaultPath", str(other))
    assert not page.is_visible("#vaultError")
    click("#apply")
    wait("()=>!applying && cfg.root.includes('另一份笔记') && !clips.length")
    assert js("cfg.config.prefs.cueSize===14 && document.body.dataset.palette==='amber'")
    assert js("!cfg.templates.length")
    page.fill("#vaultPath", str(root / "notes"))
    click("#okSettings")
    wait("()=>view==='player' && clips.length===1")
    assert js("cfg.config.prefs.cueSize===19 && cfg.templates.length===1")
    print("Sidebar, native menus, fullscreen, note recovery, custom layout and directory switch passed")
    if directshow:
        for engine, renderer in [("lav", "EVR"), ("madvr", "madVR"), ("mpv", "")]:
            click("[data-go=settings]")
            click("[data-page=output]")
            page.select_option("[data-pref=playbackEngine]", engine)
            click("#reloadOutput")
            if renderer:
                wait("name=>p.directshow?.vo===name && p.loaded && !!p.sub", arg=renderer)
            else:
                wait("()=>!p.directshow && p.loaded && !!p.sub")
            check_fullscreen(page, hwnd)
            report = js("invoke('engine_info').then(s=>[s.backend,s.vo,s.hwdec])")
            print("Verified embedded output", report)
    js("ctl('seek',2.6)")
    wait("()=>p.pause && p.time>2.5")
    js("ctl('toggle')")
    wait("()=>!p.pause")
    check_fullscreen(page, hwnd)
    assert js("!p.pause && p.time>4")
    js("ctl('pause')")
    click("[data-pane=queue]")
    click("[data-mode=details]")
    click("[data-pane=tracks]")
    page.locator("#railGrip").press("ArrowLeft")
    wait("()=>cfg.config.prefs.railWidth>292")
    click("[data-go=settings]")
    click("[data-page=full]")
    page.uncheck("[data-pref=hideDeck]")
    click("[data-page=cards]")
    page.select_option("[data-pref=template]", js("cfg.templates[0].id"))
    click("[data-page=keys]")
    click("[data-key=mark]")
    page.keyboard.press("Control+Shift+b")
    click("#okSettings")
    wait("()=>view==='player' && p.pause")
    assert page.inner_text("[data-act=mark] kbd") == "Ctrl+Shift+B"
    # The fullscreen playback check may have reached the already-saved
    # second cue. Verify deduplication, then mark a distinct cue for the
    # template test regardless of renderer speed.
    js("ctl('seek',6.5)")
    wait("()=>p.pause && Math.abs(p.time-6.5)<0.15")
    page.keyboard.press("Control+Shift+b")
    wait("()=>clips.length===1 && capture?.duplicate && !preparingMark")
    js("ctl('seek',12.5)")
    wait("()=>p.pause && Math.abs(p.time-12.5)<0.15")
    page.keyboard.press("Control+Shift+b")
    wait("()=>clips.length===2 && !!clips[0].audio_clip")
    assert js("clips[0].card_options.templateId===cfg.templates[0].id")
    assert js("clips[0].card_options.layout.layers.quote.font==='Arial'")
    assert js("clips[0].card_options.layout.layers.quote.size===40")
    assert not errors, errors
    return js("[p.time, cfg.config.prefs.railWidth, queue]")


def check_restart(page, previous):
    position, width, queue = previous
    js, wait = page.evaluate, page.wait_for_function
    wait("()=>p.loaded && p.pause && document.body.classList.contains('ready')")
    assert js("document.body.matches('.day.navExpanded[data-palette=amber]')")
    assert js("queueView==='details' && tracks && !cfg.config.prefs.hideDeck")
    assert js("cfg.config.keys.mark==='Ctrl+Shift+B' && cfg.config.prefs.cueSize===19")
    assert js("queue") == queue and page.is_visible("#aid")
    assert abs(js("p.time") - position) < 0.12
    assert abs(page.locator("#rail").bounding_box()["width"] - width) < 1
    page.click("[data-act=full]")
    wait("()=>full")
    page.wait_for_timeout(2800)
    assert page.is_visible(".deck")
    page.keyboard.press("Escape")
    wait("()=>!full")
    page.click("#closeTracks")
    page.wait_for_selector('#videos[data-view="details"]')
    print("Restart restored the playlist, track panel, playhead, shortcut, theme and fullscreen preference")


@contextmanager
def running_player(playwright, exe, root):
    with socket.socket() as reserve:
        reserve.bind(("127.0.0.1", 0))
        port = reserve.getsockname()[1]
    env = dict(
        os.environ,
        CLIPPLAYER_VAULT=str(root / "notes"),
        WEBVIEW2_USER_DATA_FOLDER=str(root / "profile"),
        WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=f"--remote-debugging-port={port}",
    )
    app = subprocess.Popen([exe], cwd=exe.parent, env=env)
    try:
        hwnd, page = connect(playwright, port, app)
        yield page, app, hwnd
    finally:
        hwnd = window(app.pid, title="Clipplayer")
        if hwnd and app.poll() is None:
            user.PostMessageW(hwnd, 0x1F, 0, 0)  # WM_CANCELMODE
            user.PostMessageW(hwnd, 0x10, 0, 0)
        try:
            app.wait(8)
        except subprocess.TimeoutExpired:
            app.terminate()
            app.wait(4)
            raise
    assert app.returncode == 0, app.returncode


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("--directshow", action="store_true", help="Require LAV, madVR and EVR")
    args = parser.parse_args()
    exe = args.exe.resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="clipplayer-ui-", ignore_cleanup_errors=True) as tmp:
        root = Path(tmp)
        directory = root / "剧集"
        directory.mkdir()
        for i in [1, 2, 10]:
            shutil.copy(exe.with_name("Dusk.mkv"), directory / f"第{i}集.mkv")
        with sync_playwright() as playwright:
            with running_player(playwright, exe, root) as (page, app, hwnd):
                previous = exercise(page, app, hwnd, root, args.directshow)
            with running_player(playwright, exe, root) as (page, _, _):
                check_restart(page, previous)


if __name__ == "__main__":
    main()
