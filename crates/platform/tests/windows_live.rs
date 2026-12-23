//! Toca la papelera y el registro de verdad; el registro queda como estaba.
//! cargo test -p fast-clip-platform --test windows_live -- --ignored
#![cfg(windows)]

use fast_clip_platform::{autostart, trash};

#[test]
#[ignore = "deja un archivo en la papelera"]
fn moves_to_the_recycle_bin() {
    let file = std::env::temp_dir().join(format!("fast-clip ñ {}.txt", std::process::id()));
    std::fs::write(&file, "prueba de fast-clip").unwrap();
    trash::put(&file).unwrap();
    assert!(!file.exists());
    assert!(trash::put(&file).is_err());
}

#[test]
#[ignore = "cambia el arranque automático"]
fn toggles_autostart() {
    let before = autostart::is_enabled();
    for on in [true, false, false] {
        autostart::set(on).unwrap();
        assert_eq!(autostart::is_enabled(), on);
    }
    autostart::set(before).unwrap();
}
