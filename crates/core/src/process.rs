//! Ejecución de programas externos con límite de tiempo.

use std::{
    io::{Read, Write},
    process::{Command, ExitStatus, Stdio},
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};

use crate::t;

pub struct Output {
    pub status: ExitStatus,
    pub stdout: String,
    pub stderr: String,
    pub elapsed: Duration,
}

pub fn run(program: &str, args: &[&str], timeout: Duration) -> Result<Output> {
    run_with_input(program, args, Vec::new(), timeout)
}

/// Como `run`, pero el programa recibe `input` por su entrada estándar.
pub fn run_with_input(
    program: &str,
    args: &[&str],
    input: Vec<Arc<[u8]>>,
    timeout: Duration,
) -> Result<Output> {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(if input.is_empty() {
            Stdio::null()
        } else {
            Stdio::piped()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }

    let start = Instant::now();
    let mut child = command
        .spawn()
        .with_context(|| t!("no se puede ejecutar {program}", "cannot run {program}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        // Si el programa se cierra antes de leerlo todo, su código de salida lo dirá.
        thread::spawn(move || input.iter().try_for_each(|chunk| stdin.write_all(chunk)));
    }
    // Se leen en hilos aparte para que el programa no se bloquee con la tubería llena.
    let stdout = read_all(child.stdout.take().expect("stdout redirigido"));
    let stderr = read_all(child.stderr.take().expect("stderr redirigido"));

    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if start.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            bail!(t!(
                "{program} no respondió en {} s",
                "{program} did not respond within {} s",
                timeout.as_secs_f32()
            ));
        }
        thread::sleep(Duration::from_millis(5));
    };
    let elapsed = start.elapsed();
    Ok(Output {
        status,
        stdout: stdout.join().unwrap_or_default(),
        stderr: stderr.join().unwrap_or_default(),
        elapsed,
    })
}

fn read_all(mut pipe: impl Read + Send + 'static) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = pipe.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn captures_output() {
        let out = run(
            "sh",
            &["-c", "echo hola; echo mal >&2; exit 3"],
            Duration::from_secs(5),
        )
        .unwrap();
        assert_eq!(
            (out.stdout.as_str(), out.stderr.as_str()),
            ("hola\n", "mal\n")
        );
        assert_eq!(out.status.code(), Some(3));
    }

    #[test]
    fn kills_on_timeout() {
        let start = Instant::now();
        assert!(run("sleep", &["10"], Duration::from_millis(100)).is_err());
        assert!(start.elapsed() < Duration::from_secs(2));
    }
}
