"""Test the owned context popup and PLIST viewer without copying or sharing."""
import plistlib
import sys
import tempfile
import time
from pathlib import Path
from smoke import USER, ROOT, Window, xy, wt, c, window_rect
from doc_music_smoke import control, text_of


def check(win, child=0, select=False, snapshot=None):
    target = control(win, child) if child else win.h
    if child:
        USER.SendMessageW(target, 0xb1, 0, 5)
    for msg, keys in [(0x204, 2), (0x205, 0)]:
        assert USER.PostMessageW(target, msg, keys, xy(90, 100))
    for _ in range(60):
        h = USER.FindWindowW("LumaView.Context", None)
        if h:
            pid = wt.DWORD()
            USER.GetWindowThreadProcessId(wt.HWND(h), c.byref(pid))
            if pid.value == win.app.pid:
                break
        time.sleep(.03)
    else:
        raise AssertionError(win.trace())
    h = wt.HWND(h)
    left, top, right, bottom = window_rect(h)
    assert abs(right-left-222*win.d) <= 1
    assert USER.IsWindowVisible(h)
    if child or select:
        # Selecting text adds a row, as does Clean for windowed images/video.
        # The optional Xiaomi action has a 32 DIP row and a 9 DIP separator.
        assert any(abs(bottom-top-n*win.d) <= 1 for n in (220, 261)), bottom-top
    win.key(36)
    win.key(40)
    win.key(40)
    if snapshot:
        snapshot(h)
    if select:
        pos = wt.POINT()
        assert USER.ClientToScreen(win.h, c.byref(pos))
        # Fullscreen is always above Clean, Open and Folder.
        win.click_at(left-pos.x+64*win.d, bottom-pos.y-126*win.d)
    else:
        win.key(27)
    assert not USER.IsWindow(h)
    assert "clean window true" not in win.trace()


def plists(exe, work):
    for fmt in (plistlib.FMT_XML, plistlib.FMT_BINARY):
        binary = fmt == plistlib.FMT_BINARY
        path = Path(work) / '测试.PLiST'
        content = dict(名称='文字 & 标点', values=[True, 123, b'abc'])
        if binary:
            content['ref'] = plistlib.UID(42)
        data = plistlib.dumps(content, fmt=fmt)
        path.write_bytes(data)
        with Window(exe, path, work, background=True) as win:
            src = control(win, 2041)
            text = text_of(src)
            assert '文字 &amp; 标点' in text and '<integer>123</integer>' in text, text
            assert bool(USER.GetWindowLongW(src, -16) & 0x800) == binary
            if binary:
                assert 'UID(42)' in text, text
            check(win, 2041)
        assert path.read_bytes() == data
        print("PASS", fmt)


if __name__ == '__main__':
    exe = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory() as tmp:
        plists(exe, tmp)
        doc = Path(tmp) / '测试 文档.md'
        doc.write_text('Hello Markdown', encoding='utf8')
        with Window(exe, doc, tmp, background=True) as win:
            check(win, 2042)
        for path in (ROOT/'assets/lake.jpg', *map(Path, sys.argv[2:])):
            with Window(exe, path.resolve(), tmp, background=True) as win:
                check(win, select=True)
                assert win.size()[0] == win.monitor().screen.right-win.monitor().screen.left
                check(win)
                win.key(0x7a)
                print("PASS", path.suffix, "window and fullscreen")

