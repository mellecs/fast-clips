use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};

use crate::t;

/// Ruta libre con la fecha y hora actuales; no pisa clips existentes.
pub fn new_path(dir: &Path) -> PathBuf {
    let stamp = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S").to_string();
    free_path(dir, &stamp)
}

fn free_path(dir: &Path, stamp: &str) -> PathBuf {
    let first = dir.join(format!("Clip_{stamp}.mp4"));
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|n| dir.join(format!("Clip_{stamp}_{n}.mp4")))
        .find(|p| !p.exists())
        .expect("hay infinitos nombres")
}

pub fn ensure_not_empty(path: &Path) -> Result<()> {
    let size = fs::metadata(path)
        .with_context(|| t!("no se creó {}", "{} was not created", path.display()))?
        .len();
    ensure!(
        size > 0,
        t!(
            "el clip está vacío: {}",
            "the clip is empty: {}",
            path.display()
        )
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_reuses_a_name() {
        let dir = std::env::temp_dir().join(format!("fast-clip-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let names: Vec<_> = (0..3)
            .map(|_| {
                let path = free_path(&dir, "hoy");
                fs::write(&path, "x").unwrap();
                path.file_name().unwrap().to_str().unwrap().to_owned()
            })
            .collect();
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(names, ["Clip_hoy.mp4", "Clip_hoy_2.mp4", "Clip_hoy_3.mp4"]);
    }
}
