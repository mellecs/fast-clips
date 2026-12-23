//! Nombre del juego que está en primer plano.

/// `None` si lo que hay delante no parece un juego.
#[cfg(target_os = "linux")]
pub fn active() -> Option<String> {
    linux::active_on(None).ok().flatten()
}

#[cfg(windows)]
pub fn active() -> Option<String> {
    windows::active()
}

/// Valores de `"clave"  "valor"` en el formato de texto de Valve.
fn vdf_values(text: &str, key: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| {
            let (name, value) = line.trim().strip_prefix('"')?.split_once('"')?;
            let value = value.trim().strip_prefix('"')?.strip_suffix('"')?;
            (name == key).then(|| value.replace("\\\\", "\\").replace("\\\"", "\""))
        })
        .collect()
}

#[cfg(windows)]
mod windows {
    use std::{
        fs,
        path::{Path, PathBuf},
    };

    use windows::{
        Win32::{
            Foundation::{CloseHandle, HWND, RECT},
            Graphics::Gdi::{
                GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
            },
            System::Threading::{
                OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                QueryFullProcessImageNameW,
            },
            UI::WindowsAndMessaging::{
                GWL_STYLE, GetForegroundWindow, GetWindowLongW, GetWindowRect, GetWindowTextW,
                GetWindowThreadProcessId, WS_CAPTION,
            },
        },
        core::PWSTR,
    };

    use super::vdf_values;

    pub fn active() -> Option<String> {
        // SAFETY: una ventana que ya no existe solo hace fallar las llamadas.
        let window = unsafe { GetForegroundWindow() };
        if window.is_invalid() {
            return None;
        }
        let program = program(window)?;
        let title = title(window);
        // Steam: la carpeta del juego da el nombre exacto, sin depender del título.
        if let Some((library, dir)) = steam_dir(&program) {
            return steam_name(&library, &dir).or(Some(dir));
        }
        let name = program.file_stem()?.to_string_lossy().to_lowercase();
        (is_fullscreen(window) && !is_desktop_app(&name)).then_some(if title.is_empty() {
            name
        } else {
            title
        })
    }

