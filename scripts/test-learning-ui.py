"""Exercise learning, Anki media and note migration using an isolated Windows app.

Run after scripts/build.ps1 -WithSpeech. The player uses a temporary WebView2
profile, notebook and copy of Dusk.mkv. Requires Playwright and Pillow.
"""

import argparse
import json
import runpy
import shutil
import tempfile
import zipfile
from pathlib import Path

from playwright.sync_api import sync_playwright

running_player = runpy.run_path(str(Path(__file__).with_name("test-windows-ui.py")))[
    "running_player"
]


def run_test(playwright, exe, test, root, movie):
    with running_player(playwright, exe, root) as (page, _app, _hwnd):
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.set_default_timeout(15000)
        page.wait_for_function("()=>document.body.classList.contains('ready')")
        test(page, page.evaluate, page.wait_for_function, page.click, root, movie)
        assert not errors, errors


def learn(page, js, wait, click, root, movie):
    def goto(t):
        js("t=>ctl('seek',t)", t)
        wait("t=>p.pause && Math.abs(p.time-t)<.10", arg=t)

    def mode(k):
        page.select_option("#studyMode", k)
        page.wait_for_timeout(430)

    assert page.text_content("#welcome h1") == "Clipplayer｜把你看过的美剧，变成自己的英语学习素材库。"
    assert page.inner_text("#welcome p") == "一键收藏台词、剧照和原声，在真实语境中积累英语。"
    for _ in range(2):
        click("#navToggle")
        page.wait_for_timeout(440)
        assert page.is_visible("[data-act=mark] span")
        assert page.is_visible("[data-act=mark] kbd")
        assert js("getComputedStyle($('[data-act=mark]')).backgroundColor==='rgb(7, 101, 212)'")
        assert js("$('.toolbar').scrollWidth <= $('.toolbar').clientWidth + 1")
    js("ctl('mute')")
    js("path=>open(path,2.625,true)", str(movie))
    wait("()=>p.loaded&&cues.length===4")
    goto(5.083)
    page.keyboard.press("b")
    wait("()=>clips.length===1&&clips[0].context_clip")
    assert js("clips[0].quote==='We made it just in time.'")
    assert js("clips[0].audio_start_ms===103 && clips[0].audio_end_ms===5083")
    print("Gap capture OK")
    click("#correctNext")
    wait("()=>clips[0].context_clip && clips[0].quote.startsWith('Look')")
    assert js("clips[0].timestamp_ms===5223 && clips.length===1")
    click("#correctPrev")
    wait("()=>clips[0].context_clip && clips[0].quote.startsWith('We')")
    click("#undoSaved")
    wait("()=>!clips.length")
    goto(5.458)
    page.keyboard.press("b")
    wait("()=>clips[0]?.quote.startsWith('Look')")
    page.keyboard.press("b")
    wait("()=>capture?.duplicate && clips.length===1")
    click("#saveAgain")
    wait("()=>clips.length===2 && clips[0].audio_clip")
    click("#undoSaved")
    wait("()=>clips.length===1")
    print("Correct, undo, active line and duplicate OK")
    goto(2.625)
    sub = root / "测试 双语.srt"
    sub.write_text(
        "1\n00:00:00,223 --> 00:00:04,923\nWe made it just in time.\n我们刚好赶上了。\n\n2\n00:00:05,223 --> 00:00:09,923\n看看水面上的光。\nLook at the way the light hits the water.\n\n3\n00:00:10,223 --> 00:00:14,923\nIt's been a long day.\n今天真漫长。\n",
        encoding="utf8",
    )
    js("s=>open(s)", str(sub))
    wait("()=>cues.length===3 && !!cues[0].zh && p.sid==='2'")
    mode("en")
    wait("()=>!p.sub.includes('刚好') && p.sub.includes('We made')")
    mode("zh")
    wait("()=>p.sub.includes('刚好') && !p.sub.includes('We made')")
    mode("reveal")
    page.keyboard.down("Alt")
    wait("()=>p.sub.includes('刚好') && p.sub.includes('We made')")
    page.keyboard.up("Alt")
    wait("()=>!p.sub.includes('刚好') && p.sub.includes('We made')")
    mode("none")
    wait("()=>!p.visible")
    mode("dual")
    wait("()=>p.visible && p.sub.includes('刚好') && p.sub.includes('We made')")
    print("Both languages, hidden and Alt OK")
    click("[data-act=mark]")
    wait("()=>clips.length===2 && !!clips[0].context_clip")
    assert js(
        "clips[0].translation==='我们刚好赶上了。' && !clips[0].quote.includes('刚')"
    )
    page.hover('.token:text-is("just")')
    wait("()=>!$('#definitionTip').hidden")
    click('.token:text-is("just")')
    wait("()=>!!$('#keepWord')")
    click("#closeLookup")
    a = page.locator('.token:text-is("just")').first.bounding_box()
    b = page.locator('.token:text-is("time")').first.bounding_box()
    page.mouse.move(a["x"] + 1, a["y"] + a["height"] / 2)
    page.mouse.down()
    page.mouse.move(b["x"] + b["width"] - 1, b["y"] + b["height"] / 2, steps=15)
    page.mouse.up()
    wait("()=>!!$('#keepWord')")
    assert "正好赶上" in page.inner_text("#lookup")
    click("#keepWord")
    wait("()=>clips[0].flashcards?.[0]?.term==='just in time'")
    assert js("clips.length===2")
    click("#viewWord")
    wait("()=>!!$('#exportFlash')")
    click("#exportFlash")
    wait("()=>$('#exportHint').innerText.includes('.apkg')")
    pkg = next((root / "notes" / "flashcards").glob("*.apkg"))
    with zipfile.ZipFile(pkg) as z:
        files = json.loads(z.read("media"))
        assert len(files) == 2, files
        mp3 = next(z.read(i) for i, name in files.items() if name.endswith(".mp3"))
        sql = z.read("collection.anki2")
        assert b"[sound:clipplayer_" in sql
        assert (
            mp3
            == next(
                (root / "notes").rglob(js("clips[0].audio_clip.split('/').pop()"))
            ).read_bytes()
        )
        print("Anki media OK", files, len(mp3))
    for mode, field in [("context", "context_clip"), ("none", None)]:
        page.select_option("#ankiAudio", mode)
        click("#exportFlash")
        wait(
            "()=>!$('#exportFlash').disabled && $('#exportHint').innerText.includes('.apkg')"
        )
        archive = max(
            (root / "notes" / "flashcards").glob("*.apkg"), key=lambda p: p.name
        )
        with zipfile.ZipFile(archive) as z:
            files = json.loads(z.read("media"))
            recordings = [
                z.read(i) for i, name in files.items() if name.endswith(".mp3")
            ]
            if field:
                name = js("key=>clips[0][key].split('/').pop()", field)
                assert recordings == [next((root / "notes").rglob(name)).read_bytes()]
            else:
                assert not recordings and b"[sound:" not in z.read("collection.anki2")
    click("#sourceNote")
    wait("()=>!!$('#quote')")
    click('[data-process=next]')
    wait("()=>!busy && !saving && current.quote.includes('Look at')")
    assert js("!current.quote.includes('水面') && current.translation.includes('水面')")
    assert js("current.subtitle_raw==='We made it just in time.\\n我们刚好赶上了。'")
    click("[data-process=ai]")
    wait("()=>!$('#aiHelp').hidden")
    click("#trimSound")
    page.fill("#cutStart", "0.50")
    page.fill("#cutEnd", "2.50")
    click("#trimDialog button[type=submit]")
    wait("()=>current.audio_start_ms===500 && current.audio_end_ms===2500")
    js("$('#listen').pause()")
    click("[data-process=ai]")
    click("#setupTranslation")
    wait("()=>view==='settings'&&settingsPage==='translation'")
    click("[data-page=learning]")
    click("[data-go=player]")
    wait("()=>p.loaded")
    js("ctl('sid','1')")
    wait("()=>cues.length===4 && p.sid==='1'")
    zh = root / "第二字幕.srt"
    zh.write_text(
        "1\n00:00:01,223 --> 00:00:05,923\n恰好赶上。\n\n2\n00:00:06,223 --> 00:00:10,923\n看看水面上的光。\n",
        encoding="utf8",
    )
    js("s=>pairSub(s,-1000)", str(zh))
    wait("()=>cues[0]?.zh==='恰好赶上。' && p.sub.includes('恰好')")
    goto(6.5)
    page.keyboard.press("b")
    wait("()=>!!capture?.duplicate && !preparingMark")
    goto(12.5)
    click("#saveAgain")
    wait("()=>clips.length===3 && !!clips[0].context_clip")
    assert js("clips[0].translation==='看看水面上的光。' && clips[0].quote.startsWith('Look')")
    assert js("Math.abs(clips[0].timestamp_ms-6500)<100 && clips[2].translation===''")
    click("#undoSaved")
    wait("()=>clips.length===2")
    click("#removePair")
    wait("()=>cues.length===4 && !cues[0].zh")
    js("ctl('sid','no')")
    wait("()=>p.sid==='no' && !cues.length")
    goto(2.625)
    click("#transcribeHere")
    wait("()=>clips[0]?.source_method==='asr'", timeout=35000)
    assert js("clips[0].quote.includes('just in time')")
    js("ctl('sid','1')")
    wait("()=>cues.length===4")
    for i in range(2):
        goto(1.1)
        js("ctl('toggle')")
        page.wait_for_timeout(1550)
        js("ctl('pause')")
    click("[data-go=reports]")
    wait("()=>!!$('#reviewEpisode')")
    assert js(
        "$$('.metrics strong')[0].textContent!=='0 秒' && $$('.metrics strong')[2].textContent==='1 个' && !!$('[data-listen-at]')"
    )
    click("#reviewEpisode")
    assert not page.is_visible(".reportRow") and not page.is_visible("#answer")
    click("#revealAnswer")
    assert page.is_visible("#answer")
    click("#again")
    assert not page.is_visible("#answer")
    click("#revealAnswer")
    click("#remember")
    click("#hearEpisode")
    wait("()=>!!review?.audio && !review.audio.paused")
    click("#endClips")
    assert js("review===null") and page.is_visible(".reportRow")
    print("Local ASR, reports and replay OK")


