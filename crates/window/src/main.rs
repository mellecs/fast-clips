//! Ventana con la interfaz. Es un proceso aparte del grabador: al cerrarla se
//! libera toda la memoria del motor web y la grabación sigue.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
mod smooth;

use std::path::PathBuf;

use anyhow::{Context, Result};
use fast_clip_core::connection::Connection;
use serde::Deserialize;
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    window::{Icon, ResizeDirection, Theme, Window, WindowBuilder},
};
use wry::WebViewBuilder;

/// Lo que pide la interfaz, que dibuja sus propios botones y bordes.
#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "lowercase")]
enum Request {
    /// Ya puede recibir el estado de la ventana.
    Ready,
    Minimize,
    /// Maximiza o restaura.
    Maximize,
    Close,
    Drag,
    Resize {
        edge: Edge,
    },
    Folder(Folder),
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Edge {
    N,
    S,
    W,
    E,
    Nw,
    Ne,
    Sw,
    Se,
}

/// Elegir una carpeta, empezando por la actual. Los textos vienen ya traducidos.
#[derive(Deserialize)]
struct Folder {
    dir: PathBuf,
    title: String,
    #[cfg_attr(windows, expect(dead_code))]
    accept: String,
    #[cfg_attr(windows, expect(dead_code))]
    cancel: String,
}

enum Message {
    Request(Request),
    FolderChosen(PathBuf),
    /// Se ha vuelto a abrir la app con la ventana ya abierta.
    #[cfg(unix)]
    Show,
}

impl From<Edge> for ResizeDirection {
    fn from(edge: Edge) -> Self {
        match edge {
            Edge::N => Self::North,
            Edge::S => Self::South,
            Edge::W => Self::West,
            Edge::E => Self::East,
            Edge::Nw => Self::NorthWest,
            Edge::Ne => Self::NorthEast,
            Edge::Sw => Self::SouthWest,
            Edge::Se => Self::SouthEast,
        }
    }
}

fn icon() -> Result<Icon> {
    let file: &[u8] = include_bytes!("../../../assets/icon.png");
    let mut image = png::Decoder::new(std::io::Cursor::new(file)).read_info()?;
    let mut pixels = vec![
        0;
        image
            .output_buffer_size()
            .context("icono demasiado grande")?
    ];
    let info = image.next_frame(&mut pixels)?;
    Ok(Icon::from_rgba(pixels, info.width, info.height)?)
}

fn main() -> Result<()> {
    #[cfg(windows)]
    {
        let background = std::env::args().any(|arg| arg == "--background");
        let alive = Connection::load().is_ok_and(|c| c.is_alive());
        if background || !alive {
            return launch(if background { "start" } else { "open" });
        }
        if focus_existing() {
            return Ok(());
        }
    }
    #[cfg(unix)]
    if fast_clip_core::connection::tell_window("show") {
        return Ok(()); // Ya hay una abierta: se pone delante.
    }
    // Cuanto antes: otra copia que se abra ahora ya encuentra a esta.
    #[cfg(unix)]
    let orders = {
        let path = fast_clip_core::connection::window_socket()?;
        let _ = std::fs::remove_file(&path); // Nadie contestaba: es de una ventana anterior.
        std::os::unix::net::UnixListener::bind(path)?
    };
    let connection = Connection::load().context("fastclips no está en marcha")?;
    let origin = format!("{}/", connection.origin());

    let event_loop = EventLoopBuilder::<Message>::with_user_event().build();
    let (asks, answers) = (event_loop.create_proxy(), event_loop.create_proxy());
    #[cfg(unix)]
    listen(orders, event_loop.create_proxy());
    let window = WindowBuilder::new()
        .with_title("fastclips")
        .with_window_icon(Some(icon()?))
        .with_inner_size(LogicalSize::new(1280.0, 820.0))
        .with_min_inner_size(LogicalSize::new(560.0, 480.0))
        .with_theme(Some(Theme::Dark))
        .with_decorations(false);
    // Windows sigue poniendo sombra, bordes y esquinas.
    #[cfg(windows)]
    let window = {
        use tao::platform::windows::WindowBuilderExtWindows;
        window
            .with_undecorated_shadow(true)
            .with_window_classname(fast_clip_core::connection::WINDOW_CLASS)
    };
    // La página dibuja las esquinas. Sin compositor saldrían negras: se dejan rectas.
    #[cfg(target_os = "linux")]
    let rounded = gtk::gdk::Screen::default().is_some_and(|screen| screen.is_composited());
    #[cfg(target_os = "linux")]
    let window = window.with_transparent(rounded);
    let window = window.build(&event_loop)?;
    #[cfg(target_os = "linux")]
    smooth::window(&window);

    // Sin esto, Windows guarda los datos del motor web junto al programa.
    #[cfg(windows)]
    let mut context = wry::WebContext::new(
        std::env::var_os("LOCALAPPDATA")
            .map(|dir| PathBuf::from(dir).join(r"fast-clip\cache\webview")),
    );
    #[cfg(windows)]
    let builder = WebViewBuilder::new_with_web_context(&mut context)
        .with_initialization_script("window.nativeFrame = true");
    #[cfg(not(windows))]
    let builder = WebViewBuilder::new();
    #[cfg(target_os = "linux")]
    let builder = builder
        .with_transparent(rounded)
        .with_initialization_script(format!("window.roundCorners = {rounded}"));
    let builder = builder
        .with_url(connection.entry_url())
        .with_background_color((14, 14, 17, 255))
        .with_incognito(true)
        .with_ipc_handler(move |message| {
            if let Ok(request) = serde_json::from_str(message.body()) {
                let _ = asks.send_event(Message::Request(request));
            }
        })
        .with_navigation_handler(move |url| url.starts_with(&origin));
    #[cfg(target_os = "linux")]
    let webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        builder.build_gtk(window.default_vbox().context("ventana sin contenedor")?)?
    };
    #[cfg(target_os = "linux")]
    smooth::webview(&webview);
    #[cfg(not(target_os = "linux"))]
    let webview = builder.build(&window)?;

