"""Pixel and window checks for the compact viewer. Requires desktop composition.
Run with the EXE path and optionally --video PATH. The viewer stays behind other
windows and only its own window is captured.
"""
from smoke import (Window, ROOT, USER, c, wt, Path, xy, window_rect, check_pan,
                   compare, tempfile, time, argparse)


def move(win, x, y, delay=.11):
    win.post(0x200, 0, xy(x, y))
    time.sleep(delay)


def viewport(win, x, y, radius=12):
    width, height = win.size()
    return win.region(round(x) - width//2, round(y) - height//2, radius)


def overview(win):
    win.key(ord('1'))
    anchor = win.region()
    d = win.d
    # The thumbnail's left edge is x=17, top is y=53, width is 116 DIPs.
    ax, ay = 75*d, (53+116*9/32)*d
    win.click_at(117*d, ay)
    assert win.region() != anchor
    win.key(ord('C'))
    compare(anchor, win.region())
    # Exercise capture, drag outside the frame, and a coalesced final motion.
    move(win, ax, ay)
    win.post(0x201, 1, xy(ax, ay))
    win.post(0x200, 1, xy(ax-10*d, ay+3*d))
    win.post(0x202, 0, xy(ax-22*d, ay+6*d))
    time.sleep(.21)
    assert win.region() != anchor
    win.key(ord('C'))
    compare(anchor, win.region())
    win.key(ord('0'))
    print("PASS  overview click, viewport drag and return to center")


def controls(win, video=False):
    w, h = win.size()
    d = win.d
    assert w <= 736*d+1 and h <= 450*d+1
    center = win.region()
    assert len(set(center)) > 3, "PrintWindow did not return an image"
    area = lambda: viewport(win, w/2, h - (33 if video else 32)*d, 14)
    move(win, w//2, h-63*d, .23)
    bar = area()
    move(win,w//2,h//2,2.14)
    hidden = area()
    assert hidden != bar, "controls did not hide"
    compare(win.region(), center)
    move(win,w//2,h-63*d,.23)
    assert area() == bar, "controls did not return"
    compare(win.region(), center)
    print("PASS  window",win.size(),"at",round(d*100),"% DPI, bottom reveal and idle, no image shift")
    original = window_rect(win.h)
    pos = xy(w//2,h//2)
    top = viewport(win,w//2,16*d)
    win.key(ord("H"))
    win.wait("clean window true")
    time.sleep(.3)
    assert window_rect(win.h)==original
    assert top != viewport(win, w//2, 16*d)
    plain = win.region()
    if not video:
        check_pan(win,"H clean window")
    win.key(9)
    compare(win.region(),plain)
    win.key(27)
    win.wait("clean window false")
    assert window_rect(win.h)==original
    compare(win.region(),center)
    win.key(ord('H'))
    assert window_rect(win.h)==original
    compare(win.region(),plain)
    win.key(ord('H'))
    compare(win.region(),center)
    print("PASS  Tab, Esc and H, stable window bounds and content")


def photo(exe, work):
    with Window(exe, ROOT/'assets/mark.png',work,background=True) as win:
        check_pan(win, "small")
    with Window(exe, ROOT/'assets/lake.jpg',work,background=True) as win:
        controls(win)
        overview(win)
        check_pan(win, "fit")
        win.key(ord('1'))
        check_pan(win, "1:1",skip_moves=True)
        win.key(ord('R'))
        check_pan(win, "rotation",double=True)
        win.key(ord('R'))
        win.key(ord('R'))
        win.key(ord('R'))
        for msg in (0x1f, 8):
            before = win.region()
            pos = xy(win.size()[0]//2,win.size()[1]//2)
            win.post(0x201,1,pos)
            win.post(msg)
            win.post(0x200,0,pos+110)
            win.post(0x202,0,pos+110)
            time.sleep(.18)
            compare(before,win.region())
        print("PASS  cancel/focus loss removes capture")
        assert USER.SetWindowPos(win.h, None, 0,0,round(540*win.d),round(350*win.d),0x16)
        time.sleep(.19)
        check_pan(win, "minimum size")
        for y, hit in [(18,2),(35,2),(37,1)]:
            pt = wt.POINT(win.size()[0]//2,round(y*win.d))
            assert USER.ClientToScreen(win.h,c.byref(pt))
            assert USER.SendMessageW(win.h,0x84,0,xy(pt.x,pt.y))==hit
        print("PASS  36-DIP title bar, resize, caption boundary")


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("executable", type=Path)
    p.add_argument("--video", type=Path)
    args=p.parse_args()
    exe=args.executable.resolve(strict=True)
    print("Testing",exe)
    with tempfile.TemporaryDirectory(prefix="LumaView-window-") as work:
        photo(exe,work)
        if args.video:
            with Window(exe,args.video.resolve(strict=True),work,background=True) as win:
                win.key(32,settle=.35)
                win.wait("paused=true")
                controls(win,True)


if __name__=="__main__":
    main()