def create(page, js, wait, click, root, movie):
    click("[data-go=settings]")
    click("[data-page=library]")
    page.select_option("[data-pref=noteLocation]", "video")
    click("#okSettings")
    wait("()=>view==='player' && cfg.config.prefs.noteLocation==='video'")
    js("ctl('mute')")
    js("path=>open(path,2.625,true)", str(movie))
    wait("()=>p.loaded && cues.length===4")
    page.keyboard.press("b")
    wait("()=>!!clips[0]?.context_clip")
    js("ctl('toggle')")
    wait("()=>!p.pause && p.time > 3.6")
    js("ctl('pause')")
    js("flushStudy()")
    assert js("async()=>Object.values(await invoke('episode_history')).some(h=>h.watched>500)")
    dir = Path(str(movie) + ".clipplayer")
    assert (dir / "clipplayer.json").is_file() and len(list(dir.rglob("*.mp3"))) == 2
    assert not list((root / "notes" / "shows").rglob("*.md"))
    click("#editSaved")
    wait("()=>current?.quote?.startsWith('We')")
    page.fill("#personal", "迁移测试")
    click("#save")
    wait("()=>!saving && !dirty")
    click("#rebuild")
    wait("()=>$('#personal').value==='迁移测试'")
    click("#health")
    wait("()=>!!$('#scanDir')")
    page.keyboard.press("Escape")
    click("[data-go=player]")
    js("ctl('seek',6.2)")
    wait("()=>p.time>6.1")
    page.keyboard.press("b")
    wait("()=>clips.length===2&&!!clips[0].audio_clip")
    click("#editSaved")
    click("#noteLocation")
    page.select_option("#moveLocation", "custom")
    page.fill("#moveFolder", str(root / "自选"))
    click("#commitMove")
    wait("()=>!$('dialog[open]')")
    assert len(list((root / "自选").rglob("*.md"))) == 1
    assert len(list((root / "自选").rglob("*.mp3"))) == 2
    assert len(list(dir.glob("*.md"))) == 1
    print("sidecar, integrity, moving existing note and assets OK")
    click("[data-go=settings]")
    click("[data-page=library]")
    page.select_option("[data-pref=noteLocation]", "custom")
    page.fill("[data-pref=noteFolder]", str(root / "自选"))
    click("#okSettings")
    wait("()=>view==='player' && cfg.config.prefs.noteLocation==='custom'")
    js("ctl('seek',12)")
    wait("()=>p.time>11.9")
    page.keyboard.press("b")
    wait("()=>clips.length===3&&!!clips[0].context_clip")
    assert len(list((root / "自选").rglob("*.md"))) == 2
    print("custom default OK")


