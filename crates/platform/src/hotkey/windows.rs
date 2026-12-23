//! Windows mediante `global-hotkey` (RegisterHotKey).

use std::{
    sync::mpsc::channel,
    thread::{self, JoinHandle},
};

use super::OnPress;
use anyhow::{Context, Result, anyhow};
use fast_clip_core::{
    shortcut::{Key, Shortcut},
    t,
};
use global_hotkey::{
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
    hotkey::{Code, HotKey, Modifiers},
};
use windows::Win32::{
    Foundation::{LPARAM, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::WindowsAndMessaging::{DispatchMessageW, GetMessageW, MSG, PostThreadMessageW, WM_QUIT},
};

pub struct Backend {
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}

impl Backend {
    pub fn start(_display: Option<&str>, shortcut: Shortcut, on_press: OnPress) -> Result<Self> {
        let hotkeys = with_extra_modifiers(shortcut)?;
        let (ready_tx, ready) = channel();
        // El gestor y el bucle de mensajes deben vivir en el mismo hilo.
        let mut on_press = on_press;
        let thread = thread::Builder::new()
            .name("hotkey".into())
            .spawn(move || {
                let manager = match register(&hotkeys) {
                    Ok(manager) => manager,
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return;
                    }
                };
                let _ = ready_tx.send(Ok(unsafe { GetCurrentThreadId() }));
                listen(&hotkeys, &mut on_press);
                drop(manager);
            })?;
        let thread_id = ready.recv().with_context(|| {
            t!(
                "el hilo del atajo terminó antes de tiempo",
                "the shortcut thread ended too soon"
            )
        })??;
        Ok(Self {
            thread_id,
            thread: Some(thread),
        })
    }
}

impl Drop for Backend {
    fn drop(&mut self) {
        let sent =
            unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) }.is_ok();
        if let Some(thread) = self.thread.take()
            && sent
        {
            let _ = thread.join();
        }
    }
}

/// El primero es el atajo exacto; el resto, el mismo con modificadores de más,
/// porque RegisterHotKey exige una coincidencia exacta.
fn with_extra_modifiers(shortcut: Shortcut) -> Result<Vec<HotKey>> {
    let m = shortcut.modifiers;
    // RegisterHotKey le quita la tecla al resto: una suelta no se podría escribir.
    anyhow::ensure!(
        !matches!(shortcut.key, Key::Char(_)) || m.ctrl || m.alt || m.meta,
        t!(
            "en Windows, «{shortcut}» necesita Ctrl, Alt o Win",
            "on Windows, “{shortcut}” needs Ctrl, Alt or Win"
        )
    );
    let mut base = Modifiers::empty();
    for (on, flag) in [
        (m.ctrl, Modifiers::CONTROL),
        (m.alt, Modifiers::ALT),
        (m.shift, Modifiers::SHIFT),
        (m.meta, Modifiers::META),
    ] {
        if on {
            base |= flag;
        }
    }
    let code: Code = code_name(shortcut.key).parse().map_err(|_| {
        anyhow!(t!(
            "tecla no admitida: {shortcut}",
            "unsupported key: {shortcut}"
        ))
    })?;

    let extras = [Modifiers::CONTROL, Modifiers::ALT, Modifiers::SHIFT];
    let mut all = vec![base];
    for bits in 1u8..8 {
        let mut mods = base;
        for (i, extra) in extras.into_iter().enumerate() {
            if bits & (1 << i) != 0 {
                mods |= extra;
            }
        }
        if !all.contains(&mods) {
            all.push(mods);
        }
    }
    Ok(all
        .into_iter()
        .map(|mods| HotKey::new(Some(mods), code))
        .collect())
}

fn code_name(key: Key) -> String {
    match key {
        Key::Function(n) => format!("F{n}"),
        Key::Char(c) if c.is_ascii_digit() => format!("Digit{c}"),
        Key::Char(c) => format!("Key{c}"),
        Key::Numpad(n) => format!("Numpad{n}"),
        named => format!("{named:?}"),
    }
}

fn register(hotkeys: &[HotKey]) -> Result<GlobalHotKeyManager> {
    let manager = GlobalHotKeyManager::new()?;
    manager.register(hotkeys[0]).with_context(|| {
        t!(
            "¿otro programa ya usa este atajo?",
            "is another program already using this shortcut?"
        )
    })?;
    for extra in &hotkeys[1..] {
        // Que otro programa tenga, por ejemplo, Alt+F8 no impide usar F8.
        let _ = manager.register(*extra);
    }
    Ok(manager)
}

fn listen(hotkeys: &[HotKey], on_press: &mut OnPress) {
    let mut message = MSG::default();
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
        unsafe { DispatchMessageW(&message) };
        for event in GlobalHotKeyEvent::receiver().try_iter() {
            let ours = hotkeys.iter().any(|h| h.id() == event.id);
            if ours && event.state == HotKeyState::Pressed && !on_press() {
                return;
            }
        }
    }
}
