//! O serviço: junta o mouse, a configuração e os dispositivos virtuais.
use crate::config::{self, Profile};
use crate::core::{Core, Effect};
use crate::device::{self, HidRaw, Output};
use crate::spy::Spy;
use evdev::{EventType, InputEvent};
use std::fs;
use std::io::{self, ErrorKind};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

/// De quanto em quanto tempo verifica o arquivo de configuração e o pedido de saída.
const TICK: Duration = Duration::from_millis(500);

pub fn config_path() -> io::Result<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .ok_or_else(|| io::Error::new(ErrorKind::NotFound, "HOME não está definido"))?;
    Ok(base.join("macro-mouse/config.toml"))
}

/// Lê a configuração; na primeira vez, cria o arquivo padrão.
pub fn load_config(path: &Path) -> io::Result<Vec<Profile>> {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir)?;
            }
            fs::write(path, config::DEFAULT)?;
            println!("Criei a configuração em {}", path.display());
            config::DEFAULT.into()
        }
        Err(e) => return Err(e),
    };
    config::parse(&text)
        .map_err(|e| io::Error::new(ErrorKind::InvalidData, format!("{}: {e}", path.display())))
}

fn modified(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|m| m.modified()).ok()
}

pub fn run(stop: &AtomicBool) -> io::Result<()> {
    let path = config_path()?;
    let mut core = Core::new(load_config(&path)?);
    let mut stamp = modified(&path);
    let mut waiting = false;
    while !stop.load(Ordering::Relaxed) {
        let session = Session::open()?;
        let Some(mut session) = session else {
            if !waiting {
                println!("Esperando o G502 Hero ser conectado.");
                waiting = true;
            }
            std::thread::sleep(TICK);
            continue;
        };
        waiting = false;
        println!("Mouse conectado.");
        match session.run(&mut core, &path, &mut stamp, stop) {
            Ok(()) => {}
            // Cabo desconectado: volta a esperar.
            Err(e) if matches!(e.raw_os_error(), Some(libc::ENODEV | libc::EIO | libc::EPIPE)) => {
                println!("Mouse desconectado.");
                core.release_all();
                std::thread::sleep(TICK);
            }
            Err(e) => return Err(e),
        }
    }
    println!("Serviço encerrado. O mouse voltou ao modo normal.");
    Ok(())
}

struct Session {
    // A ordem importa: o mouse volta ao modo normal antes de ser solto.
    spy: Spy<HidRaw>,
    out: Output,
    inputs: Vec<(PathBuf, evdev::Device)>,
}

impl Session {
    /// `None` enquanto o mouse não estiver conectado e pronto.
    fn open() -> io::Result<Option<Self>> {
        let (mut inputs, failed) = device::open_inputs()?;
        if let Some((p, e)) = failed.into_iter().next() {
            // Logo após conectar, a permissão leva um instante para ser aplicada.
            eprintln!("Sem acesso a {}: {e}", p.display());
            return Ok(None);
        }
        if inputs.is_empty() {
            return Ok(None);
        }
        let Some(hid) = device::open_hidpp()? else { return Ok(None) };
        let out = Output::new(&inputs)?;
        // O sistema precisa reconhecer os dispositivos virtuais antes de o mouse real ser preso.
        std::thread::sleep(Duration::from_millis(800));
        wait_released(&inputs)?;
        for (_, d) in inputs.iter_mut() {
            d.set_nonblocking(true)?;
            d.grab()?;
        }
        Ok(Some(Self { spy: Spy::start(hid)?, out, inputs }))
    }

    fn run(
        &mut self,
        core: &mut Core,
        path: &Path,
        stamp: &mut Option<SystemTime>,
        stop: &AtomicBool,
    ) -> io::Result<()> {
        let start = Instant::now();
        self.spy.set_dpi(core.current_dpi())?;
        let mut fds: Vec<_> = self.inputs.iter().map(|(_, d)| d.as_raw_fd()).collect();
        fds.push(self.spy.as_raw_fd());
        let spy_index = fds.len() - 1;
        let mut next_check = TICK;
        while !stop.load(Ordering::Relaxed) {
            let now = start.elapsed();
            let until = core.next_deadline().unwrap_or(next_check).min(next_check).saturating_sub(now);
            let ready = device::wait(&fds, if self.spy.has_pending() { Duration::ZERO } else { until })?;
            // Os botões primeiro, para a função nova valer antes do evento normal.
            if self.spy.has_pending() || ready.contains(&spy_index) {
                if let Some(mask) = self.spy.next()? {
                    let effects = core.buttons(mask, start.elapsed());
                    self.apply(effects)?;
                }
            }
            for i in ready.into_iter().filter(|i| *i != spy_index) {
                self.forward(i, core)?;
            }
            let effects = core.poll(start.elapsed());
            self.apply(effects)?;
            if start.elapsed() >= next_check {
                next_check = start.elapsed() + TICK;
                let new = modified(path);
                if new.is_some() && new != *stamp {
                    *stamp = new;
                    match load_config(path) {
                        Ok(p) => {
                            println!("Configuração recarregada.");
                            let effects = core.reload(p);
                            self.apply(effects)?;
                        }
                        Err(e) => eprintln!("Mantive a configuração anterior. {e}"),
                    }
                }
            }
        }
        let effects = core.release_all();
        self.apply(effects)
    }

    fn forward(&mut self, index: usize, core: &Core) -> io::Result<()> {
        let events: Vec<InputEvent> = match self.inputs[index].1.fetch_events() {
            Ok(ev) => ev.collect(),
            Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(()),
            Err(e) => return Err(e),
        };
        for frame in events.split(|e| e.event_type() == EventType::SYNCHRONIZATION) {
            let pass: Vec<InputEvent> =
                frame.iter().filter(|e| !core.hides(e.event_type(), e.code(), e.value())).copied().collect();
            self.out.emit(&pass)?;
        }
        Ok(())
    }

    fn apply(&mut self, effects: Vec<Effect>) -> io::Result<()> {
        for e in effects {
            match e {
                // Um quadro por tecla, para apertar e soltar nunca caírem no mesmo quadro.
                Effect::Key(k) => self.out.emit(&[InputEvent::new(EventType::KEY.0, k.code, k.down as i32)])?,
                Effect::Dpi(d) => {
                    println!("DPI {d}");
                    self.spy.set_dpi(d)?;
                }
                Effect::Profile(name) => println!("Perfil {name}"),
            }
        }
        Ok(())
    }
}

/// Prender o mouse com um botão apertado deixaria esse botão preso na área de trabalho.
fn wait_released(inputs: &[(PathBuf, evdev::Device)]) -> io::Result<()> {
    for _ in 0..100 {
        let mut any = false;
        for (_, d) in inputs {
            any |= d.get_key_state()?.iter().next().is_some();
        }
        if !any {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}
