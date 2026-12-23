//! Icono de la bandeja con Shell_NotifyIcon.

use std::{
    cell::RefCell,
    sync::{Arc, Mutex, PoisonError, mpsc::channel},
    thread::{self, JoinHandle},
};

use anyhow::{Context, Result};
use fast_clip_core::connection::WINDOW_CLASS;
use windows::{
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Shell::{
                NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
                Shell_NotifyIconW,
            },
            WindowsAndMessaging::{
                ASFW_ANY, AllowSetForegroundWindow, AppendMenuW, CreatePopupMenu, CreateWindowExW,
                DefWindowProcW, DestroyMenu, DestroyWindow, DispatchMessageW, FindWindowW,
                GetCursorPos, GetMessageW, GetSystemMetrics, HICON, IDI_APPLICATION, IMAGE_ICON,
                LR_SHARED, LoadIconW, LoadImageW, MF_SEPARATOR, MF_STRING, MSG, PostMessageW,
                PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SM_CXSMICON, SM_CYSMICON,
                SetForegroundWindow, SetMenuDefaultItem, TPM_NONOTIFY, TPM_RETURNCMD,
                TPM_RIGHTBUTTON, TrackPopupMenu, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CLOSE,
                WM_CONTEXTMENU, WM_DESTROY, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WNDCLASSW,
            },
        },
    },
    core::{PCWSTR, w},
};

use super::{Action, State, labels};

const CLASS: PCWSTR = w!("fast-clip-tray");
const CLICKED: u32 = WM_APP;
const CHANGED: u32 = WM_APP + 1;
const OPEN: usize = 1;
const PAUSE: usize = 2;
const QUIT: usize = 3;

/// Lo que usa el hilo de la bandeja.
struct Shared {
    state: Arc<Mutex<State>>,
    act: Box<dyn Fn(Action)>,
    /// Mensaje de Windows cuando el Explorador se reinicia y pierde los iconos.
    taskbar_created: u32,
}

thread_local! {
    static SHARED: RefCell<Option<Shared>> = const { RefCell::new(None) };
}

/// El icono desaparece al soltarlo.
pub struct Tray {
    window: isize,
    state: Arc<Mutex<State>>,
    thread: Option<JoinHandle<()>>,
}

impl Tray {
    pub fn start(act: impl Fn(Action) + Send + 'static) -> Result<Self> {
        let state = Arc::new(Mutex::new(State::default()));
        let (ready_tx, ready) = channel();
        let thread = thread::Builder::new().name("tray".into()).spawn({
            let state = state.clone();
            move || {
                // SAFETY: registrar un mensaje no tiene requisitos.
                let taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
                SHARED.set(Some(Shared {
                    state,
                    act: Box::new(act),
                    taskbar_created,
                }));
                let window = create_window();
                let failed = window.is_err();
                let _ = ready_tx.send(window.map(|w| w.0 as isize));
                if failed {
                    return;
                }
                let mut message = MSG::default();
                // SAFETY: bucle de mensajes normal, en el hilo que creó la ventana.
                unsafe {
                    while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                        DispatchMessageW(&message);
                    }
                }
            }
        })?;
        let window = ready.recv().context("la bandeja no arrancó")??;
        Ok(Self {
            window,
            state,
            thread: Some(thread),
        })
    }

    pub fn set(&self, text: &str, paused: bool) {
        *self.state.lock().unwrap_or_else(PoisonError::into_inner) = State {
            text: text.to_owned(),
            paused,
        };
        self.post(CHANGED);
    }

    fn post(&self, message: u32) {
        // SAFETY: si la ventana ya no existe, solo devuelve un error.
        let _ = unsafe {
            PostMessageW(
                Some(HWND(self.window as *mut _)),
                message,
                WPARAM(0),
                LPARAM(0),
            )
        };
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.post(WM_CLOSE);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Ventana invisible que recibe los clics del icono.
fn create_window() -> Result<HWND> {
    // SAFETY: los textos son constantes y `handle` cumple el contrato de WNDPROC.
    unsafe {
        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(handle),
            hInstance: instance,
            lpszClassName: CLASS,
            ..Default::default()
        });
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS,
            CLASS,
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )?;
        // Al iniciar sesión la barra puede no existir aún: ya avisará con TaskbarCreated.
        let _ = Shell_NotifyIconW(NIM_ADD, &icon(window));
        Ok(window)
    }
}