    let mut maximized = None; // Lo último que sabe la interfaz.
    let mut ready = false;
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            }
            | Event::UserEvent(Message::Request(Request::Close)) => {
                *control_flow = ControlFlow::Exit;
            }
            Event::UserEvent(Message::Request(request)) => match request {
                Request::Ready => ready = true,
                Request::Minimize => window.set_minimized(true),
                Request::Maximize => window.set_maximized(!window.is_maximized()),
                Request::Drag => drop(window.drag_window()),
                Request::Resize { edge } => drop(window.drag_resize_window(edge.into())),
                Request::Folder(folder) => choose_folder(&window, folder, &answers),
                Request::Close => unreachable!("se atiende arriba"),
            },
            #[cfg(unix)]
            Event::UserEvent(Message::Show) => show(&window),
            Event::UserEvent(Message::FolderChosen(dir)) => {
                let dir = serde_json::json!(dir.to_string_lossy());
                let _ = webview.evaluate_script(&format!("folderChosen({dir})"));
            }
            _ => {}
        }
        // También cambia desde fuera: atajos del escritorio, arrastrar al borde…
        let now = Some(window.is_maximized());
        if ready && now != maximized {
            maximized = now;
            let _ = webview.evaluate_script(&format!("windowState({})", now == Some(true)));
        }
    })
}

/// Este programa no abre consola: es el que usan el acceso directo y el inicio
/// de sesión. `open` arranca la grabación y vuelve a abrir la ventana.
#[cfg(windows)]
fn launch(command: &str) -> Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let program = std::env::current_exe()?.with_file_name("fast-clip.exe");
    std::process::Command::new(&program)
        .arg(command)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .with_context(|| format!("no se puede abrir {}", program.display()))?;
    Ok(())
}

