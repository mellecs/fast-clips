//! Proceso grabador que nunca sobrevive a fast-clip.

use fast_clip_core::t;
use std::{
    fs::{self, File},
    path::PathBuf,
    process::{Child, Command, Stdio},
};

use anyhow::{Context, Result, bail};

pub struct Guarded {
    child: Child,
    name: String,
    log: PathBuf,
    #[cfg(windows)]
    _job: job::Job,
}

impl Guarded {
    #[cfg(target_os = "linux")]
    pub fn spawn(mut command: Command, log: PathBuf) -> Result<Self> {
        use std::os::unix::process::CommandExt;

        let name = command.get_program().to_string_lossy().into_owned();
        let parent = std::process::id();
        // SAFETY: prctl, getppid y _exit son seguras entre fork y exec.
        unsafe {
            command.pre_exec(move || {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
                if libc::getppid() as u32 != parent {
                    libc::_exit(1); // El padre murió antes de prctl.
                }
                Ok(())
            });
        }
        let child = command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(File::create(&log)?)
            .spawn()
            .with_context(|| t!("no se puede ejecutar {name}", "cannot run {name}"))?;
        Ok(Self { child, name, log })
    }

    /// La entrada y la salida quedan conectadas a `pipes`.
    #[cfg(windows)]
    pub fn spawn(mut command: Command, log: PathBuf) -> Result<Self> {
        use std::os::windows::process::CommandExt;
        use windows::Win32::System::Threading::CREATE_NO_WINDOW;

        let name = command.get_program().to_string_lossy().into_owned();
        let job = job::Job::new()?;
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(File::create(&log)?)
            .creation_flags(CREATE_NO_WINDOW.0)
            .spawn()
            .with_context(|| format!("no se puede ejecutar {name}"))?;
        if let Err(e) = job.add(&child) {
            let _ = child.kill();
            return Err(e);
        }
        Ok(Self {
            child,
            name,
            log,
            _job: job,
        })
    }

    #[cfg(windows)]
    pub fn pipes(&mut self) -> Option<(std::process::ChildStdin, std::process::ChildStdout)> {
        self.child.stdin.take().zip(self.child.stdout.take())
    }

    pub fn check(&mut self) -> Result<()> {
        let Some(status) = self.child.try_wait()? else {
            return Ok(());
        };
        let log = fs::read_to_string(&self.log).unwrap_or_default();
        let lines: Vec<&str> = log.lines().filter(|l| !l.trim().is_empty()).collect();
        bail!(t!(
            "{} se cerró ({status}): {}",
            "{} closed ({status}): {}",
            self.name,
            lines[lines.len().saturating_sub(3)..].join(" | ")
        ))
    }
}

impl Drop for Guarded {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(windows)]
mod job {
    use std::{os::windows::io::AsRawHandle, process::Child};

    use anyhow::Result;
    use windows::Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
            SetInformationJobObject,
        },
    };

    /// Windows cierra el grupo al morir fast-clip, y con él sus procesos.
    pub struct Job(HANDLE);

    // SAFETY: un HANDLE se puede usar desde cualquier hilo.
    unsafe impl Send for Job {}

    impl Job {
        pub fn new() -> Result<Self> {
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            // SAFETY: el puntero y el tamaño corresponden a `limits`.
            unsafe {
                let job = Self(CreateJobObjectW(None, None)?);
                SetInformationJobObject(
                    job.0,
                    JobObjectExtendedLimitInformation,
                    (&raw const limits).cast(),
                    size_of_val(&limits) as u32,
                )?;
                Ok(job)
            }
        }

        pub fn add(&self, child: &Child) -> Result<()> {
            // SAFETY: los dos identificadores siguen abiertos.
            unsafe { AssignProcessToJobObject(self.0, HANDLE(child.as_raw_handle()))? };
            Ok(())
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: es el único dueño del identificador.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}