fn icon(window: HWND) -> NOTIFYICONDATAW {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: CLICKED,
        hIcon: load_icon(),
        ..Default::default()
    };
    let text = with_state(|state| state.text.clone()).unwrap_or_default();
    // El último carácter se queda a cero.
    let room = data.szTip.len() - 1;
    for (to, from) in data.szTip[..room].iter_mut().zip(text.encode_utf16()) {
        *to = from;
    }
    data
}

/// El icono del propio programa, incluido por `build.rs` con el número 1.
fn load_icon() -> HICON {
    // SAFETY: con LR_SHARED, Windows se encarga de liberarlo.
    unsafe {
        let instance = GetModuleHandleW(None).ok().map(|m| HINSTANCE(m.0));
        LoadImageW(
            instance,
            PCWSTR(std::ptr::without_provenance(1)),
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_SHARED,
        )
        .map(|h| HICON(h.0))
        .or_else(|_| LoadIconW(None, IDI_APPLICATION))
        .unwrap_or_default()
    }
}

fn with_state<T>(read: impl FnOnce(&State) -> T) -> Option<T> {
    SHARED.with_borrow(|shared| {
        let shared = shared.as_ref()?;
        let state = shared.state.lock().unwrap_or_else(PoisonError::into_inner);
        Some(read(&state))
    })
}

fn act(action: Action) {
    SHARED.with_borrow(|shared| {
        if let Some(shared) = shared {
            (shared.act)(action);
        }
    });
}

unsafe extern "system" fn handle(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: `window` es la de este hilo, viva mientras recibe mensajes.
    unsafe {
        match message {
            CLICKED => match lparam.0 as u32 {
                WM_LBUTTONUP => open(),
                WM_RBUTTONUP | WM_CONTEXTMENU => menu(window),
                _ => {}
            },
            CHANGED => {
                let _ = Shell_NotifyIconW(NIM_MODIFY, &icon(window));
            }
            WM_CLOSE => {
                let _ = DestroyWindow(window);
            }
            WM_DESTROY => {
                let _ = Shell_NotifyIconW(NIM_DELETE, &icon(window));
                PostQuitMessage(0);
            }
            _ => {
                let created = SHARED.with_borrow(|s| s.as_ref().map(|s| s.taskbar_created));
                if created == Some(message) {
                    let _ = Shell_NotifyIconW(NIM_ADD, &icon(window));
                }
                return DefWindowProcW(window, message, wparam, lparam);
            }
        }
    }
    LRESULT(0)
}

fn open() {
    // El clic nos da permiso para ponernos delante: se lo cedemos a la ventana.
    // SAFETY: no recibe punteros.
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    act(Action::Open);
}

fn menu(window: HWND) {
    let paused = with_state(|state| state.paused).unwrap_or_default();
    let [open_text, pause, quit] = labels(paused).map(|text| crate::wide(text.as_ref()));
    // SAFETY: el menú se destruye al terminar; los textos viven más que él.
    let chosen = unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let _ = AppendMenuW(menu, MF_STRING, OPEN, PCWSTR(open_text.as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, PAUSE, PCWSTR(pause.as_ptr()));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING, QUIT, PCWSTR(quit.as_ptr()));
        let _ = SetMenuDefaultItem(menu, OPEN as u32, 0);
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        // Sin esto y el WM_NULL, el menú no se cierra al hacer clic fuera.
        let _ = SetForegroundWindow(window);
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
        let chosen = TrackPopupMenu(menu, flags, at.x, at.y, None, window, None).0 as usize;
        let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        chosen
    };
    match chosen {
        OPEN => open(),
        PAUSE => act(Action::Pause(!paused)),
        QUIT => {
            close_window();
            act(Action::Quit);
        }
        _ => {}
    }
}

/// Sin el proceso que graba, la ventana no sirve de nada.
fn close_window() {
    let class = crate::wide(WINDOW_CLASS.as_ref());
    // SAFETY: `class` acaba en cero y vive durante la llamada.
    unsafe {
        if let Ok(window) = FindWindowW(PCWSTR(class.as_ptr()), None) {
            let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}