    fn program(window: HWND) -> Option<PathBuf> {
        let mut path = [0; 1024];
        let mut length = path.len() as u32;
        // SAFETY: `length` es el tamaño de `path`, y el proceso se cierra siempre.
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(window, Some(&mut pid));
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let result = QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_WIN32,
                PWSTR(path.as_mut_ptr()),
                &mut length,
            );
            let _ = CloseHandle(process);
            result.ok()?;
        }
        Some(String::from_utf16_lossy(&path[..length as usize]).into())
    }

    fn title(window: HWND) -> String {
        let mut text = [0; 256];
        // SAFETY: recibe el búfer con su tamaño.
        let length = unsafe { GetWindowTextW(window, &mut text) };
        String::from_utf16_lossy(&text[..length.max(0) as usize])
            .trim()
            .to_owned()
    }

    /// Cubre toda la pantalla y no tiene barra de título, a diferencia de una maximizada.
    fn is_fullscreen(window: HWND) -> bool {
        let mut area = RECT::default();
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: las estructuras viven durante las llamadas.
        unsafe {
            let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
            let found = GetWindowRect(window, &mut area).is_ok()
                && GetMonitorInfoW(monitor, &mut info).as_bool();
            let caption = GetWindowLongW(window, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
            let screen = info.rcMonitor;
            found
                && !caption
                && area.left <= screen.left
                && area.top <= screen.top
                && area.right >= screen.right
                && area.bottom >= screen.bottom
        }
    }

    fn is_desktop_app(program: &str) -> bool {
        const APPS: &[&str] = &[
            "explorer", // También es el escritorio.
            "firefox",
            "chrome",
            "msedge",
            "brave",
            "opera",
            "vivaldi",
            "vlc",
            "mpv",
            "mpc-hc",
            "discord",
            "spotify",
            "code",
            "vscodium",
            "powerpnt",
            "windowsterminal",
            "steamwebhelper",
            "applicationframehost",
            "searchhost",
            "startmenuexperiencehost",
            "shellexperiencehost",
            "lockapp",
            "fast-clip-window",
        ];
        APPS.contains(&program) || program.starts_with("obs")
    }

    /// Carpeta `steamapps` y nombre de la del juego.
    fn steam_dir(program: &Path) -> Option<(PathBuf, String)> {
        program.ancestors().find_map(|dir| {
            let common = dir.parent()?;
            let library = common.parent()?;
            let is = |path: &Path, name| {
                path.file_name()
                    .is_some_and(|n| n.eq_ignore_ascii_case(name))
            };
            (is(common, "common") && is(library, "steamapps"))
                .then(|| Some((library.to_owned(), dir.file_name()?.to_str()?.to_owned())))?
        })
    }

    fn steam_name(library: &Path, dir: &str) -> Option<String> {
        fs::read_dir(library).ok()?.flatten().find_map(|entry| {
            let file = entry.file_name().into_string().ok()?;
            if !file.starts_with("appmanifest_") {
                return None;
            }
            let manifest = fs::read_to_string(entry.path()).ok()?;
            let is_this = vdf_values(&manifest, "installdir")
                .first()
                .is_some_and(|d| d.eq_ignore_ascii_case(dir));
            is_this.then(|| vdf_values(&manifest, "name").into_iter().next())?
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn finds_the_steam_folder() {
            let path = Path::new(r"D:\Steam\steamapps\common\Mi Juego\bin\win64\juego.exe");
            assert_eq!(
                steam_dir(path),
                Some((r"D:\Steam\steamapps".into(), "Mi Juego".into()))
            );
            assert_eq!(steam_dir(Path::new(r"C:\Juegos\common\otro.exe")), None);
        }

        #[test]
        fn reads_the_name_from_the_manifest() {
            let dir = std::env::temp_dir().join(format!("fast-clip-steam-{}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            let manifest =
                "\t\"name\"\t\t\"Counter-Strike 2\"\n\t\"installdir\"\t\t\"CS Global\"\n";
            fs::write(dir.join("appmanifest_730.acf"), manifest).unwrap();
            let names = ["cs global", "otro"].map(|d| steam_name(&dir, d));
            fs::remove_dir_all(&dir).unwrap();
            assert_eq!(names, [Some("Counter-Strike 2".to_owned()), None]);
        }
    }
}

#[cfg(target_os = "linux")]
pub mod linux {
    use std::{fs, path::PathBuf};

    use super::vdf_values;
    use anyhow::Result;
    use x11rb::{
        connection::Connection,
        protocol::xproto::{AtomEnum, ConnectionExt as _, GetPropertyReply, Window},
        rust_connection::RustConnection,
    };

    pub fn active_on(display: Option<&str>) -> Result<Option<String>> {
        let (conn, screen) = x11rb::connect(display)?;
        let root = conn.setup().roots[screen].root;
        let Some(window) =
            first_u32(&property(&conn, root, "_NET_ACTIVE_WINDOW")?).filter(|&w| w != 0)
        else {
            return Ok(None);
        };

        let title = text(&property(&conn, window, "_NET_WM_NAME")?);
        let class = text(
            &conn
                .get_property(false, window, AtomEnum::WM_CLASS, AtomEnum::ANY, 0, 256)?
                .reply()?,
        );
        let pid = first_u32(&property(&conn, window, "_NET_WM_PID")?);

        // Steam: el identificador da el nombre exacto, sin depender del título.
        let id = steam_id_from_class(&class)
            .or_else(|| steam_id_from_environ(&fs::read(format!("/proc/{}/environ", pid?)).ok()?));
        if let Some(id) = id {
            return Ok(steam_name(id).or(Some(title)).filter(|n| !n.is_empty()));
        }

        // Resto: a pantalla completa y que no sea un programa corriente.
        let fullscreen = conn
            .intern_atom(false, b"_NET_WM_STATE_FULLSCREEN")?
            .reply()?
            .atom;
        let is_fullscreen = property(&conn, window, "_NET_WM_STATE")?
            .value32()
            .is_some_and(|mut v| v.any(|a| a == fullscreen));
        Ok((is_fullscreen && !is_desktop_app(&class) && !title.is_empty()).then_some(title))
    }

    fn property(conn: &RustConnection, window: Window, name: &str) -> Result<GetPropertyReply> {
        let atom = conn.intern_atom(false, name.as_bytes())?.reply()?.atom;
        Ok(conn
            .get_property(false, window, atom, AtomEnum::ANY, 0, 1024)?
            .reply()?)
    }

    fn first_u32(reply: &GetPropertyReply) -> Option<u32> {
        reply.value32()?.next()
    }

    fn text(reply: &GetPropertyReply) -> String {
        String::from_utf8_lossy(&reply.value)
            .trim_matches('\0')
            .to_owned()
    }

    fn is_desktop_app(class: &str) -> bool {
        const APPS: &[&str] = &[
            "firefox",
            "chrom",
            "brave",
            "vlc",
            "mpv",
            "totem",
            "terminal",
            "discord",
            "code",
            "obs",
            "steamwebhelper",
            "fast-clip",
        ];
        let class = class.to_lowercase();
        APPS.iter().any(|app| class.contains(app))
    }

    fn steam_id_from_class(class: &str) -> Option<u32> {
        class
            .split('\0')
            .find_map(|part| part.strip_prefix("steam_app_")?.parse().ok())
            .filter(|&id| id != 0)
    }

    fn steam_id_from_environ(environ: &[u8]) -> Option<u32> {
        environ
            .split(|&b| b == 0)
            .find_map(|entry| {
                std::str::from_utf8(entry.strip_prefix(b"SteamAppId=")?)
                    .ok()?
                    .parse()
                    .ok()
            })
            .filter(|&id| id != 0)
    }

    fn steam_name(id: u32) -> Option<String> {
        let home = PathBuf::from(std::env::var_os("HOME")?);
        [
            ".local/share/Steam",
            ".steam/steam",
            ".var/app/com.valvesoftware.Steam/.local/share/Steam",
        ]
        .iter()
        .filter_map(|root| {
            fs::read_to_string(home.join(root).join("steamapps/libraryfolders.vdf")).ok()
        })
        .flat_map(|vdf| vdf_values(&vdf, "path"))
        .find_map(|library| {
            let manifest = PathBuf::from(library).join(format!("steamapps/appmanifest_{id}.acf"));
            vdf_values(&fs::read_to_string(manifest).ok()?, "name")
                .into_iter()
                .next()
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn finds_the_steam_id() {
            assert_eq!(
                steam_id_from_class("steam_app_1245620\0steam_app_1245620"),
                Some(1_245_620)
            );
            assert_eq!(steam_id_from_class("steam_app_0\0x"), None);
            assert_eq!(steam_id_from_class("cs2\0cs2"), None);
            assert_eq!(
                steam_id_from_environ(b"A=1\0SteamAppId=730\0B=2"),
                Some(730)
            );
            assert_eq!(steam_id_from_environ(b"A=1"), None);
        }

        #[test]
        fn browsers_are_not_games() {
            assert!(is_desktop_app("Navigator\0firefox-esr"));
            assert!(!is_desktop_app("Minecraft 1.21\0Minecraft 1.21"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_valve_files() {
        let vdf = "\"AppState\"\n{\n\t\"appid\"\t\t\"730\"\n\t\"name\"\t\t\"Counter-Strike 2\"\n}";
        assert_eq!(vdf_values(vdf, "name"), ["Counter-Strike 2"]);
    }
}
