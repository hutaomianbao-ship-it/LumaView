"""Check video fit, cover, dock clipping and resize via the running Windows app.
Requires ffmpeg on PATH. Only the launched process is captured.
"""
from smoke import (Window, Path, USER, GDI, wt, argparse, subprocess,
                   tempfile, time, dock_right, xy, window_rect)


def check(win):
    win.key(32)
    win.wait("paused=true")
    d = win.d
    USER.FindWindowExW.restype = wt.HWND
    clip = wt.HWND(USER.FindWindowExW(win.h, None, "Static", None))
    child = wt.HWND(USER.FindWindowExW(clip, None, "Static", None))
    assert clip and child

    def resize(w, h):
        assert USER.SetWindowPos(win.h, None, 0, 0, round(w*d), round(h*d), 0x16)
        time.sleep(.35)
        return win.size()

    def illuminated(x, y):
        w, h = win.size()
        data = win.region(round(x)-w//2, round(y)-h//2, 8)
        return sum(data[2::4]) / len(data[2::4]) > 100

    def dock():
        w, h = win.size()
        GDI.CreateRectRgn.restype = wt.HANDLE
        r = wt.HANDLE(GDI.CreateRectRgn(0, 0, 0, 0))
        try:
            assert USER.GetWindowRgn(clip, r) > 1
            y = h-round((36+33)*d)
            assert not GDI.PtInRegion(r, w//2, y)
            assert GDI.PtInRegion(r, 5, y)
            assert GDI.PtInRegion(r, w//2, h-round(40*d))
        finally:
            GDI.DeleteObject(r)

    w, h = resize(600, 560)
    assert illuminated(w/2, h/2)
    assert not illuminated(w/2, 70*d)
    initial = window_rect(child)
    win.click_at(dock_right(win, 644)-109*d, h-33*d)
    dock()
    assert illuminated(w/2, 70*d), win.trace()[-700:]
    assert window_rect(child) == initial
    win.key(ord("V"), settle=.32)
    assert not illuminated(w/2, 70*d)
    win.key(ord("V"), settle=.32)
    w, h = resize(880, 365)
    assert illuminated(35*d, h/2), win.trace()[-700:]
    win.post(0x200, 0, xy(w/2, h-33*d))
    time.sleep(.24)
    dock()
    assert illuminated(w/2, h-6*d) and illuminated(25*d, h-33*d)
    win.click_at(dock_right(win, 644)-109*d, h-33*d)
    assert not illuminated(35*d, h/2)
    assert illuminated(w/2, h/2)
    print("PASS  original/fill via button and V, both resize axes and native dock region")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=Path)
    exe = parser.parse_args().executable.resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="LumaView-fit-") as work:
        movie = Path(work) / "16x9.mp4"
        subprocess.run(["ffmpeg", "-loglevel", "error", "-f", "lavfi", "-i",
                        "color=c=salmon:s=640x360:r=15:d=12", "-c:v", "mpeg4", movie],
                       check=True)
        with Window(exe, movie, work, background=True) as win:
            check(win)
