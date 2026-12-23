use std::path::Path;

use anyhow::Result;

/// Mueve el archivo a la papelera del sistema.
#[cfg(target_os = "linux")]
pub fn put(path: &Path) -> Result<()> {
    let path = path.to_string_lossy();
    let out = fast_clip_core::process::run(
        "gio",
        &["trash", "--", &path],
        std::time::Duration::from_secs(20),
    )?;
    anyhow::ensure!(
        out.status.success(),
        fast_clip_core::t!(
            "no se pudo mover a la papelera: {}",
            "could not move it to the trash: {}",
            out.stderr.trim()
        )
    );
    Ok(())
}

#[cfg(windows)]
pub fn put(path: &Path) -> Result<()> {
    use windows::{
        Win32::UI::Shell::{
            FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT,
            FOF_WANTNUKEWARNING, SHFILEOPSTRUCTW, SHFileOperationW,
        },
        core::PCWSTR,
    };

    anyhow::ensure!(
        path.is_file(),
        fast_clip_core::t!("no existe {}", "{} does not exist", path.display())
    );
    let mut from = crate::wide(path.as_os_str());
    from.push(0); // Es una lista de rutas: termina con dos ceros.
    // Si la unidad no tiene papelera, pregunta antes de borrar para siempre.
    let flags =
        FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI | FOF_WANTNUKEWARNING;
    let mut operation = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(from.as_ptr()),
        fFlags: flags.0 as u16,
        ..Default::default()
    };
    // SAFETY: `from` vive hasta el final de la llamada.
    let code = unsafe { SHFileOperationW(&mut operation) };
    anyhow::ensure!(
        code == 0 && !operation.fAnyOperationsAborted.as_bool(),
        fast_clip_core::t!(
            "no se pudo mover a la papelera (código {code})",
            "could not move it to the Recycle Bin (code {code})"
        )
    );
    Ok(())
}
