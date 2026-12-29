use evdev::{EventSummary, EventType, InputEvent, KeyCode};
use macro_mouse::device::{self, Output};
use macro_mouse::hidpp;
use macro_mouse::spy::{Spy, NAMES};
use macro_mouse::macros::{Engine, KeyEvent, Macro, Mode, Step};
use std::io;
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const HELP: &str = "Uso: macro-mouse <comando>
  servico  executa as macros da configuração até Ctrl+C
  config   confere o arquivo de configuração
  info     mostra o que o mouse oferece (só leitura)
  memoria  mostra a função de cada botão no perfil ativo (só leitura)
  botoes   pede cada botão do G502 e mostra o que o Linux recebe
  direto   mostra na hora cada botão apertado, em qualquer ordem
  demo     por 30 segundos, o botão lateral de trás (G4) escreve \"g502\"";

const CONTROLS: [&str; 11] = [
    "CLIQUE ESQUERDO (botão grande)",
    "CLIQUE DIREITO (botão grande)",
    "RODA: aperte para baixo",
    "RODA: empurre para a ESQUERDA, sem girar",
    "RODA: empurre para a DIREITA, sem girar",
    "G4 (polegar, atrás)",
    "G5 (polegar, à frente)",
    "G6 (polegar, embaixo e à frente do G5)",
    "G7 (borda do clique esquerdo, atrás)",
    "G8 (borda do clique esquerdo, à frente)",
    "G9 (atrás da roda, depois da trava)",
];

type Inputs = Vec<(PathBuf, evdev::Device)>;

fn main() -> ExitCode {
    let r = match std::env::args().nth(1).as_deref() {
        Some("servico") => {
            stop_on_signals();
            macro_mouse::service::run(&STOP)
        }
        Some("config") => check_config(),
        Some("info") => info(),
        Some("memoria") => memory(),
        Some("botoes") => buttons(),
        Some("direto") => direct(),
        Some("demo") => demo(),
        _ => {
            eprintln!("{HELP}");
            return ExitCode::from(2);
        }
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Erro: {e}");
            ExitCode::FAILURE
        }
    }
}

fn inputs() -> io::Result<Inputs> {
    let (ok, failed) = device::open_inputs()?;
    if let Some((p, e)) = failed.first() {
        return Err(io::Error::new(e.kind(), format!("não consegui abrir {}: {e}", p.display())));
    }
    if ok.is_empty() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "G502 Hero (046d:c08b) não encontrado"));
    }
    Ok(ok)
}

fn grab(inputs: &mut Inputs) -> io::Result<()> {
    for (_, d) in inputs.iter_mut() {
        d.set_nonblocking(true)?;
        d.grab()?;
    }
    Ok(())
}

/// Eventos disponíveis até `timeout`, já separados por nó.
fn read(inputs: &mut Inputs, timeout: Duration) -> io::Result<Vec<Vec<InputEvent>>> {
    let fds: Vec<_> = inputs.iter().map(|(_, d)| d.as_raw_fd()).collect();
    let ready = device::wait(&fds, timeout)?;
    fetch(inputs, ready)
}

fn fetch(inputs: &mut Inputs, ready: Vec<usize>) -> io::Result<Vec<Vec<InputEvent>>> {
    let mut out = Vec::new();
    for i in ready {
        match inputs[i].1.fetch_events() {
            Ok(ev) => out.push(ev.collect()),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
            Err(e) => return Err(e),
        }
    }
    Ok(out)
}

fn check_config() -> io::Result<()> {
    let path = macro_mouse::service::config_path()?;
    for p in macro_mouse::service::load_config(&path)? {
        println!("Perfil {}: {} botões com função própria", p.name, p.actions.len());
    }
    println!("{} está correto.", path.display());
    Ok(())
}

