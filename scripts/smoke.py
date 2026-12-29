"""Black-box Windows smoke test. Python 3.10+, no additional packages required.

Run on an interactive desktop. Only the viewer process that we launch is sent
window messages. Read pixels with PrintWindow, without capturing the desktop.
Optionally supply a local 25+ s video with a seekable timeline via --video.
"""
import argparse
import ctypes as c
import ctypes.wintypes as wt
import os
from pathlib import Path
import re
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
USER = c.windll.user32
GDI = c.windll.gdi32
KERNEL = c.windll.kernel32
USER.SetProcessDpiAwarenessContext(c.c_void_p(-4))
USER.FindWindowW.restype = USER.GetWindow.restype = wt.HWND
USER.GetWindowDC.restype = GDI.CreateCompatibleDC.restype = wt.HDC
GDI.CreateCompatibleBitmap.restype = GDI.SelectObject.restype = wt.HANDLE


def dock_right(win, max_width):
    width = win.size()[0]
    return (width + min(max_width * win.d, width - 32 * win.d)) / 2


def xy(x, y):
    return (round(x) & 65535) | ((round(y) & 65535) << 16)


class MonitorInfo(c.Structure):
    _fields_ = [("size", wt.DWORD), ("screen", wt.RECT), ("work", wt.RECT), ("flags", wt.DWORD)]


def bounds(r):
    return r.left, r.top, r.right, r.bottom


def window_rect(hwnd):
    r = wt.RECT()
    assert USER.GetWindowRect(hwnd, c.byref(r))
    return bounds(r)


class Window:
    def __init__(self, exe, path, work, *, background=False):
        self.log = Path(work) / "trace.txt"
        self.log.write_bytes(b"")
        # Give each test a private instance lock and settings, even if the
        # installed viewer is already running in the notification area.
        env = dict(os.environ, LUMAVIEW_TRACE=str(self.log), LOCALAPPDATA=str(Path(work).resolve()))
        startup = subprocess.STARTUPINFO()
        if background:
            startup.dwFlags |= subprocess.STARTF_USESHOWWINDOW
            startup.wShowWindow = 4  # SW_SHOWNOACTIVATE
        # A shell-extension helper may briefly outlive the window. Its working
        # directory must not keep the temporary test profile locked.
        self.app = subprocess.Popen([exe, path], env=env, cwd=Path(exe).parent, startupinfo=startup)
        self.h = None
        try:
            buf = c.create_unicode_buffer(32768)
            size = wt.DWORD(len(buf))
            assert KERNEL.QueryFullProcessImageNameW(wt.HANDLE(self.app._handle), 0, buf, c.byref(size))
            assert Path(buf.value).samefile(exe), buf.value
            self.wait("ready 1 ")
            USER.FindWindowExW.restype = wt.HWND
            h = USER.FindWindowExW(None, None, "LumaView.Main", None)
            while h:
                pid = wt.DWORD()
                USER.GetWindowThreadProcessId(h, c.byref(pid))
                if pid.value == self.app.pid:
                    self.h = wt.HWND(h)
                    break
                h = USER.FindWindowExW(None, wt.HWND(h), "LumaView.Main", None)
            assert self.h, "No window for launched PID"
            if background:
                assert USER.SetWindowPos(self.h, 1, 0, 0, 0, 0, 0x13)  # HWND_BOTTOM, no activation
            self.d = USER.GetDpiForWindow(self.h) / 96
            time.sleep(.16)
        except BaseException:
            self.close()
            raise

    def trace(self):
        return self.log.read_text(encoding="utf8")

    def wait(self, phrase, timeout=12):
        start = time.monotonic()
        while time.monotonic() - start < timeout:
            trace = self.trace()
            if phrase in trace:
                return
            assert self.app.poll() is None and "error " not in trace, trace[-800:]
            time.sleep(.02)
        raise TimeoutError(self.trace()[-800:])

    def post(self, msg, w=0, l=0):
        assert USER.PostMessageW(self.h, msg, w, l), msg

    def key(self, vk, duration=.03, settle=.13):
        self.post(0x100, vk)
        time.sleep(duration)
        self.post(0x101, vk)
        time.sleep(settle)

    def size(self):
        r = wt.RECT()
        assert USER.GetClientRect(self.h, c.byref(r))
        return r.right, r.bottom

    def click_at(self, x, y):
        self.post(0x200, 0, xy(x, y))
        time.sleep(.07)  # allow the windowed controls to appear
        self.post(0x201, 1, xy(x, y))
        time.sleep(.04)
        self.post(0x202, 0, xy(x, y))
        time.sleep(.28)

    def monitor(self):
        USER.MonitorFromWindow.restype = wt.HANDLE
        info = MonitorInfo()
        info.size = c.sizeof(info)
        screen = wt.HANDLE(USER.MonitorFromWindow(self.h, 2))
        assert USER.GetMonitorInfoW(screen, c.byref(info))
        return info

    def region(self, dx=0, dy=0, radius=76):
        """Take a physical-pixel region, independent of UI status and trace fields."""
        w, h = self.size()
        dc = wt.HDC(USER.GetWindowDC(self.h))
        mem = wt.HDC(GDI.CreateCompatibleDC(dc))
        bitmap = wt.HANDLE(GDI.CreateCompatibleBitmap(dc, w, h))
        prev = wt.HANDLE(GDI.SelectObject(mem, bitmap))
        try:
            assert USER.PrintWindow(self.h, mem, 2)
            data = c.create_string_buffer(w * h * 4)
            assert GDI.GetBitmapBits(bitmap, len(data), data) == len(data)
            left, top = w // 2 + dx - radius, h // 2 + dy - radius
            assert 0 <= left and left + 2 * radius <= w and 0 <= top and top + 2 * radius <= h
            return b"".join(data[i:i + 8 * radius]
                            for i in (4 * (y * w + left) for y in range(top, top + 2 * radius)))
        finally:
            GDI.SelectObject(mem, prev)
            GDI.DeleteObject(bitmap)
            GDI.DeleteDC(mem)
            USER.ReleaseDC(self.h, dc)

    def drag(self, dx, dy, double=False, skip_moves=False):
        w, h = self.size()
        x, y = w // 2, h // 2
        self.post(0x200, 0, xy(x, y))
        self.post(0x203 if double else 0x201, 1, xy(x, y))
        if not skip_moves:
            for i in range(1, 10):
                self.post(0x200, 1, xy(x + dx * i / 10, y + dy * i / 10))
                time.sleep(.017)
        self.post(0x202, 0, xy(x + dx, y + dy))
        time.sleep(.2)

    def close(self):
        if self.app.poll() is None:
            if self.h:
                self.post(0x8000 + 21)  # tray::QUIT. WM_CLOSE only hides the window.
            else:
                self.app.terminate()
        try:
            self.app.wait(5)
        except subprocess.TimeoutExpired:
            self.app.terminate()
            self.app.wait(5)
            raise

    def __enter__(self):
        return self

    def __exit__(self, kind, value, traceback):
        self.close()
        if not kind:
            assert self.app.returncode == 0, self.app.returncode


