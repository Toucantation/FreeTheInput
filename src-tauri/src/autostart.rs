//! "Start with my computer": FreeTheInput starts in the tray when you log in.
//!
//! - Windows: a value under HKCU\...\CurrentVersion\Run.
//! - Linux: ~/.config/autostart/freetheinput.desktop.

/// The argument that starts FreeTheInput without showing its window.
pub const MINIMIZED_ARG: &str = "--minimized";

/// The program to start: the AppImage itself when run as one.
fn program() -> Result<String, String> {
    if let Some(appimage) = std::env::var_os("APPIMAGE") {
        return Ok(appimage.to_string_lossy().into_owned());
    }
    std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .map_err(|e| format!("couldn't find FreeTheInput's own file ({e})"))
}

/// The line that starts FreeTheInput, e.g. `"C:\...\FreeTheInput.exe" --minimized`.
pub fn command_line(program: &str) -> String {
    format!("\"{program}\" {MINIMIZED_ARG}")
}

/// The contents of the Linux autostart file.
#[cfg_attr(not(any(test, target_os = "linux")), allow(dead_code))]
pub fn desktop_entry(program: &str) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=FreeTheInput\nComment=Mouse and keyboard settings\nExec={}\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
        command_line(program)
    )
}

/// Turns starting with the computer on or off.
pub fn set(enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        let mut cmd = std::process::Command::new("reg");
        if enabled {
            let line = command_line(&program()?);
            cmd.args([
                "add",
                KEY,
                "/v",
                "FreeTheInput",
                "/t",
                "REG_SZ",
                "/d",
                &line,
                "/f",
            ]);
        } else {
            cmd.args(["delete", KEY, "/v", "FreeTheInput", "/f"]);
        }
        let out = cmd
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| e.to_string())?;
        // Deleting a value that isn't there is fine.
        if out.status.success() || !enabled {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }
    #[cfg(target_os = "linux")]
    {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config"))
            })
            .ok_or("couldn't find your settings folder")?;
        let file = base.join("autostart").join("freetheinput.desktop");
        if enabled {
            std::fs::create_dir_all(base.join("autostart")).map_err(|e| e.to_string())?;
            std::fs::write(&file, desktop_entry(&program()?)).map_err(|e| e.to_string())
        } else {
            match std::fs::remove_file(&file) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                _ => Ok(()),
            }
        }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = (enabled, program());
        Err("Starting with the computer isn't supported here.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_paths_with_spaces() {
        assert_eq!(
            command_line(r"C:\Program Files\FreeTheInput\FreeTheInput.exe"),
            r#""C:\Program Files\FreeTheInput\FreeTheInput.exe" --minimized"#
        );
        let entry = desktop_entry("/home/me/Apps/Free The Input.AppImage");
        assert!(entry.contains("Exec=\"/home/me/Apps/Free The Input.AppImage\" --minimized\n"));
        assert!(entry.starts_with("[Desktop Entry]\n"));
    }
}