fn info() -> io::Result<()> {
    let (ok, failed) = device::open_inputs()?;
    println!("Entradas do G502 Hero: {}", ok.len() + failed.len());
    for (p, d) in &ok {
        println!("  {}  {}", p.display(), d.name().unwrap_or("?"));
    }
    for (p, e) in &failed {
        println!("  {}  sem acesso: {e}", p.display());
    }
    match std::fs::OpenOptions::new().write(true).open("/dev/uinput") {
        Ok(_) => println!("Teclado virtual (uinput): ok"),
        Err(e) => println!("Teclado virtual (uinput): {e}"),
    }
    let mut hid = match device::open_hidpp() {
        Ok(Some(h)) => h,
        Ok(None) => {
            println!("HID++: interface não encontrada");
            return Ok(());
        }
        Err(e) => {
            println!("HID++: sem acesso: {e}");
            return Ok(());
        }
    };
    println!("HID++:");
    for id in hidpp::features(&mut hid)? {
        println!("  {id:#06x} {}", hidpp::feature_name(id));
    }
    match hidpp::dpi(&mut hid)? {
        Some(d) => println!("DPI atual: {d}"),
        None => println!("DPI atual: não disponível"),
    }
    match hidpp::onboard_mode(&mut hid)? {
        Some(1) => println!("Modo: memória do mouse"),
        Some(2) => println!("Modo: controlado pelo computador"),
        other => println!("Modo: {other:?}"),
    }
    Ok(())
}

fn memory() -> io::Result<()> {
    let mut hid = device::open_hidpp()?
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "interface HID++ não encontrada"))?;
    let (sector, bindings) = hidpp::active_bindings(&mut hid)?;
    println!("Perfil ativo: setor {sector:#06x}");
    for (i, b) in bindings.into_iter().enumerate() {
        println!("  posição {i:2}: {:02x?} {}", b, hidpp::binding_name(b));
    }
    Ok(())
}

fn buttons() -> io::Result<()> {
    let mut inputs = inputs()?;
    println!("São 11 passos, sem pressa. Os nomes G4 a G9 estão gravados no mouse.");
    println!("Se apertar e nada acontecer, tecle Enter para pular o botão.");
    println!("O mouse fica preso ao teste até o fim. Para sair antes, use Ctrl+C no teclado.");
    // Deixa o clique ou Enter que iniciou o teste terminar.
    std::thread::sleep(Duration::from_millis(500));
    grab(&mut inputs)?;
    for (i, name) in CONTROLS.iter().enumerate() {
        while !read(&mut inputs, Duration::from_millis(150))?.is_empty() {}
        println!("\nPasso {} de {}: {name}", i + 1, CONTROLS.len());
        let seen = capture(&mut inputs, Duration::from_secs(120))?;
        if seen.is_empty() {
            println!("  nenhum evento");
        }
        for s in seen {
            println!("  {s}");
        }
    }
    Ok(())
}

static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn on_signal(_: libc::c_int) {
    STOP.store(true, Ordering::Relaxed);
}

/// Ctrl+C e afins apenas pedem a saída, para o mouse voltar ao modo normal antes.
fn stop_on_signals() {
    let handler = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
    for s in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
        // SAFETY: o tratador só grava num atômico, o que é permitido dentro de um sinal.
        unsafe { libc::signal(s, handler) };
    }
}

fn direct() -> io::Result<()> {
    let mut inputs = inputs()?;
    let hid = device::open_hidpp()?
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "interface HID++ não encontrada"))?;
    stop_on_signals();
    std::thread::sleep(Duration::from_millis(500));
    grab(&mut inputs)?;
    let mut spy = Spy::start(hid)?;
    println!("Aperte cada botão do mouse, em qualquer ordem. O nome aparece na hora.");
    println!("Termina sozinho quando todos aparecerem ou após 90 segundos. Ctrl+C encerra antes.\n");
    let (start, all) = (Instant::now(), (1u16 << NAMES.len()) - 1);
    let (mut held, mut seen) = (0u16, 0u16);
    while !STOP.load(Ordering::Relaxed) && start.elapsed() < Duration::from_secs(90) {
        let Some(mask) = spy.next()? else { continue };
        for bit in (0..16).filter(|b| mask & !held & (1 << b) != 0) {
            let first = seen & (1 << bit) == 0;
            seen |= 1 << bit;
            let name = NAMES.get(bit).copied().unwrap_or("botão desconhecido");
            let count = (seen & all).count_ones();
            println!("  {name} (bit {bit}){}", if first { format!("  {count} de {}", NAMES.len()) } else { String::new() });
        }
        held = mask;
        if seen & all == all && held == 0 {
            break;
        }
    }
    let missing: Vec<_> = (0..NAMES.len()).filter(|b| seen & (1 << b) == 0).map(|b| NAMES[b]).collect();
    if missing.is_empty() {
        println!("\nTodos os botões responderam.");
    } else {
        println!("\nNão apareceram: {}", missing.join(", "));
    }
    Ok(())
}

