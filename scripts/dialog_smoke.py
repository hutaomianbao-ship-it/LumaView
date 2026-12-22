"""Exercise the app's own menus and dialogs on disposable text files."""
import sys
from doc_music_smoke import (time, tempfile, USER, Path, Window, wt, c,
                             control, click_bottom, text_of)


def popup(w, title, cls='#32770'):
    for _ in range(80):
        handle = USER.FindWindowW(cls, title)
        if handle:
            pid = wt.DWORD()
            USER.GetWindowThreadProcessId(wt.HWND(handle), c.byref(pid))
            if pid.value == w.app.pid:
                time.sleep(.16)
                return wt.HWND(handle)
        time.sleep(.025)
    raise AssertionError((title, w.trace()[-500:]))


def choose(h, button):
    child = wt.HWND(USER.GetDlgItem(h, button))
    assert child and USER.PostMessageW(child, 0xf5, 0, 0)
    time.sleep(.23)


def change(w):
    src = control(w, 2041)
    USER.SendMessageW(src, 177, 0, 0)
    USER.SendMessageW(src, 194, 1, c.c_wchar_p('新增'))
    assert text_of(src).startswith('新增')


def check(exe, capture=lambda h, name: None):
    with tempfile.TemporaryDirectory() as tmp:
        for theme in ('dark', 'light'):
            path = Path(tmp) / ('测试文档-' + theme + '.txt')
            path.write_bytes('原文'.encode('utf-8'))
            dest = path.with_name('副本-' + theme + '.txt')
            with Window(exe, path, tmp, background=True) as w:
                if theme == 'light':
                    w.key(ord('T'))
                click_bottom(w, 270)
                capture(popup(w, '选择编码', 'LumaView.Context'), theme + '-encoding')
                w.key(36)
                w.key(13)
                assert text_of(control(w, 2041)) == '原文'
                click_bottom(w, 75)
                capture(popup(w, '保存选项', 'LumaView.Context'), theme + '-menu')
                w.key(36)
                w.key(13)
                dlg = popup(w, '另存为')
                capture(dlg, theme + '-save')
                edit = wt.HWND(USER.GetDlgItem(dlg, 101))
                assert USER.PostMessageW(edit, 0x100, 13, 0)
                prompt = popup(w, '替换已有文件吗？')
                capture(prompt, theme + '-replace')
                choose(prompt, 2)
                dlg = popup(w, '另存为')
                assert USER.SendMessageW(wt.HWND(USER.GetDlgItem(dlg,101)),12,0,c.c_wchar_p('invalid?.txt'))
                assert text_of(wt.HWND(USER.GetDlgItem(dlg,101)))=='invalid?.txt'
                choose(dlg, 1)
                warning = popup(w, '文档提示')
                capture(warning, theme + '-error')
                choose(warning, 1)
                dlg = popup(w, '另存为')
                assert USER.PostMessageW(wt.HWND(USER.GetDlgItem(dlg, 101)), 0x100, 27, 0)
                time.sleep(.24)
                assert not USER.IsWindow(dlg)
                assert path.read_bytes() == '原文'.encode()
                change(w)
                w.post(0x10)
                confirm = popup(w, '要保存更改吗？')
                capture(confirm, theme + '-confirm')
                choose(confirm, 2)
                assert text_of(control(w, 2041)) == '新增原文'
                click_bottom(w, 75)
                popup(w, '保存选项', 'LumaView.Context')
                w.key(35)
                w.post(0x200, 0, 0)  # pointer outside must not reset keyboard choice
                w.key(13)
                dlg = popup(w, '另存为 UTF-8')
                assert USER.SendMessageW(wt.HWND(USER.GetDlgItem(dlg,101)),12,0,c.c_wchar_p(dest.name))
                choose(dlg, 1)
                w.wait('text saved')
                assert dest.read_bytes() == '新增原文'.encode()
                assert path.read_bytes() == '原文'.encode()
                change(w)
                w.post(0x10)
                choose(popup(w, '要保存更改吗？'), 7 if theme == 'light' else 1)
                w.app.wait(5)
                assert dest.read_text(encoding='utf-8') == ('新增原文' if theme == 'light' else '新增新增原文')
                print('PASS', theme, 'menus, save as, replace cancel, validation, close', flush=True)


if __name__ == '__main__':
    check(Path(sys.argv[1]).resolve())

