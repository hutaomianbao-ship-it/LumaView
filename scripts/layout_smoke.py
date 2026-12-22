"""Regression checks for file list placement and transitions into/out of fullscreen.

Run on Windows with the executable path and an optional seekable --video.
Only interacts with the launched process. Generates disposable image, text and audio files.
"""
import shutil
import wave
from smoke import (Path, ROOT, Window, USER, argparse, c, wt, xy, window_rect, bounds,
                   time, tempfile)

USER.FindWindowExW.restype = USER.GetDlgItem.restype = wt.HWND


def origin(win):
    pt = wt.POINT()
    assert USER.ClientToScreen(win.h, c.byref(pt))
    return pt


def child_left(win, kind):
    if kind == 'video':
        h = USER.FindWindowExW(win.h, None, 'Static', None)
    else:
        h = USER.GetDlgItem(win.h, 2042 if kind == 'md' else 2041)
    assert h and USER.IsWindowVisible(wt.HWND(h))
    return window_rect(wt.HWND(h))[0] - origin(win).x


def title(win):
    buf = c.create_unicode_buffer(1024)
    USER.GetWindowTextW(win.h, buf, len(buf))
    return buf.value


def sidebar(exe, work, path, kind):
    with Window(exe, path, work) as win:
        d = win.d
        w, h = win.size()
        side = max(268*d, min(w*.31, 328*d))
        if kind == 'video':
            win.key(32)
            win.wait('paused=true')
        win.click_at(w - 212*d, 18*d)
        if kind in ('txt', 'md', 'video'):
            assert abs(child_left(win, kind) - side) <= 1
        if kind != 'video':
            win.click_at(95*d, 190*d)
            win.wait('ready 2 ')
            assert '02.' in title(win), title(win)
            if kind == 'photo':
                point = origin(win)
                win.post(0x20A, (-120 & 0xffff) << 16, xy(point.x+80*d, point.y+200*d))
                time.sleep(.16)
                win.click_at(95*d, 126*d)
                win.wait('ready 3 ')
                assert '04.' in title(win), title(win)
                # Jump to the bottom using the scrollbar on the left panel.
                win.click_at(side-9*d, h-70*d)
                win.click_at(95*d, 126*d)
                win.wait('ready 4 ')
                rows = max(1, int((h/d-36-56-64)//64))
                assert f'{14-rows:02d}.' in title(win), title(win)
        win.click_at(side-28*d, 62*d)
        if kind in ('txt', 'md', 'video'):
            assert child_left(win, kind) == 0
        else:
            win.click_at(95*d, 126*d)
            unexpected = 'ready 3 ' if kind == 'wav' else 'ready 5 '
            assert unexpected not in win.trace()
        print('PASS left file list and close', kind)


def transitions(exe, work, path, *, video=False):
    with Window(exe, path, work) as win:
        normal = window_rect(win.h)
        screen = bounds(win.monitor().screen)

        def toggle(expected, key):
            first = window_rect(win.h)
            seen = [first]
            if key:
                win.post(0x100, key)
            else:
                x, y = win.size()
                win.post(0x203, 1, xy(x/2, y/2))
                win.post(0x202, 0, xy(x/2, y/2))
            start = time.monotonic()
            while time.monotonic() - start < .36:
                frame = window_rect(win.h)
                if frame != seen[-1]:
                    seen.append(frame)
                time.sleep(.0006)
            if key:
                win.post(0x101, key)
            assert seen == [first, expected], seen

        toggle(screen, 122)
        toggle(normal, 27)
        win.click_at(win.size()[0] - 60*win.d, 18*win.d)
        assert USER.IsZoomed(win.h)
        maximized = window_rect(win.h)
        # Double-click toggles fullscreen on video and zoom on stills.
        for key in ((0, 122, 0) if video else (122, 122)):
            toggle(screen, key)
            toggle(maximized, key)
            assert USER.IsZoomed(win.h)
        win.click_at(win.size()[0] - 60*win.d, 18*win.d)
        assert window_rect(win.h) == normal
        print('PASS fullscreen and back without intermediate normal window', path.name)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('executable', type=Path)
    parser.add_argument('--video', type=Path)
    args = parser.parse_args()
    exe = args.executable.resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix='LumaView-layout-') as work:
        for kind in ('photo', 'txt', 'md', 'wav'):
            directory = Path(work) / kind
            directory.mkdir()
            ext = 'jpg' if kind == 'photo' else kind
            for i in range(1, 14 if kind == 'photo' else 3):
                file = directory / f'{i:02d}.{ext}'
                if kind == 'photo':
                    shutil.copyfile(ROOT / 'assets/lake.jpg', file)
                elif kind == 'wav':
                    with wave.open(str(file), 'wb') as stream:
                        stream.setparams((1, 2, 44100, 0, 'NONE', ''))
                        stream.writeframes(bytes(8*44100*2))
                else:
                    file.write_text(f'# Example {i}', encoding='utf8')
            sidebar(exe, work, directory / f'01.{ext}', kind)
        transitions(exe, work, ROOT / 'assets/lake.jpg')
        if args.video:
            movie = args.video.resolve(strict=True)
            sidebar(exe, work, movie, 'video')
            transitions(exe, work, movie, video=True)