/// Espera o primeiro evento de botão, ou Enter para pular, e junta o que vier nos 600 ms seguintes.
fn capture(inputs: &mut Inputs, limit: Duration) -> io::Result<Vec<String>> {
    let mut end = Instant::now() + limit;
    let mut seen = Vec::new();
    let stdin = io::stdin();
    while let Some(left) = end.checked_duration_since(Instant::now()) {
        let mut fds: Vec<_> = inputs.iter().map(|(_, d)| d.as_raw_fd()).collect();
        fds.push(stdin.as_raw_fd());
        let mut ready = device::wait(&fds, left)?;
        if ready.last() == Some(&inputs.len()) {
            ready.pop();
            let mut line = String::new();
            if stdin.read_line(&mut line)? == 0 {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "rode o teste num terminal"));
            }
            if seen.is_empty() {
                return Ok(seen);
            }
        }
        for ev in fetch(inputs, ready)?.into_iter().flatten() {
            let text = match ev.destructure() {
                EventSummary::Key(_, k, v @ (0 | 1)) => {
                    format!("{k:?} {}", if v == 1 { "apertou" } else { "soltou" })
                }
                EventSummary::RelativeAxis(_, a, v)
                    if !matches!(a, evdev::RelativeAxisCode::REL_X | evdev::RelativeAxisCode::REL_Y) =>
                {
                    format!("{a:?} {v}")
                }
                _ => continue,
            };
            if seen.is_empty() {
                end = Instant::now() + Duration::from_millis(600);
            }
            seen.push(text);
        }
    }
    Ok(seen)
}

fn demo_macro() -> Macro {
    let mut steps = Vec::new();
    for k in [KeyCode::KEY_G, KeyCode::KEY_5, KeyCode::KEY_0, KeyCode::KEY_2] {
        steps.extend([Step::Down(k.code()), Step::DelayMs(20), Step::Up(k.code()), Step::DelayMs(40)]);
    }
    Macro { mode: Mode::Once, steps, gap_ms: 0 }
}

fn demo() -> io::Result<()> {
    let mut inputs = inputs()?;
    let mut out = Output::new(&inputs)?;
    // O sistema precisa reconhecer os dispositivos virtuais antes de o mouse real ser preso.
    std::thread::sleep(Duration::from_millis(800));
    grab(&mut inputs)?;
    println!("Clique num campo de texto e aperte G4. O teste termina em 30 segundos.");
    let mac = demo_macro();
    let trigger = KeyCode::BTN_SIDE.code();
    let (start, limit) = (Instant::now(), Duration::from_secs(30));
    let mut engine = Engine::default();
    while start.elapsed() < limit {
        let now = start.elapsed();
        let until = engine.next_deadline().unwrap_or(limit).min(limit).saturating_sub(now);
        for events in read(&mut inputs, until)? {
            for frame in events.split(|e| e.event_type() == EventType::SYNCHRONIZATION) {
                let mut pass = Vec::with_capacity(frame.len());
                for e in frame {
                    if e.event_type() == EventType::KEY && e.code() == trigger {
                        let keys = match e.value() {
                            1 => engine.press(trigger, &mac, start.elapsed()),
                            0 => engine.release(trigger),
                            _ => vec![],
                        };
                        send(&mut out, keys)?;
                    } else {
                        pass.push(*e);
                    }
                }
                out.emit(&pass)?;
            }
        }
        let due = engine.poll(start.elapsed());
        send(&mut out, due)?;
    }
    send(&mut out, engine.stop_all())?;
    println!("Fim do teste. O mouse voltou ao normal.");
    Ok(())
}

/// Um quadro por tecla, para apertar e soltar nunca caírem no mesmo quadro.
fn send(out: &mut Output, keys: Vec<KeyEvent>) -> io::Result<()> {
    for k in keys {
        out.emit(&[InputEvent::new(EventType::KEY.0, k.code, k.down as i32)])?;
    }
    Ok(())
}
