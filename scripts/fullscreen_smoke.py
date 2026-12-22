"""Exercise the maximize button, bottom fullscreen button and repeated navigation.
Uses isolated temporary files. Supply a seekable local video via --video.
"""
import shutil
import wave
from smoke import (c, Path, ROOT, Window, USER, GDI, argparse, wt, xy, window_rect, bounds,
                   dock_right, time, tempfile)


def check_corners(win, rounded):
    pref = c.c_int()
    result = c.windll.dwmapi.DwmGetWindowAttribute(win.h, 33, c.byref(pref), 4)
    if result == 0:
        assert pref.value == (2 if rounded else 1), pref.value
    else:
        GDI.CreateRectRgn.restype = wt.HANDLE
        region = wt.HANDLE(GDI.CreateRectRgn(0, 0, 0, 0))
        try:
            has_region = USER.GetWindowRgn(win.h, region) > 1
            assert has_region == rounded
            if rounded:
                assert not GDI.PtInRegion(region, 0, 0)
        finally:
            GDI.DeleteObject(region)
    if rounded:
        x, y, right, bottom = window_rect(win.h)
        offset = round(4 * win.d)
        for left, top, code in [(True, True, 13), (False, True, 14),
                                (True, False, 16), (False, False, 17)]:
            pt = xy(x + offset if left else right - offset,
                    y + offset if top else bottom - offset)
            assert USER.SendMessageW(win.h, 0x84, 0, pt) == code


def check(exe, path, work, kind):
    with Window(exe, path, work) as win:
        movie = kind == 'video'
        music = kind == 'music'
        d = win.d
        normal = window_rect(win.h)
        check_corners(win, True)
        screen = bounds(win.monitor().screen)
        if movie or music:
            win.key(32)
            win.wait("paused=true")

        def full_button():
            w, h = win.size()
            if movie or music:
                return dock_right(win, 644 if movie else 606)-23*d, h-33*d
            return w/2+184*d, h-32*d

        win.click_at(win.size()[0]-60*d, 18*d)
        assert USER.IsZoomed(win.h)
        maximized = window_rect(win.h)
        check_corners(win, False)
        win.click_at(*full_button())
        check_corners(win, False)
        assert window_rect(win.h) == screen and not USER.IsZoomed(win.h)
        w, h = win.size()

        def reveal():
            win.post(0x200, 0, xy(w/2, h/2))
            time.sleep(.14)
            win.post(0x200, 0, xy(w/2, h-30*d))
            time.sleep(.56)

        if not music:
            reveal()
            win.wait("fullscreen controls Dock", 2)
            if movie:
                prev, nxt, y = w/2-74*d, w/2+74*d, h-33*d
            else:
                prev, nxt, y = w/2-185*d, w/2-95*d, h-32*d

            win.click_at(nxt, y)
            win.wait("ready 2 ", 5)
            # Second click at the identical point, without re-entering the edge.
            for i, x in enumerate([nxt, prev, prev], start=3):
                if i == 4:
                    time.sleep(2.15)
                assert "fullscreen controls Hidden" not in win.trace(), win.trace()[-360:]
                win.click_at(x, y)
                win.wait(f"ready {i} ", 4)
                # ReleaseCapture may inject the physical cursor position.
                # Restore the simulated pointer once before testing idle.
                win.post(0x200, 0, xy(x, y))
            time.sleep(2.12)
            assert "fullscreen controls Hidden" not in win.trace()
            if movie:
                USER.FindWindowExW.restype = wt.HWND
                clip = wt.HWND(USER.FindWindowExW(win.h, None, "Static", None))
                GDI.CreateRectRgn.restype = wt.HANDLE
                r = wt.HANDLE(GDI.CreateRectRgn(0, 0, 0, 0))
                try:
                    assert USER.GetWindowRgn(clip, r) > 1
                    assert not GDI.PtInRegion(r, round(prev), round(y))
                finally:
                    GDI.DeleteObject(r)
            win.post(0x200, 0, xy(w/2, h/2))
            time.sleep(.24)
            assert "fullscreen controls Hidden" not in win.trace()
            win.wait("fullscreen controls Hidden", 3)
            reveal()
            print('PASS', kind, 'consecutive next/previous, stationary hover, leave and reveal')
        else:
            reveal()
        win.click_at(*full_button())
        check_corners(win, False)
        assert USER.IsZoomed(win.h) and window_rect(win.h) == maximized
        win.click_at(win.size()[0]-60*d, 18*d)
        check_corners(win, True)
        assert window_rect(win.h) == normal
        win.click_at(*full_button())
        check_corners(win, False)
        assert window_rect(win.h) == screen
        win.key(27, settle=.35)
        check_corners(win, True)
        assert window_rect(win.h) == normal
        assert "draw error" not in win.trace()
        print('PASS', kind, 'maximize -> dock fullscreen -> dock exit; normal -> fullscreen -> Esc')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('executable', type=Path)
    parser.add_argument('--video', type=Path)
    args = parser.parse_args()
    exe = args.executable.resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix='LumaView-full-') as tmp:
        root = Path(tmp)
        music = root / 'silence.wav'
        with wave.open(str(music), 'wb') as stream:
            stream.setparams((1, 2, 44100, 0, 'NONE', ''))
            stream.writeframes(bytes(30*44100*2))
        check(exe, music, tmp, 'music')
        for kind, source in [('photo', ROOT/'assets/lake.jpg'), ('video', args.video)]:
            if not source:
                continue
            folder = root/kind
            folder.mkdir()
            for i in range(3):
                shutil.copyfile(source, folder/f'{i}{source.suffix}')
            check(exe, folder/f'0{source.suffix}', tmp, kind)
