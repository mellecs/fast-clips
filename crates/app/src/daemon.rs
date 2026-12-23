//! Proceso en segundo plano: graba, atiende el atajo y sirve la interfaz.

use std::{
    fs::{File, TryLockError},
    sync::{
        Arc,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow, bail};
use clap::ValueEnum;
use fast_clip_core::{
    config::Config,
    language,
    library::{Library, now},
    shortcut::Shortcut,
    t,
};
use fast_clip_platform::{
    cache_dir, game,
    hotkey::Hotkey,
    recorder::{self, Backend, Recorder, ScreenChanged, Started, Starter},
    sound::{Chime, Sound},
};
use fast_clip_server::{App, Command, Status};

#[derive(Clone, Copy, ValueEnum)]
pub enum BackendArg {
    Gsr,
    Ffmpeg,
}

const CHECK_EVERY: Duration = Duration::from_secs(2);
const MAX_RETRY: Duration = Duration::from_secs(30);
/// Si se cae tantas veces seguidas nada más empezar, se prueba otro plan.
const MAX_QUICK_FAILURES: u32 = 3;
const QUICK: Duration = Duration::from_secs(20);

enum Event {
    /// El número distingue el atajo actual de otro ya sustituido.
    Hotkey(u32),
    HotkeyLost(u32),
    Command(Command),
    ServerStopped(String),
    OpenWindow,
}

pub fn run(config: Config, backend: Option<BackendArg>) -> Result<()> {
    language::set(config.language);
    let _lock = single_instance()?;
    let (events, inbox) = channel();
    let hotkey = listen(config.hotkey, 0, &events)?;

    let (listener, connection) = fast_clip_server::bind()?;
    let data = Library::default_path()?;
    let thumbs = data.with_file_name("thumbs");
    let commands = events.clone();
    let app = App::new(
        Library::open(&data)?,
        config.clone(),
        Config::default_path()?,
        connection,
        thumbs,
        move |c| commands.send(Event::Command(c)).is_ok(),
    )?;
    let (ready_tx, ready) = channel();
    thread::Builder::new().name("server".into()).spawn({
        let (app, events) = (app.clone(), events.clone());
        move || {
            let error = fast_clip_server::serve(app, listener, ready_tx).err();
            let reason = error.map_or_else(|| "sin motivo".into(), |e| format!("{e:#}"));
            let _ = events.send(Event::ServerStopped(reason));
        }
    })?;
    let _ = ready.recv();

    let tray = {
        use fast_clip_platform::tray::{Action, Tray};
        let events = events.clone();
        Tray::start(move |action| {
            let _ = events.send(match action {
                Action::Open => Event::OpenWindow,
                Action::Pause(on) => Event::Command(Command::Pause(on)),
                Action::Quit => Event::Command(Command::Quit),
            });
        })
        // Sin icono se puede seguir grabando.
        .inspect_err(|e| eprintln!("Sin icono en la bandeja: {e:#}"))
        .ok()
    };

    let mut daemon = Daemon {
        tray,
        status: Status::default(),
        chime: Chime::new()?,
        recorder: None,
        paused: false,
        retry: CHECK_EVERY,
        next_try: Instant::now(),
        generation: 0,
        hotkey,
        config,
        backend: backend.map(|b| match b {
            BackendArg::Gsr => Backend::GpuScreenRecorder,
            BackendArg::Ffmpeg => Backend::Ffmpeg,
        }),
        starter: Starter::default(),
        plan: 0,
        started: Instant::now(),
        quick_failures: 0,
        app,
        events,
    };
    daemon.start();
    println!(
        "{} guarda los últimos {} s en {}",
        daemon.config.hotkey,
        daemon.config.buffer_seconds,
        daemon.config.clips_dir()?.display()
    );
    daemon.run(&inbox)
}

struct Daemon {
    tray: Option<fast_clip_platform::tray::Tray>,
    status: Status,
    config: Config,
    backend: Option<Backend>,
    starter: Starter,
    /// Plan en uso, o el primero que se probará.
    plan: usize,
    started: Instant,
    quick_failures: u32,
    app: Arc<App>,
    events: Sender<Event>,
    chime: Chime,
    hotkey: Hotkey,
    generation: u32,
    // Vive en este hilo a propósito: el proceso grabador muere con él.
    recorder: Option<Box<dyn Recorder>>,
    paused: bool,
    retry: Duration,
    next_try: Instant,
}

impl Daemon {
    fn run(&mut self, inbox: &Receiver<Event>) -> Result<()> {
        loop {
            // En pausa no hay nada que vigilar.
            let wait = if self.paused {
                Duration::from_secs(3600)
            } else {
                CHECK_EVERY
            };
            match inbox.recv_timeout(wait) {
                Ok(Event::Hotkey(id)) if id == self.generation => self.save(),
                Ok(Event::HotkeyLost(id)) if id == self.generation => {
                    bail!("se perdió la conexión con el sistema")
                }
                Ok(Event::Hotkey(_) | Event::HotkeyLost(_)) | Err(RecvTimeoutError::Timeout) => {}
                Ok(Event::ServerStopped(reason)) => bail!("la interfaz se ha parado: {reason}"),
                Ok(Event::Command(Command::Quit)) | Err(RecvTimeoutError::Disconnected) => {
                    return Ok(());
                }
                Ok(Event::OpenWindow) => {
                    if let Err(e) = crate::open::show_window() {
                        eprintln!("No se pudo abrir la ventana: {e:#}");
                    }
                }
                Ok(Event::Command(Command::Pause(on))) => self.pause(on),
                Ok(Event::Command(Command::Configure(config, reply))) => {
                    let _ = reply.send(self.configure(*config));
                }
            }
            self.watch();
        }
    }

    fn save(&mut self) {
        // Antes de guardar, por si el usuario sale del juego mientras tanto.
        let game = game::active();
        let created_at = now();
        match self
            .recorder
            .as_mut()
            .context("la grabación está parada")
            .and_then(|r| r.save())
        {
            Ok(path) => {
                self.play(Sound::Saved);
                println!("Clip guardado: {}", path.display());
                let app = self.app.clone();
                thread::spawn(move || {
                    if let Err(e) = app.add_clip(&path, game.as_deref(), created_at) {
                        eprintln!("El clip está guardado, pero falló al prepararlo: {e:#}");
                    }
                });
            }
            Err(e) => {
                self.play(Sound::Failed);
                eprintln!("No se pudo guardar el clip: {e:#}");
            }
        }
    }

    /// Enseña el estado en la ventana y en la bandeja.
    fn show(&mut self, status: Status) {
        self.status = status.clone();
        if let Some(tray) = &self.tray {
            let text = if status.paused {
                t!("fastclips: en pausa", "fastclips: paused")
            } else if status.recording {
                t!(
                    "fastclips: grabando\n{} guarda los últimos {} s",
                    "fastclips: recording\n{} saves the last {} s",
                    self.config.hotkey,
                    self.config.buffer_seconds
                )
            } else if status.error.is_some() {
                t!("fastclips: no se está grabando", "fastclips: not recording")
            } else {
                t!(
                    "fastclips: preparando la grabación",
                    "fastclips: getting ready to record"
                )
            };
            tray.set(&text, status.paused);
        }
        self.app.set_status(status);
    }

    fn pause(&mut self, on: bool) {
        self.paused = on;
        if on {
            self.recorder = None;
            self.show(Status {
                paused: true,
                ..Status::default()
            });
        } else if self.recorder.is_none() {
            self.forget_failures();
            self.start();
        }
    }

    fn configure(&mut self, new: Config) -> Result<()> {
        new.validate()?;
        if new.hotkey != self.config.hotkey {
            self.hotkey = listen(new.hotkey, self.generation + 1, &self.events)?;
            self.generation += 1;
        }
        if new.language != self.config.language {
            language::set(new.language);
            self.next_try = Instant::now(); // El error que se ve está en el otro idioma.
        }
        let capture = |c: &Config| {
            let quality = (c.buffer_seconds, c.height, c.fps, c.bitrate_mbps);
            (
                (quality, c.encoder),
                c.microphone,
                c.monitor.clone(),
                c.clips_dir.clone(),
            )
        };
        let restart = capture(&new) != capture(&self.config);
        self.config = new;
        if restart && !self.paused {
            self.forget_failures();
            self.recorder = None; // Antes de arrancar otro: comparten socket.
            self.start();
        } else {
            self.show(self.status.clone()); // Con el atajo y el idioma nuevos.
        }
        Ok(())
    }

    /// Vuelve a empezar por el mejor plan.
    fn forget_failures(&mut self) {
        self.plan = 0;
        self.quick_failures = 0;
    }

    /// Arranca con el primer plan que funcione; si no hay, programa otro intento.
    fn start(&mut self) {
        self.show(Status::default()); // Las pruebas pueden tardar unos segundos.
        let (detail, error) = match self.first_working_plan() {
            Ok(Started {
                recorder,
                description,
            }) => {
                println!("Grabando: {description}");
                self.recorder = Some(recorder);
                self.retry = CHECK_EVERY;
                (Some(description), None)
            }
            Err(e) => {
                eprintln!("Nuevo intento en {} s: {e:#}", self.retry.as_secs());
                self.next_try = Instant::now() + self.retry;
                self.retry = (self.retry * 2).min(MAX_RETRY);
                self.forget_failures();
                (None, Some(format!("{e:#}")))
            }
        };
        self.started = Instant::now();
        self.show(Status {
            recording: error.is_none(),
            paused: false,
            detail,
            error,
        });
    }

    fn first_working_plan(&mut self) -> Result<Started> {
        let plans = recorder::plans(self.backend, self.config.encoder);
        let mut result = Err(anyhow!(t!(
            "no queda ninguna forma de grabar",
            "there is no way left to record"
        )));
        for (i, &plan) in plans.iter().enumerate().skip(self.plan) {
            result = self.starter.start(plan, &self.config);
            match &result {
                Ok(_) => {
                    self.plan = i;
                    break;
                }
                Err(e) => eprintln!("No sirve {plan}: {e:#}"),
            }
        }
        result
    }

    /// Puede caerse al suspender el equipo o cambiar de pantalla.
    fn watch(&mut self) {
        if let Some(Err(e)) = self.recorder.as_mut().map(|r| r.check()) {
            eprintln!("La grabación se ha parado: {e:#}");
            self.play(Sound::Failed);
            self.recorder = None;
            self.next_try = Instant::now();
            // Si solo ha cambiado la pantalla, el plan actual sigue siendo bueno.
            if !e.is::<ScreenChanged>() {
                self.count_failure();
            }
        }
        if self.recorder.is_none() && !self.paused && Instant::now() >= self.next_try {
            self.start();
        }
    }

    fn count_failure(&mut self) {
        if self.started.elapsed() > QUICK {
            return self.forget_failures();
        }
        self.quick_failures += 1;
        if self.quick_failures == MAX_QUICK_FAILURES {
            self.quick_failures = 0;
            self.plan += 1;
        }
    }

    fn play(&self, sound: Sound) {
        if self.config.sound
            && let Err(e) = self.chime.play(sound)
        {
            eprintln!("Sin sonido: {e:#}");
        }
    }
}

fn listen(shortcut: Shortcut, id: u32, events: &Sender<Event>) -> Result<Hotkey> {
    /// Avisa al soltarse, que es cuando deja de escucharse el atajo.
    struct Lost(Sender<Event>, u32);
    impl Drop for Lost {
        fn drop(&mut self) {
            let _ = self.0.send(Event::HotkeyLost(self.1));
        }
    }
    let lost = Lost(events.clone(), id);
    Hotkey::start(
        shortcut,
        Box::new(move || lost.0.send(Event::Hotkey(lost.1)).is_ok()),
    )
}

/// Dos copias guardarían cada clip dos veces. El bloqueo se libera al salir.
fn single_instance() -> Result<File> {
    let file = File::create(cache_dir()?.join("lock"))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => {
            bail!("fastclips ya está en marcha; ciérralo con «fast-clip quit»")
        }
        Err(TryLockError::Error(e)) => {
            Err(e).context("no se puede bloquear el archivo de instancia")
        }
    }
}
