"""Run with python scripts/doc_music_smoke.py PATH_TO_LUMAVIEW.EXE on Windows.

Opens only disposable test files. All sent messages target windows belonging
to the test app instance. Audio is synthesized digital silence. When FFmpeg
is not installed the test still exercises WAV playback, seeking and advance.
"""
import argparse
import shutil
import wave
from smoke import window_rect, xy, dock_right, Path, ROOT, USER, Window, wt, c, subprocess, tempfile, time

USER.GetDlgItem.restype = USER.ChildWindowFromPointEx.restype = wt.HWND


def control(window, n):
    h = wt.HWND(USER.GetDlgItem(window.h, n))
    assert h, f"editor control {n} missing"
    return h


def text_of(h):
    data = c.create_unicode_buffer(4096)
    USER.SendMessageW(h, 13, len(data), data)
    return data.value.replace("\r\n", "\n").replace("\r", "\n")


def click_bottom(w, x, md=False):
    right = dock_right(w, 614 if md else 522)
    pos = wt.POINT(round(right-x*w.d), round(w.size()[1]-34*w.d))
    def target():
        return USER.ChildWindowFromPointEx(w.h, pos, 7)  # skip disabled, hidden and transparent
    hwnd = target()
    if hwnd != w.h.value:
        child = wt.HWND(hwnd)
        pt = wt.POINT(pos.x, pos.y)
        USER.MapWindowPoints(w.h, child, c.byref(pt), 1)
        assert USER.PostMessageW(child, 0x200, 0, xy(pt.x, pt.y))
        time.sleep(.15)
    assert target() == w.h.value, "RichEdit intercepts the Dock"
    w.click_at(pos.x, pos.y)


def documents(exe, work):
    long_doc = Path(work) / "长文档.txt"
    long_doc.write_text("正文 abc 123 " * 2000, encoding="utf8")
    with Window(exe, long_doc, work, background=True) as w:
        src=control(w,2041)
        rect=window_rect(src)
        USER.SendMessageW(src, 0xb6, 0, 22)
        line=USER.SendMessageW(src, 0xce, 0, 0)
        assert line > 0
        def bottom_pixels():
            frame=w.region(0, round(w.size()[1]/2-37*w.d), round(30*w.d))
            return tuple(frame[i::4] for i in range(3))
        time.sleep(.12)
        original=bottom_pixels()
        for _ in range(2):
            USER.PostMessageW(src,0x200,0,xy(w.size()[0]/2,rect[3]-rect[1]-34*w.d))
            time.sleep(.15)
            assert USER.SendMessageW(src,0xce,0,0)==line, "scroll changed on reveal"
            USER.PostMessageW(src,0x200,0,xy(150,100))
            time.sleep(.8)
            assert USER.SendMessageW(src,0xce,0,0)==line
            assert bottom_pixels()==original, "bottom text changed after Dock closed"
        print("PASS  bottom text pixels and scroll position after hover")
        lines=USER.SendMessageW(src,0xba,0,0)
        for _ in range(2):
            click_bottom(w, 522-176)
            assert USER.SendMessageW(src,0xba,0,0)>lines
            click_bottom(w, 522-128)
            USER.PostMessageW(src,0x200,0,xy(150,100))
            time.sleep(.8)
            point=wt.POINT(w.size()[0]//2,round(w.size()[1]-34*w.d))
            assert USER.ChildWindowFromPointEx(w.h,point,7)==src.value
            assert window_rect(src)==rect
            assert USER.SendMessageW(src,0xba,0,0)==lines
        print("PASS  zoom, reset and restored editor hit testing")
    for enc in ("utf-8", "utf-8-sig", "utf-16", "utf-16-be", "utf-32", "gbk", "big5"):
        path = Path(work) / "中文 文档.txt"
        text = ("這是一份繁體中文測試文件，請確認所有文字都可以正確顯示。"
                if enc == "big5" else "这是一份简体中文测试文档。")
        text += "\r\n第二行\r\n"
        path.write_bytes(text.encode(enc))
        with Window(exe, path, work) as w:
            src = control(w, 2041)
            assert text_of(src) == text.replace("\r\n", "\n"), w.trace()
            USER.SendMessageW(src, 177, 0, 0)
            USER.SendMessageW(src, 194, 1, c.c_wchar_p("ABC 中文\r\n"))
            assert USER.SendMessageW(src, 184, 0, 0)
            click_bottom(w, 132)
            w.wait("text saved")
            assert path.read_bytes() == ("ABC 中文\r\n"+text).encode(enc), enc
            assert not USER.SendMessageW(src, 184, 0, 0)
            print("PASS  open, edit, save and compare", enc)
    path = Path(work) / "文档示例.md"
    md = "# 山谷日记 🌱\n\n**清单**\n\n- 一杯茶\n- 散步\n\n[文字](https://example.invalid)"
    path.write_bytes(md.encode("utf-8-sig"))
    with Window(exe, path, work) as w:
        src = control(w, 2041)
        view = control(w, 2042)
        assert "山谷日记" in text_of(view) and "example.invalid" not in text_of(view)
        click_bottom(w, 215, md=True)
        assert USER.IsWindowVisible(src) and text_of(src) == md
        USER.SendMessageW(src, 177, 0, 0)
        USER.SendMessageW(src, 194, 1, c.c_wchar_p("新增\r\n"))
        click_bottom(w, 215, md=True)
        assert "新增" in text_of(view)
        click_bottom(w, 132, md=True)
        w.wait("text saved")
        assert path.read_bytes() == ("新增\n"+md).encode("utf-8-sig")
        print("PASS  Markdown edit, preview and BOM preservation")


def audio(exe, work):
    first = Path(work) / "01.wav"
    second = Path(work) / "02.wav"
    for path in [first, second]:
        with wave.open(str(path), "wb") as stream:
            stream.setparams((2, 2, 44100, 0, "NONE", ""))
            stream.writeframes(bytes(8*44100*4))
    tagged = bool(shutil.which("ffmpeg"))
    if tagged:
        target = first.with_suffix(".mp3")
        subprocess.run(["ffmpeg", "-loglevel", "error", "-i", first, "-i", ROOT/"assets/lake.jpg",
                        "-map", "0:a", "-map", "1:v", "-c:a", "libmp3lame", "-c:v", "copy",
                        "-disposition:v", "attached_pic", "-metadata", "title=湖边的风",
                        "-metadata", "artist=漫游者", target], check=True)
        first.unlink()
        first = target
    (Path(work) / "01.txt").write_text("skip non-audio sibling", encoding="utf8")
    with Window(exe, first, work) as w:
        if tagged:
            w.wait("cover=true")
        w.key(32)
        w.wait("paused=true")
        w.key(39)
        w.wait("gesture Tap(1)")
        w.key(32)
        w.wait("music next")
        w.wait("ready 2 ")
        assert "open 2 Music" in w.trace()
        w.key(33)
        w.wait("ready 3 ")
        assert "open 3 Music" in w.trace()
        print("PASS  audio, pause, seek, automatic next track, previous track")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=Path)
    exe = parser.parse_args().executable.resolve(strict=True)
    for check in [documents, audio]:
        with tempfile.TemporaryDirectory(prefix="LumaView-qa-") as work:
            check(exe, work)