/// Trae al frente la ventana que ya esté abierta, si la hay.
#[cfg(windows)]
fn focus_existing() -> bool {
    use windows::{
        Win32::UI::WindowsAndMessaging::{
            FindWindowW, IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindow,
        },
        core::HSTRING,
    };
    let class = HSTRING::from(fast_clip_core::connection::WINDOW_CLASS);
    // SAFETY: `class` vive durante la llamada; una ventana cerrada solo da error.
    unsafe {
        let Ok(window) = FindWindowW(&class, None) else {
            return false;
        };
        if IsIconic(window).as_bool() {
            let _ = ShowWindow(window, SW_RESTORE);
        }
        let _ = SetForegroundWindow(window);
    }
    true
}

/// Atiende a otras copias del programa y a la bandeja.
#[cfg(unix)]
fn listen(orders: std::os::unix::net::UnixListener, events: EventLoopProxy<Message>) {
    use std::io::Read;
    std::thread::spawn(move || {
        for stream in orders.incoming().flatten() {
            let mut order = String::new();
            let _ = stream.take(16).read_to_string(&mut order);
            let message = match order.as_str() {
                "show" => Message::Show,
                "close" => Message::Request(Request::Close),
                _ => continue,
            };
            let _ = events.send_event(message);
        }
    });
}

/// La trae al frente, también si está minimizada.
#[cfg(target_os = "linux")]
fn show(window: &Window) {
    use gtk::{gdk, prelude::*};
    use tao::platform::unix::WindowExtUnix;
    let window = window.gtk_window();
    // Con la hora de la última pulsación aquí dentro, el escritorio la dejaría detrás.
    let now = window
        .window()
        .and_then(|w| w.downcast::<gdkx11::X11Window>().ok())
        .map_or(gdk::ffi::GDK_CURRENT_TIME as u32, |w| {
            gdkx11::x11_get_server_time(&w)
        });
    window.deiconify();
    window.present_with_time(now);
}

/// No espera a que el usuario elija: la respuesta llega como evento.
#[cfg(target_os = "linux")]
fn choose_folder(window: &Window, folder: Folder, answers: &EventLoopProxy<Message>) {
    use gtk::{FileChooserAction, FileChooserDialog, ResponseType, prelude::*};
    use tao::platform::unix::WindowExtUnix;

    let dialog = FileChooserDialog::with_buttons(
        Some(&folder.title),
        Some(window.gtk_window()),
        FileChooserAction::SelectFolder,
        &[
            (&folder.cancel, ResponseType::Cancel),
            (&folder.accept, ResponseType::Accept),
        ],
    );
    dialog.set_modal(true);
    dialog.set_create_folders(true);
    dialog.set_current_folder(folder.dir);
    let answers = answers.clone();
    dialog.connect_response(move |dialog, response| {
        if response == ResponseType::Accept
            && let Some(dir) = dialog.filename()
        {
            let _ = answers.send_event(Message::FolderChosen(dir));
        }
        dialog.close();
    });
    dialog.show_all();
}

#[cfg(windows)]
fn choose_folder(window: &Window, folder: Folder, answers: &EventLoopProxy<Message>) {
    let dialog = rfd::FileDialog::new()
        .set_title(folder.title)
        .set_directory(folder.dir)
        .set_parent(window);
    let answers = answers.clone();
    std::thread::spawn(move || {
        if let Some(dir) = dialog.pick_folder() {
            let _ = answers.send_event(Message::FolderChosen(dir));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn understands_the_interface() {
        let parse = serde_json::from_str::<Request>;
        assert!(matches!(
            parse(r#"{"do":"resize","edge":"nw"}"#),
            Ok(Request::Resize { edge: Edge::Nw })
        ));
        assert!(matches!(
            parse(r#"{"do":"folder","dir":"C:\\Clips","title":"a","accept":"b","cancel":"c"}"#),
            Ok(Request::Folder(folder)) if folder.dir == std::path::Path::new(r"C:\Clips")
        ));
        assert!(matches!(parse(r#"{"do":"close"}"#), Ok(Request::Close)));
        assert!(parse(r#"{"do":"otra"}"#).is_err());
    }
}
