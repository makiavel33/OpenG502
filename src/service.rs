//! O serviço: junta o mouse, a configuração e os dispositivos virtuais.
use crate::config::{self, Profile};
use crate::core::{Core, Effect};
use crate::device::{self, HidRaw, Output};
use crate::focus;
use crate::spy::Spy;
use crate::status::{self, Status};
use evdev::{EventType, InputEvent};
use std::fs;
use std::io::{self, ErrorKind, Read};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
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

fn unplugged(e: &io::Error) -> bool {
    matches!(e.raw_os_error(), Some(libc::ENODEV | libc::EIO | libc::EPIPE))
}

/// O que continua valendo quando o mouse é desconectado e volta.
struct State {
    core: Core,
    path: PathBuf,
    stamp: Option<SystemTime>,
    focus: UnixStream,
    status: Status,
}

impl State {
    /// Programa em primeiro plano, se mudou.
    fn new_program(&mut self) -> Option<String> {
        let mut buf = [0u8; 4096];
        let n = self.focus.read(&mut buf).ok()?;
        let text = String::from_utf8_lossy(&buf[..n]);
        let class = text.lines().last()?.trim().to_string();
        let list = &mut self.status.programas;
        if !class.is_empty() && !class.to_ascii_lowercase().starts_with("macro-mouse") {
            list.retain(|c| *c != class);
            list.insert(0, class.clone());
            list.truncate(12);
        }
        Some(class)
    }

    fn publish(&self) {
        if let Err(e) = self.status.write() {
            eprintln!("Não consegui avisar a janela: {e}");
        }
    }

    fn warn(&mut self, text: String) {
        eprintln!("{text}");
        self.status.aviso = Some(text);
    }
}

pub fn run(stop: &AtomicBool) -> io::Result<()> {
    let _only_one = status::lock()?;
    let path = config_path()?;
    let core = Core::new(load_config(&path)?);
    let stamp = modified(&path);
    let mut state = State { core, path, stamp, focus: focus::watch()?, status: Status::default() };
    state.publish();
    let mut told = String::new();
    while !stop.load(Ordering::Relaxed) {
        let reason = match Session::open() {
            Ok(Some(session)) => Ok(session),
            Ok(None) => Err((false, "Esperando o G502 Hero ser conectado.".to_string())),
            // Antes do login o acesso ainda não foi dado; outro programa pode soltar o mouse depois.
            Err(e) if e.kind() == ErrorKind::PermissionDenied => Err((true, format!("Sem permissão para usar o mouse: {e}"))),
            Err(e) if e.raw_os_error() == Some(libc::EBUSY) => {
                Err((true, "Outro programa está usando o mouse. Feche-o para o motor assumir.".to_string()))
            }
            // O cabo pode sair no meio da abertura.
            Err(e) if unplugged(&e) => Err((false, "Esperando o G502 Hero ser conectado.".to_string())),
            Err(e) => return Err(e),
        };
        let mut session = match reason {
            Ok(session) => session,
            Err((problem, text)) => {
                // Uma vez por motivo, para não encher o registro.
                if told != text {
                    println!("{text}");
                    state.status.aviso = problem.then(|| text.clone());
                    state.publish();
                    told = text;
                }
                std::thread::sleep(TICK);
                continue;
            }
        };
        if !told.is_empty() {
            told.clear();
            state.status.aviso = None;
        }
        println!("Mouse conectado.");
        match session.run(&mut state, stop) {
            Ok(()) => {}
            // Cabo desconectado: volta a esperar.
            Err(e) if unplugged(&e) => {
                println!("Mouse desconectado.");
                state.core.release_all();
                state.status.conectado = false;
                state.publish();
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
            return Err(io::Error::new(e.kind(), format!("{}: {e}", p.display())));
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

    fn run(&mut self, state: &mut State, stop: &AtomicBool) -> io::Result<()> {
        let start = Instant::now();
        state.status.conectado = true;
        let effects = state.core.announce();
        self.apply(effects, state)?;
        let mut fds: Vec<_> = self.inputs.iter().map(|(_, d)| d.as_raw_fd()).collect();
        let inputs = fds.len();
        let (spy, focus) = (inputs, inputs + 1);
        fds.extend([self.spy.as_raw_fd(), state.focus.as_raw_fd()]);
        let mut next_check = TICK;
        while !stop.load(Ordering::Relaxed) {
            let now = start.elapsed();
            let until = state.core.next_deadline().unwrap_or(next_check).min(next_check).saturating_sub(now);
            let ready = device::wait(&fds, if self.spy.has_pending() { Duration::ZERO } else { until })?;
            if self.spy.has_pending() || ready.contains(&spy) {
                if let Some(mask) = self.spy.next()? {
                    let effects = state.core.buttons(mask, start.elapsed());
                    self.apply(effects, state)?;
                }
            }
            for i in ready.iter().copied().filter(|i| *i < inputs) {
                self.forward(i, &state.core)?;
            }
            let effects = state.core.poll(start.elapsed());
            self.apply(effects, state)?;
            if ready.contains(&focus) {
                if let Some(class) = state.new_program() {
                    let effects = state.core.set_program(&class);
                    self.apply(effects, state)?;
                    state.publish();
                }
            }
            if start.elapsed() >= next_check {
                next_check = start.elapsed() + TICK;
                self.reload_if_changed(state)?;
            }
        }
        let effects = state.core.release_all();
        self.apply(effects, state)
    }

    fn reload_if_changed(&mut self, state: &mut State) -> io::Result<()> {
        let new = modified(&state.path);
        if new.is_none() || new == state.stamp {
            return Ok(());
        }
        state.stamp = new;
        match load_config(&state.path) {
            Ok(p) => {
                println!("Configuração recarregada.");
                state.status.aviso = None;
                let effects = state.core.reload(p);
                self.apply(effects, state)
            }
            Err(e) => {
                state.warn(format!("Mantive a configuração anterior. {e}"));
                state.publish();
                Ok(())
            }
        }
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

    fn apply(&mut self, effects: Vec<Effect>, state: &mut State) -> io::Result<()> {
        let mut changed = false;
        for e in effects {
            match e {
                // Um quadro por tecla, para apertar e soltar nunca caírem no mesmo quadro.
                Effect::Key(k) => self.out.emit(&[InputEvent::new(EventType::KEY.0, k.code, k.down as i32)])?,
                Effect::Dpi(d) => {
                    println!("DPI {d}");
                    self.spy.set_dpi(d)?;
                    state.status.dpi = d;
                    changed = true;
                }
                Effect::Profile(name) => {
                    println!("Perfil {name}");
                    state.status.perfil = name;
                    changed = true;
                }
                // Luz errada não pode derrubar as macros; só a perda do mouse interrompe.
                Effect::Lights(l) => match self.spy.set_lights(&l) {
                    Err(e) if e.raw_os_error().is_none() => state.warn(format!("Luzes: {e}")),
                    r => r?,
                },
            }
        }
        if changed {
            state.publish();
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