def move(page, js, wait, click, root, movie):
    js("path=>open(path,2.625,true)", str(movie))
    wait("()=>p.loaded && clips.length===3")
    assert js("clips.every(c=>c.media_path===p.path)")
    assert js("clips.some(c=>c.personal==='迁移测试')")
    assert js("""async()=>{
        const h=await invoke('episode_history')
        return Object.keys(h).length===1 && h[episodeKey(p.path,pMedia.hash)]?.watched>500
    }""")
    md = next(Path(str(movie) + ".clipplayer").glob("*.md"))
    js("path=>openFiles([path])", str(md))
    wait("()=>p.loaded && p.pause && pane==='notes' && clips.length===3")
    print("Open Markdown returns to video OK")
    click("[data-go=book]")
    click("#health")
    wait("()=>!!$('#scanDir')")
    page.keyboard.press("Escape")


def lost(page, js, wait, click, root, movie):
    click("[data-go=book]")
    wait("()=>!!current && !!$('#listen')?.src")
    click("#jump")
    wait("()=>!!$('#scanDir')")
    assert "1 部影片需要定位" in page.inner_text(".fileBody")
    page.fill("#newDirectory", str(movie.parent))
    click("#scanDir")
    wait("()=>!!$('#commitMatch')")
    assert js("$$('[data-match]:checked').length===1")
    click("#commitMatch")
    wait("()=>!$('dialog[open]')")
    wait("s=>current?.media_path===s", arg=str(movie))
    click("#jump")
    wait("s=>p.loaded && p.pause && p.path===s", arg=str(movie))
    click("[data-go=reports]")
    wait("()=>!!$('#reviewEpisode')")
    assert js("$$('[data-episode]').length===1 && $$('.reportRow').length===3")
    assert js("$$('.metrics strong')[0].textContent!=='0 秒'")
    print("Offline assets, folder preview, batch repair and jump OK")


