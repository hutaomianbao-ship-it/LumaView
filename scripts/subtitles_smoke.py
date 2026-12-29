"""Windows playback test for subtitle controls. Requires ffmpeg on PATH."""
from smoke import (Path, Window, USER, wt, c, time, tempfile, re, argparse,
                   xy, window_rect, dock_right, subprocess)


def clips(root):
    text = "1\n00:00:00,000 --> 00:00:29,000\n"
    internal = root / "internal.srt"
    internal.write_text(text + "INTERNAL\n", encoding="utf8")
    first, second = root / "01.mkv", root / "02.mp4"
    ffmpeg = ["ffmpeg", "-nostdin", "-loglevel", "error"]
    subprocess.run(ffmpeg + ["-f", "lavfi", "-i", "color=black:s=640x360:r=15:d=30",
                   "-i", internal, "-c:v", "mpeg4", "-c:s", "srt",
                   "-disposition:s:0", "default", first], check=True)
    subprocess.run(ffmpeg + ["-i", first, "-c:v", "copy", "-sn", second], check=True)
    for name in ["01.srt", "01.zh-CN.srt", "02.srt", "03.srt"]:
        (root / name).write_text(text + "EXTERNAL CAPTION\n", encoding="utf8")
    return first, second


def expect(win, visible, external, source):
    expected = f"visible={visible} external={external} source={source}".lower()
    limit = time.monotonic() + 3
    while time.monotonic() < limit:
        lines = re.findall(r"subtitles (.*)", win.trace())
        if lines and lines[-1].lower() == expected:
            return
        time.sleep(.03)
    raise AssertionError((expected, win.trace()[-600:]))


def popup(win, full=False):
    w, h = win.size()
    d = win.d
    if full:
        win.post(0x200, 0, xy(w * .55, h - 18 * d))
        time.sleep(.55)
    x = dock_right(win, 644) - (183.5 if w / d < 604 else 203) * d
    win.click_at(x, h - 33 * d)
    menu = USER.FindWindowW("LumaView.Context", "字幕设置")
    pid = wt.DWORD()
    USER.GetWindowThreadProcessId(menu, c.byref(pid))
    assert menu and pid.value == win.app.pid, win.trace()[-600:]
    left, top, right, bottom = window_rect(wt.HWND(menu))
    origin = wt.POINT()
    assert USER.ClientToScreen(win.h, c.byref(origin))
    assert bottom <= origin.y + h - 40 * d
    return lambda row: win.click_at(right - origin.x - 32 * d, top - origin.y + (21 + row * 32) * d)


def check(exe, root):
    first, second = clips(root)
    with Window(exe, first, root) as win:
        win.key(32)
        win.wait("paused=true")
        expect(win, True, True, "External")
        toggle = popup(win)
        toggle(1)
        expect(win, True, False, "Embedded")
        toggle(0)
        expect(win, False, False, "Embedded")
        toggle(1)
        expect(win, False, True, "External")
        win.key(ord("S"))
        expect(win, True, True, "External")
        toggle(1)
        expect(win, True, False, "Embedded")
        win.key(27)
        paused = re.findall(r"pos ([0-9.]+) paused=true", win.trace())
        assert len(paused) > 1 and len(set(paused)) == 1, paused
        win.key(34)
        win.wait("ready 2 ")
        expect(win, True, False, "None")
        win.key(ord("S"))
        expect(win, False, False, "None")
        print("PASS  live changes, embedded fallback, pause, next file and visibility")

    with Window(exe, second, root) as win:
        expect(win, False, False, "None")
        win.key(ord("S"))
        win.key(ord("T"))
        assert USER.SetWindowPos(win.h, None, 0, 0, round(540*win.d), round(350*win.d), 0x16)
        time.sleep(.2)
        toggle = popup(win)
        toggle(1)
        expect(win, True, True, "External")
        toggle(1)
        expect(win, True, False, "None")
        win.key(27)
        win.key(122, settle=.45)
        popup(win, full=True)(1)
        expect(win, True, True, "External")
        print("PASS  persisted settings, small window, light theme, fullscreen and rescan")

    second.with_suffix(".srt").unlink()
    with Window(exe, second, root) as win:
        expect(win, True, True, "None")
        print("PASS  unrelated subtitle files ignored")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=Path)
    with tempfile.TemporaryDirectory(prefix="LumaView-subs-") as work:
        check(parser.parse_args().executable.resolve(strict=True), Path(work))