def compare(before, after):
    if before == after:
        return
    error = sum(abs(u - v) for u, v in zip(before, after)) / len(before)
    assert error < .35, f"Pixel alignment error {error:.3f}"


def check_pan(win, name, **flags):
    before = win.region()
    win.drag(102, 55, **flags)
    assert before != win.region(), "Picture did not move"
    compare(before, win.region(102, 55))
    win.key(ord('C'))
    compare(before, win.region())
    print(f"PASS  {name}, drag (102, 55) and recenter")


def fullscreen(win, movie):
    """Exercise the full-screen controls on the photo dock and the transport."""
    info = win.monitor()
    screen, work = bounds(info.screen), bounds(info.work)
    normal = window_rect(win.h)
    w, h = win.size()

    def enter():
        width, height = win.size()
        if movie:
            win.click_at(dock_right(win, 644) - 23 * win.d, height - 33 * win.d)
        else:
            win.click_at(width / 2 + 184 * win.d, height - 32 * win.d)
        assert not USER.IsZoomed(win.h)
        assert USER.GetWindowLongW(win.h, -16) & 0x80000000
        assert window_rect(win.h) == screen, (window_rect(win.h), screen)
        assert win.size() == (screen[2] - screen[0], screen[3] - screen[1])

    def verify_surface():
        if movie:
            USER.FindWindowExW.restype = wt.HWND
            clip = wt.HWND(USER.FindWindowExW(win.h, None, "Static", None))
            child = wt.HWND(USER.FindWindowExW(clip, None, "Static", None))
            assert clip and child and window_rect(child) == screen
            return window_rect(clip)

    enter()
    W, H = win.size()
    if movie:
        assert verify_surface() == screen
    baseline = win.region()
    def edges():
        return (win.region(dy=20 - H//2, radius=14), win.region(dy=H//2 - round(32*win.d), radius=14))

    top, bottom = edges()
    def move(x, y):
        win.post(0x200, 0, xy(x, y))

    # Even a large sweep through the middle or briefly touching an edge is inert.
    for x, y in [(W/3,H/3),(W/2,5),(W/2,H/3),(W/2,H-7),(W/3,H/2)]:
        move(x, y)
        time.sleep(.03)
    time.sleep(.46)
    assert edges() == (top, bottom)
    hover = (W/2, H-32*win.d)
    move(*hover)
    time.sleep(.54)
    shown = edges()
    assert shown[0] == top and shown[1] != bottom, "bottom-only reveal "+win.trace()[-900:]
    compare(baseline, win.region())
    verify_surface()
    time.sleep(1.98)
    assert edges()[1] != bottom, "dock disappeared while hovered"
    move(W/2, H/2)
    time.sleep(2.05)
    assert edges() == (top, bottom), "dock did not hide after leaving"
    for i in range(10):
        move(hover[0] + i%4, hover[1])
        time.sleep(.048)
    assert edges() == (top, bottom), "jitter reopened dock "+win.trace()[-2400:]
    move(W/3, 16)
    time.sleep(.54)
    shown = edges()
    assert shown[0] != top and shown[1] == bottom, "title-only reveal "+win.trace()[-900:]
    verify_surface()
    compare(baseline, win.region())
    win.key(27, settle=.35)
    assert win.size() == (w,h) and window_rect(win.h) == normal
    print("PASS  fullscreen, edge dwell, no jitter, hover hold and stable content", screen)
    win.click_at(w - 60*win.d, 18*win.d)
    assert USER.IsZoomed(win.h)
    assert win.size() == (work[2]-work[0], work[3]-work[1])
    enter()
    verify_surface()
    win.key(27, settle=.38)
    assert USER.IsZoomed(win.h) and win.size() == (work[2]-work[0], work[3]-work[1])
    win.click_at(win.size()[0] - 60*win.d, 18*win.d)
    assert not USER.IsZoomed(win.h)
    assert window_rect(win.h) == normal
    print("PASS  maximize -> fullscreen -> maximize -> restore", work)


def photos(exe, work):
    with Window(exe, ROOT / "assets/mark.png", work) as win:
        check_pan(win, "small")
    with Window(exe, ROOT / "assets/lake.jpg", work) as win:
        width, h = win.size()
        for y, expected in [(18, 2), (35, 2), (37, 1)]:
            p = wt.POINT(width // 2, round(y * win.d))
            assert USER.ClientToScreen(win.h, c.byref(p))
            assert USER.SendMessageW(win.h, 0x84, 0, xy(p.x, p.y)) == expected
        check_pan(win, "fit")
        win.key(ord('1'))
        check_pan(win, "actual", skip_moves=True)
        win.key(ord('R'))
        check_pan(win, "rotated", double=True)
        for msg in (0x1f, 8):
            before = win.region()
            pos = xy(width // 2, h // 2)
            win.post(0x201, 1, pos)
            win.post(msg)
            win.post(0x200, 0, xy(width // 2 + 100, h // 2))
            win.post(0x202, 0, xy(width // 2 + 100, h // 2))
            time.sleep(.15)
            compare(before, win.region())
        print("PASS  caption boundary and capture cancellation")
        win.key(122, settle=.32)
        check_pan(win, "fullscreen")
        before = win.region()
        win.post(0x200, 0, xy(win.size()[0] / 2, 20 * win.d))
        time.sleep(.25)
        compare(before, win.region())
        win.key(27, settle=.28)
        assert win.size() == (width, h)
        print("PASS  fullscreen controls leave picture anchored")
        fullscreen(win, False)


def video(exe, path, work):
    with Window(exe, path, work) as win:
        def state():
            matches = re.findall(r"pos (\d+\.\d+) paused=(true|false)", win.trace())
            return float(matches[-1][0]), matches[-1][1] == "true"

        def paused():
            pos, stopped = state()
            assert stopped, win.trace()[-350:]
            return pos

        win.key(32, settle=.4)
        start = paused()
        fullscreen(win, True)
        for step, vk in [(5, 39), (10, 39), (5, 37)]:
            win.key(vk, settle=.35)
            assert abs(paused() - start - step) < .25, win.trace()[-350:]
        print("PASS  paused video, tap right/right/left (+5/+5/-5 s)")
        for direction, key in [(1, 39), (-1, 37)]:
            pos = paused()
            win.key(key, duration=1.85, settle=.5)
            delta = (paused() - pos) * direction
            events = re.findall(r"(\d+) gesture (Begin\(-?1\)|End)", win.trace())
            assert events[-2][1] == f"Begin({direction})" and events[-1][1] == "End"
            elapsed = (int(events[-1][0]) - int(events[-2][0])) / 1000
            # Allow for decoder latency on pause / resumption.
            assert 2.15 < delta / elapsed < 3.65, (direction, delta, elapsed)
            print(f"PASS  hold {direction:+d}, {delta:.2f} s in {elapsed:.2f} s, pause restored")
        win.key(32, settle=.3)
        win.post(0x100, 39)
        time.sleep(.9)
        win.post(8)
        time.sleep(.28)
        win.post(0x101, 39)
        at, stopped = state()
        time.sleep(.8)
        now, stopped_now = state()
        assert not stopped and not stopped_now and .49 < now - at < 1.18, (at, now)
        assert win.trace().count("gesture End") == 3
        print("PASS  focus loss restores normal playback")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("executable", type=Path)
    p.add_argument("--video", type=Path)
    args = p.parse_args()
    exe = args.executable.resolve(strict=True)
    print("Verifying PID and image path for", exe)
    with tempfile.TemporaryDirectory(prefix="LumaView-smoke-") as work:
        photos(exe, work)
        if args.video:
            video(exe, args.video.resolve(strict=True), work)


if __name__ == "__main__":
    main()