def sample(page, js, wait, click, root, movie):
    js("ctl('mute')")
    click("#sample")
    wait("()=>p.loaded && p.sub.includes('刚好') && cues[0]?.zh==='我们刚好赶上了。'")
    js("ctl('pause')")
    js("ctl('seek',2.625)")
    wait("()=>p.pause && Math.abs(p.time-2.625)<.1")
    page.select_option("#studyMode", "reveal")
    wait("()=>p.sub.includes('just in time') && !p.sub.includes('刚好')")
    page.keyboard.press("b")
    wait("()=>clips[0]?.context_clip && clips[0]?.translation==='我们刚好赶上了。'")
    click("#closeCapture")
    page.select_option("#studyMode", "dual")
    js("ctl('toggle')")
    wait("()=>!p.pause")
    click('.token:text-is("time")')
    wait("()=>p.pause && !!$('#keepWord')")
    click("#closeLookup")
    wait("()=>!p.pause")
    js("ctl('pause')")
    click('.token:text-is("time")')
    wait("()=>!!$('#keepWord')")
    click("#hearWord")
    wait("()=>!p.pause")
    wait("()=>p.pause && p.time>=4.8 && p.time<5.4")
    click("#keepWord")
    wait("()=>!!clips[0]?.flashcards?.length")
    created = js("clips[0].flashcards[0].created_at")
    assert created and js("clips.length===1")
    click("#closeCapture")
    click('.token:text-is("time")')
    wait("()=>$('#customWord')?.textContent==='编辑闪卡'")
    click("#customWord")
    page.fill("#customMeaning", "时间，时机")
    click("#confirmWord")
    wait("()=>clips[0].flashcards[0].meaning==='时间，时机'")
    assert js("clips[0].flashcards.length===1 && clips[0].flashcards[0].created_at") == created
    click("#closeCapture")
    first = root / "英文.srt"
    second = root / "中文.srt"
    first.write_text("1\n00:00:00,000 --> 00:00:02,700\nI need time.\n\n2\n00:00:02,700 --> 00:00:05,800\nWe have time.\n", encoding="utf8")
    second.write_text("1\n00:00:00,000 --> 00:00:02,700\n我需要时间。\n\n2\n00:00:02,700 --> 00:00:05,800\n我们有时间。\n", encoding="utf8")
    js("paths=>openFiles(paths)", [str(first), str(second)])
    wait("()=>cues.length===2 && cues[0].zh==='我需要时间。'")
    js("ctl('seek',0)")
    js("ctl('toggle')")
    wait("()=>p.time>3.5")
    js("ctl('pause')")
    click('[data-cue="0"] .token:text-is("time")')
    wait("()=>!!$('.examples')")
    click("#closeLookup")
    click("[data-go=reports]")
    wait("()=>!!$('#reviewEpisode')")
    assert js("$$('.metrics strong')[3].textContent==='1 个'")
    click("#reviewEpisode")
    assert not page.is_visible(".reportTerms")
    click("#revealAnswer")
    assert "时间，时机" in page.inner_text("#answer")
    click("#remember")
    assert "复习完成" in page.inner_text("#session") and page.is_visible(".reportTerms")
    print("Sample pairing, hidden translation, lookup resume, phrase replay, saved cards and repeated words OK")


