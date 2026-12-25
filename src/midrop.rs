//! Optional Xiaomi Explorer integration. Menu construction never activates COM
//! or loads third-party code. Recheck on every opening and before invocation.
use std::path::{Component, Path, Prefix};
use windows::{
    core::{Result, GUID, HSTRING},
    Win32::{
        System::{
            Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
            Registry::*,
        },
        UI::Shell::{
            IExplorerCommand, IShellItem, IShellItemArray, SHCreateItemFromParsingName,
            SHCreateShellItemArrayFromShellItem, ECS_DISABLED, ECS_HIDDEN,
        },
    },
};

const MIDROP: GUID = GUID::from_u128(0x504d69c0_cb52_48df_b5b5_7161829fabc8);
const MENU: &str = r"*\shell\MiDropExtMenu";

pub(crate) fn registry_string(key: &str, name: &str) -> Option<String> {
    // RegGetValue expands REG_EXPAND_SZ and null-terminates the buffer.
    let mut buf = [0u16; 2048];
    let mut bytes = std::mem::size_of_val(&buf) as u32;
    unsafe {
        RegGetValueW(
            HKEY_CLASSES_ROOT,
            &HSTRING::from(key),
            &HSTRING::from(name),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
        .ok()
        .ok()?;
    }
    let end = buf.iter().position(|&v| v == 0)?;
    String::from_utf16(&buf[..end]).ok()
}

fn detect(read: impl Fn(&str, &str) -> Option<String>, is_file: impl Fn(&Path) -> bool) -> bool {
    let expected = format!("{{{MIDROP:?}}}");
    if !read(MENU, "ExplorerCommandHandler")
        .is_some_and(|id| id.trim().eq_ignore_ascii_case(&expected))
    {
        return false;
    }
    let Some(server) = read(&format!(r"CLSID\{expected}\InprocServer32"), "") else {
        return false;
    };
    let dll = Path::new(server.trim().trim_matches('"'));
    // Never probe a UNC path from the UI thread. Old versions sometimes
    // leave just the shell DLL behind when HyperConnect is updated.
    let Some(Component::Prefix(prefix)) = dll.components().next() else {
        return false;
    };
    dll.is_absolute()
        && matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
        && dll
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("MiDropShellExt.dll"))
        && is_file(dll)
        && is_file(&dll.with_file_name("MiDropTransfer.dll"))
}

pub fn installed() -> bool {
    detect(registry_string, Path::is_file)
}

fn command(path: &Path) -> Result<(IExplorerCommand, IShellItemArray)> {
    let path = std::path::absolute(path)?;
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None)?;
        let items: IShellItemArray = SHCreateShellItemArrayFromShellItem(&item)?;
        let command: IExplorerCommand = CoCreateInstance(&MIDROP, None, CLSCTX_INPROC_SERVER)?;
        Ok((command, items))
    }
}

fn enabled(state: u32) -> bool {
    state & (ECS_DISABLED.0 | ECS_HIDDEN.0) as u32 == 0
}

pub fn send(path: &Path) -> Result<bool> {
    if !installed() {
        return Ok(false);
    }
    let (command, items) = command(path)?;
    unsafe {
        if !enabled(command.GetState(&items, true)?) {
            return Ok(false);
        }
        command.Invoke(&items, None)?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    const ID: &str = "{504d69c0-cb52-48df-b5b5-7161829fabc8}";
    const DLL: &str = r#"D:\小米 互联\v2\MiDropShellExt.dll"#;
    fn check(handler: Option<&str>, server: Option<&str>, files: &[&str]) -> bool {
        detect(
            |key, name| match (key, name) {
                (MENU, "ExplorerCommandHandler") => handler.map(str::to_owned),
                (k, "") if k.eq_ignore_ascii_case(&format!(r"CLSID\{ID}\InprocServer32")) => {
                    server.map(str::to_owned)
                }
                _ => None,
            },
            |p| files.iter().any(|f| p.file_name() == Some(f.as_ref())),
        )
    }
    #[test]
    fn missing_or_stale_installation() {
        let files = ["MiDropShellExt.dll", "MiDropTransfer.dll"];
        assert!(!check(None, None, &[]));
        assert!(!check(None, Some(DLL), &files));
        assert!(!check(Some("another provider"), Some(DLL), &files));
        assert!(!check(Some(ID), None, &files));
        assert!(!check(Some(ID), Some(DLL), &[]));
        assert!(!check(Some(ID), Some(DLL), &files[..1]));
        assert!(!check(Some(ID), Some(DLL), &files[1..]));
        assert!(!check(Some(ID), Some("MiDropShellExt.dll"), &files));
        assert!(!check(
            Some(ID),
            Some(r"\\server\share\MiDropShellExt.dll"),
            &files
        ));
        assert!(check(Some(ID), Some(&format!("\"{DLL}\"")), &files));
        assert!(check(Some(ID), Some(DLL), &files));
    }
    #[test]
    fn skip_unavailable_commands() {
        assert!(enabled(0));
        assert!(!enabled(ECS_DISABLED.0 as _));
        assert!(!enabled(ECS_HIDDEN.0 as _));
        assert!(!enabled(3));
    }
    #[test]
    #[ignore = "requires Xiaomi HyperConnect installed; does not invoke or send"]
    fn inspect_midrop() {
        use windows::Win32::System::Com::*;
        assert!(installed());
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            {
                let (cmd, items) = command(Path::new("assets/lake.jpg")).unwrap();
                assert_eq!(items.GetCount().unwrap(), 1);
                let title = cmd.GetTitle(&items).unwrap();
                let state = cmd.GetState(&items, true).unwrap();
                println!("MiDrop: {} state={state}", title.to_string().unwrap());
                CoTaskMemFree(Some(title.0.cast()));
                assert!(enabled(state));
            }
            CoUninitialize();
        }
    }
}
