"""Test the actual five-rate popup in a LumaView process started for this test.
Pass the executable and a seekable local video at least 25 seconds long.
"""
from smoke import (Path, Window, USER, wt, c, time, tempfile, re, argparse,
                   xy, window_rect, bounds, dock_right)

RATES = [2.0, 1.5, 1.0, 0.75, 0.5]


def menu(win):
    h = USER.FindWindowW("LumaView.Speed", None)
    while h:
        pid = wt.DWORD()
        USER.GetWindowThreadProcessId(h, c.byref(pid))
        if pid.value == win.app.pid:
            return wt.HWND(h)
        h = USER.GetWindow(h, 2)


def popup(win, full=False):
    w, h = win.size()
    if full:
        win.post(0x200, 0, xy(w*.55, h-18*win.d))
        time.sleep(.54)
    speed_offset = 142 if w / win.d < 604 else 154
    x, y = dock_right(win, 644) - speed_offset * win.d, h - 33 * win.d
    win.click_at(x, y)
    handle = menu(win)
    assert handle and USER.IsWindowVisible(handle), win.trace()[-750:]
    left, top, right, bottom = window_rect(handle)
    mon = win.monitor()
    a, b, r, d = bounds(mon.screen if full else mon.work)
    assert a <= left < right <= r and b <= top < bottom <= d
    origin = wt.POINT()
    assert USER.ClientToScreen(win.h, c.byref(origin))
    px, py = origin.x, origin.y
    assert abs((left + right) / 2 - px - x) < 2, ((left,right),px,x,window_rect(win.h))
    center = (top + bottom) / 2
    if b + 92*win.d < y+py < d - 92*win.d:
        assert abs(center - py - y) <= 1.5, "1.0× did not align with the speed button"
    return (left+right)*.5-px, center-py


def choose(win, point, i):
    x, y = point
    before = win.trace().count("speed selected ")
    win.click_at(x, y + (i-2)*32*win.d)
    assert not menu(win), win.trace()[-700:]
    rates = re.findall(r"speed selected ([0-9.]+)", win.trace())
    assert len(rates)==before+1 and float(rates[-1]) == RATES[i], rates


def all_rows(win, label, full=False):
    for i in range(5):
        point = popup(win, full)
        choose(win, point, i)
    print("PASS ",label,"all five speeds, correct anchoring and monitor bounds")


def check(exe, path, work):
    with Window(exe, path, work) as win:
        win.key(32, settle=.35)
        win.wait("paused=true")
        all_rows(win, "window")
        before = win.trace().count("speed selected ")
        popup(win)
        time.sleep(2.1)
        assert menu(win), "menu closed without a selection"
        win.key(27)
        assert not menu(win)
        popup(win)
        win.click_at(win.size()[0]//2, win.size()[1]//2)
        time.sleep(.35)
        assert not menu(win)
        assert win.trace().count("speed selected ")==before
        assert re.findall(r"paused=(true|false)", win.trace())[-1]=="true"
        print('PASS  idle, Esc, outside click, unchanged speed and pause')
        popup(win)
        win.key(36)
        win.key(40)
        win.key(13)
        assert not menu(win)
        assert re.findall(r"speed selected ([0-9.]+)", win.trace())[-1]=="1.5"
        win.key(32, settle=.32)
        def position():
            return float(re.findall(r"pos ([0-9.]+) paused=", win.trace())[-1])
        def rate():
            t0, p0 = time.monotonic(), position()
            time.sleep(1.1)
            return (position()-p0)/(time.monotonic()-t0)
        normal = rate()
        assert 1.25 < normal < 1.75, normal
        win.key(39, duration=1.3, settle=.35)
        forward = rate()
        win.key(37, duration=1.15, settle=.4)
        backward = rate()
        for value in [forward,backward]:
            assert 1.25 < value < 1.75, value
        print("PASS  1.5x before and after holding right/left", [round(k,2) for k in [normal,forward,backward]])
        win.key(32,settle=.3)
        win.click_at(win.size()[0]-60*win.d,18*win.d)
        assert USER.IsZoomed(win.h)
        all_rows(win,"maximized")
        win.key(122,settle=.4)
        all_rows(win,"fullscreen",True)
        win.key(27,settle=.35)
        assert USER.IsZoomed(win.h)


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("executable", type=Path)
    p.add_argument("video", type=Path)
    args=p.parse_args()
    with tempfile.TemporaryDirectory(prefix="LumaView-speed-") as work:
        check(args.executable.resolve(strict=True),args.video.resolve(strict=True),work)