def reused_path(page, js, wait, click, root, movie):
    # This notebook already has a mark and playback history for the first
    # file. A different file at that same location must start a fresh report.
    js("ctl('mute')")
    js("path=>open(path,2.625,true)", str(movie))
    wait("()=>p.loaded && cues.length===4 && !!pMedia")
    assert js("!clips.length")
    previous = js("invoke('list',{query:{path:p.path}}).then(notes=>notes.length)")
    assert previous == 3
    page.keyboard.press("b")
    wait("()=>clips.length===1 && clips[0]?.context_clip")
    assert js("!capture.duplicate")
    click("[data-go=reports]")
    wait("()=>$$('[data-episode]').length===2")
    assert js("$$('.reportRow').length===1 && $$('.metrics strong')[0].textContent==='0 秒'")
    click('[data-episode="1"]')
    wait("n=>$$('.reportRow').length===n", arg=previous)
    assert js("$$('.metrics strong')[0].textContent!=='0 秒'")
    original = root / "原文件" / movie.name
    js("path=>open(path,2.625,true)", str(original))
    wait("n=>p.loaded && clips.length===n && !!pMedia", arg=previous)
    assert js("clips.every(n=>n.media_path===p.path && n.media_fingerprint===pMedia.hash)")
    click("[data-go=reports]")
    wait("n=>$$('.reportRow').length===n", arg=previous)
    assert js("$$('[data-episode]').length===2 && $$('.metrics strong')[0].textContent!=='0 秒'")
    print("Reused path keeps history, notes and duplicate checks separate after automatic repair")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    exe = parser.parse_args().exe.resolve(strict=True)
    with (
        tempfile.TemporaryDirectory(
            prefix="clipplayer-learning-", ignore_cleanup_errors=True
        ) as tmp,
        sync_playwright() as playwright,
    ):
        root = Path(tmp) / "study"
        root.mkdir()
        movie = root / "第1集.mkv"
        shutil.copy(exe.with_name("Dusk.mkv"), movie)
        run_test(playwright, exe, learn, root, movie)
        (root / "原文件").mkdir()
        original = movie.rename(root / "原文件" / movie.name)
        # Keep identical streams and cue times but change the sampled bytes.
        movie.write_bytes(original.read_bytes() + b"\x00" * 32)
        run_test(playwright, exe, reused_path, root, movie)
        root = Path(tmp) / "sample"
        root.mkdir()
        run_test(playwright, exe, sample, root, exe.with_name("Dusk.mkv"))
        root = Path(tmp) / "migration"
        root.mkdir()
        (root / "自选").mkdir()
        (root / "视频").mkdir()
        movie = root / "视频" / "第1集.mkv"
        shutil.copy(exe.with_name("Dusk.mkv"), movie)
        run_test(playwright, exe, create, root, movie)
        dest = root / "新位置"
        movie.parent.rename(dest)
        movie = dest / movie.name
        run_test(playwright, exe, move, root, movie)
        (root / "第三位置").mkdir()
        movie = movie.rename(root / "第三位置" / "改名了.mkv")
        run_test(playwright, exe, lost, root, movie)


if __name__ == "__main__":
    main()
