//! StatusNotifierItem por D-Bus. GNOME solo lo enseña con la extensión AppIndicator.

use anyhow::{Context, Result};
use fast_clip_core::connection;
use ksni::{
    Icon, MenuItem, OfflineReason, ToolTip,
    blocking::{Handle, TrayMethods},
    menu::StandardItem,
};

use super::{Action, State, labels};

/// El icono desaparece al soltarlo.
pub struct Tray(Handle<Item>);

struct Item {
    state: State,
    icon: Icon,
    act: Box<dyn Fn(Action) + Send>,
}

impl Tray {
    pub fn start(act: impl Fn(Action) + Send + 'static) -> Result<Self> {
        let item = Item {
            state: State::default(),
            icon: icon()?,
            act: Box::new(act),
        };
        // Al iniciar sesión, la bandeja puede aparecer después que nosotros.
        let handle = item.assume_sni_available(true).spawn()?;
        Ok(Self(handle))
    }

    pub fn set(&self, text: &str, paused: bool) {
        self.0.update(|item| {
            item.state = State {
                text: text.to_owned(),
                paused,
            };
        });
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.0.shutdown().wait();
    }
}

impl ksni::Tray for Item {
    fn id(&self) -> String {
        "fast-clip".into()
    }

    fn title(&self) -> String {
        "fastclips".into()
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        vec![self.icon.clone()]
    }

    fn tool_tip(&self) -> ToolTip {
        let (title, description) = self
            .state
            .text
            .split_once('\n')
            .unwrap_or((&self.state.text, ""));
        ToolTip {
            title: title.into(),
            description: description.into(),
            ..ToolTip::default()
        }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        (self.act)(Action::Open);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let paused = self.state.paused;
        let [open, pause, quit] = labels(paused);
        let entry = |label: String, action: Action| {
            MenuItem::Standard(StandardItem {
                // El guion bajo marcaría una tecla de acceso.
                label: label.replace('_', "__"),
                activate: Box::new(move |item: &mut Self| {
                    if action == Action::Quit {
                        // Sin el proceso que graba, la ventana no sirve de nada.
                        connection::tell_window("close");
                    }
                    (item.act)(action);
                }),
                ..StandardItem::default()
            })
        };
        vec![
            entry(open, Action::Open),
            entry(pause, Action::Pause(!paused)),
            MenuItem::Separator,
            entry(quit, Action::Quit),
        ]
    }

    /// Sigue esperando por si la bandeja aparece más tarde.
    fn watcher_offline(&self, _reason: OfflineReason) -> bool {
        true
    }
}

/// 64x64 en ARGB, el formato que pide el protocolo.
fn icon() -> Result<Icon> {
    let file: &[u8] = include_bytes!("../../../../assets/tray.png");
    let mut image = png::Decoder::new(std::io::Cursor::new(file)).read_info()?;
    let size = image
        .output_buffer_size()
        .context("icono demasiado grande")?;
    let mut data = vec![0; size];
    let info = image.next_frame(&mut data)?;
    for pixel in data.as_chunks_mut::<4>().0 {
        pixel.rotate_right(1);
    }
    Ok(Icon {
        width: info.width as i32,
        height: info.height as i32,
        data,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_is_argb() {
        let icon = icon().unwrap();
        assert_eq!(icon.data.len() as i32, icon.width * icon.height * 4);
        assert_eq!(icon.data[0], 0, "la esquina es transparente");
        let center = icon.data.len() / 2 + icon.width as usize * 2;
        assert!(icon.data[center] > 200, "el centro es opaco");
    }
}
