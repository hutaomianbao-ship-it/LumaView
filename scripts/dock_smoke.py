"""Verify the Dock on the first painted frame after a switch and after idle."""
import argparse
import shutil
import wave
from smoke import Window, ROOT, Path, USER, wt, xy, time, tempfile, window_rect
from compact_smoke import viewport, move
from doc_music_smoke import control


def check(exe, folder, source, ext):
    folder.mkdir()
    for n in ('a','b','c'):
        path = folder / (n + ext)
        if source:
            shutil.copyfile(source, path)
        elif ext == '.wav':
            with wave.open(str(path), 'wb') as stream:
                stream.setparams((1, 2, 22050, 0, 'NONE', ''))
                stream.writeframes(bytes(30*22050*2))
        else:
            path.write_text('# 测试\n\n文件切换', encoding='utf-8')
    with Window(exe, path, folder, background=True) as win:
        w,h = win.size()
        d = win.d
        center = (w//2,h//2)
        near = (w//2,h-33*d)
        def switched(n, visible):
            win.wait(f"ready {n} ")
            part = win.trace().split(f"ready {n} ")[-1]
            assert ("ready dock visible" if visible else "ready dock hidden") in part, win.trace()[-550:]

        move(win,*center,.75)
        win.key(34)
        switched(2,False)
        if ext=='.jpg':
            baseline = viewport(win,*near)
            win.click_at(w-36*d,(h+36*d)/2)
            switched(3,False)
            assert viewport(win,*near)==baseline
            move(win,12*d,h-14*d)
            assert viewport(win,*near)==baseline
        else:
            win.key(33)
            switched(3,False)
        if ext in ('.md','.txt'):
            child=control(win,2042 if ext=='.md' else 2041)
            x,y,right,bottom=window_rect(child)
            assert USER.PostMessageW(child,0x200,0,xy((right-x)/2,bottom-y-33*d))
            time.sleep(.16)
            assert window_rect(child) == (x,y,right,bottom), "dock resized text"
            layer=wt.HWND(USER.GetWindow(win.h,5))
            assert USER.GetWindowLongW(layer,-20)&0x80000 and USER.IsWindowVisible(layer)
            assert window_rect(layer)[2]-window_rect(layer)[0] < w
        else:
            move(win,*near)
        if ext=='.jpg':
            assert viewport(win,*near)!=baseline
        # In a background window TrackMouseEvent posts an immediate leave
        # because the real pointer belongs to the foreground app. Park the
        # simulated pointer at the final release position without moving it.
        win.post(0x202,0,xy(*near))
        for n in (4,5):
            win.key(34)
            switched(n,True)
            time.sleep(.67)
        if ext=='.jpg':
            assert viewport(win,*near)!=baseline
        move(win,*center,.84)
        win.key(33)
        switched(6,False)
        if ext=='.jpg':
            assert viewport(win,*near)==baseline
            win.click_at(w/2-95*d,h-32*d)
            switched(7,True)
            win.click_at(w/2-185*d,h-32*d)
            switched(8,True)
            print('PASS photo Dock next/previous click')
        print('PASS',ext,'hidden -> hidden, visible -> visible, away -> hidden',flush=True)


if __name__=='__main__':
    parser=argparse.ArgumentParser()
    parser.add_argument('exe',type=Path)
    parser.add_argument('--video',type=Path)
    args=parser.parse_args()
    with tempfile.TemporaryDirectory() as work:
        for ext,src in [('.jpg',ROOT/'assets/lake.jpg'),('.wav',None),('.md',None),('.txt',None)]:
            check(args.exe.resolve(),Path(work)/ext[1:],src,ext)
        if args.video:
            check(args.exe.resolve(),Path(work)/'video',args.video,args.video.suffix)

