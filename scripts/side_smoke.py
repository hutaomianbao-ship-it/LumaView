"""Verify hit testing, gestures and file selection in the outer fifths.
Pass the viewer EXE and optionally --video with a seekable local clip.
"""
import shutil
import wave
from smoke import Window, ROOT, USER, Path, argparse, xy, time, tempfile, bounds, window_rect
from layout_smoke import title


def rapid_video(exe, folder):
    """Real double-click message sequence, no motion or decoder wait between clicks."""
    with Window(exe, next(folder.glob("02.*")), folder, background=True) as win:
        seq, index = 1, 2
        for full in (False, True):
            if full:
                win.key(122, settle=.33)
            w,h=win.size()
            y=h/2 if full else (h+36*win.d)/2
            for direction in (1,-1):
                x=w-36*win.d if direction==1 else 36*win.d
                pos=xy(x,y)
                layer=None
                for i in range(6):
                    win.post(0x203 if i%2 else 0x201,1,pos)
                    if not full:
                        time.sleep(.012)
                    win.post(0x202,0,pos)
                    seq+=1
                    index=(index-1+direction)%3+1
                    time.sleep(.045)
                    win.wait(f"open {seq} Movie", .5)
                    assert win.size()==(w,h)
                    # Fullscreen receives real desktop motion when capture is
                    # released. Check the stationary layer in the background
                    # window and verify every activation in both modes.
                    if full:
                        continue
                    child=USER.GetWindow(win.h,5)
                    while child:
                        handle=type(win.h)(child)
                        left,top,right,bottom=window_rect(handle)
                        if (USER.GetWindowLongW(handle,-20)&0x80000 and USER.IsWindowVisible(handle)
                                and abs(right-left-56*win.d)<2):
                            break
                        child=USER.GetWindow(handle,2)
                    assert child and (layer is None or layer==child), ("arrow disappeared",seq,win.trace()[-550:])
                    layer=child
                win.wait(f"ready {seq} ",8)
                assert f"0{index}." in title(win)
                assert f"open {seq+1} " not in win.trace()
            print("PASS continuous video arrows", "fullscreen" if full else "window")


def check(exe, folder, kind):
    source = next(folder.glob("02.*"))
    with Window(exe, source, folder) as win:
        w, h = win.size()
        d = win.d
        cy = (h+36*d)/2 if kind != "music" else (h-36*d)/2
        wait = USER.GetDoubleClickTime()/1000 + .22
        seq = 1

        def opened(index):
            nonlocal seq
            seq += 1
            win.wait(f"ready {seq} ", 5)
            assert f"0{index}." in title(win), (title(win), win.trace()[-240:])

        def unchanged():
            time.sleep(wait)
            assert f"open {seq+1} " not in win.trace(), win.trace()[-350:]

        def double(x, y):
            for msg in (0x201, 0x202, 0x203, 0x202):
                win.post(msg, int(msg!=0x202), xy(x,y))
                time.sleep(.035)

        win.post(0x200, 0, xy(.1*w, cy))
        unchanged()
        win.click_at(w*.199, cy)
        opened(1)
        win.click_at(w*.801, cy)
        opened(2)
        win.click_at(w-36*d, cy)
        opened(3)
        win.click_at(w-36*d, cy)
        opened(1)
        win.click_at(36*d, cy)
        opened(3)
        print('PASS', kind, 'hover without navigation, both outer fifths, direct arrows and wrap')
        if kind == 'music':
            return

        win.click_at(w*.202, cy)
        unchanged()
        # A pan, including a coalesced release, must not navigate.
        win.post(0x201,1,xy(.1*w,cy))
        win.post(0x202,0,xy(.16*w,cy+24*d))
        unchanged()
        double(w*.88, cy)
        unchanged()
        if kind == 'video':
            assert window_rect(win.h)==bounds(win.monitor().screen)
            win.key(27, settle=.32)
        else:
            win.key(ord("0"))

        win.click_at(w-212*d,18*d)
        side = max(268*d, min(w*.31,328*d))
        win.click_at(side+(w-side)*.12,cy)
        opened(2)
        win.click_at(side-28*d,62*d)
        win.key(ord('H'))
        win.click_at(.9*w,h/2)
        opened(3)
        win.key(ord('H'))
        win.key(122,settle=.35)
        width,height=win.size()
        win.click_at(.12*width,height/2)
        opened(2)
        win.click_at(width-36*d,height/2)
        opened(3)
        win.key(27)
        print('PASS', kind, 'center, drag, double click, sidebar, clean and fullscreen')


if __name__=="__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('executable',type=Path)
    p.add_argument('--video',type=Path)
    args=p.parse_args()
    exe=args.executable.resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix='LumaView-side-') as tmp:
        for kind, src in [('photo',ROOT/'assets/lake.jpg'),('music',None),('video',args.video)]:
            if kind=='video' and not src:
                continue
            folder=Path(tmp)/kind
            folder.mkdir()
            for i in (1,2,3):
                if src:
                    shutil.copyfile(src,folder/f"0{i}{src.suffix}")
                else:
                    with wave.open(str(folder/f'0{i}.wav'),'wb') as stream:
                        stream.setparams((1,2,44100,0,'NONE',''))
                        stream.writeframes(bytes(30*44100*2))
            if kind=="video":
                rapid_video(exe,folder)
            check(exe,folder,kind)
