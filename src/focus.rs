//! Descobre o programa em primeiro plano: Hyprland, ou X11 (que também cobre jogos no XWayland).
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, SystemTime};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{AtomEnum, ChangeWindowAttributesAux, ConnectionExt, EventMask};
use x11rb::protocol::Event;

/// Envia uma linha com a classe da janela a cada troca. Funciona em segundo plano até o fim do processo.
pub fn watch() -> std::io::Result<UnixStream> {
    let (rx, tx) = UnixStream::pair()?;
    rx.set_nonblocking(true)?;
    std::thread::spawn(move || loop {
        // Cada função só volta quando a sessão gráfica cai ou não existe.
        let _ = hyprland(&tx);
        let _ = x11(&tx);
        std::thread::sleep(Duration::from_secs(3));
    });
    Ok(rx)
}

fn send(mut tx: &UnixStream, class: &str) -> std::io::Result<()> {
    writeln!(tx, "{}", class.replace('\n', " "))
}

/// Pasta da sessão mais recente do Hyprland. Não depende da variável de ambiente,
/// que pode não chegar aos serviços do systemd.
fn hyprland_dirs() -> Vec<PathBuf> {
    let Some(base) = std::env::var_os("XDG_RUNTIME_DIR") else { return vec![] };
    let mut dirs: Vec<(SystemTime, PathBuf)> = std::fs::read_dir(PathBuf::from(base).join("hypr"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    dirs.sort_by(|a, b| b.0.cmp(&a.0));
    dirs.into_iter().map(|d| d.1).collect()
}

fn hyprland(tx: &UnixStream) -> std::io::Result<()> {
    for dir in hyprland_dirs() {
        let Ok(events) = UnixStream::connect(dir.join(".socket2.sock")) else { continue };
        if let Ok(mut s) = UnixStream::connect(dir.join(".socket.sock")) {
            let mut text = String::new();
            if s.write_all(b"activewindow").and_then(|_| s.read_to_string(&mut text)).is_ok() {
                let class = text.lines().find_map(|l| l.trim().strip_prefix("class: "));
                send(tx, class.unwrap_or(""))?;
            }
        }
        for line in BufReader::new(events).split(b'\n') {
            if let Some(class) = hyprland_class(&String::from_utf8_lossy(&line?)) {
                send(tx, class)?;
            }
        }
        break;
    }
    Ok(())
}

fn hyprland_class(line: &str) -> Option<&str> {
    line.strip_prefix("activewindow>>").map(|d| d.split(',').next().unwrap_or(""))
}

/// Um serviço iniciado antes da sessão gráfica não herda DISPLAY; o systemd recebe o valor depois.
fn import_display() {
    if std::env::var_os("DISPLAY").is_some() {
        return;
    }
    let Ok(out) = Command::new("systemctl").args(["--user", "show-environment"]).output() else { return };
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        if let Some((k @ ("DISPLAY" | "XAUTHORITY"), v)) = line.split_once('=') {
            // SAFETY: só esta linha de execução lê ou muda o ambiente depois do início.
            unsafe { std::env::set_var(k, v) };
        }
    }
}

fn x11(tx: &UnixStream) -> Result<(), Box<dyn std::error::Error>> {
    import_display();
    let (c, screen) = x11rb::connect(None)?;
    let root = c.setup().roots[screen].root;
    let active = c.intern_atom(false, b"_NET_ACTIVE_WINDOW")?.reply()?.atom;
    c.change_window_attributes(root, &ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE))?
        .check()?;
    let class = || -> Result<String, Box<dyn std::error::Error>> {
        let w = c.get_property(false, root, active, AtomEnum::WINDOW, 0, 1)?.reply()?;
        let Some(window) = w.value32().and_then(|mut v| v.next()).filter(|w| *w != 0) else {
            return Ok(String::new());
        };
        // A janela pode fechar entre as duas perguntas.
        let Ok(r) = c.get_property(false, window, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 256)?.reply() else {
            return Ok(String::new());
        };
        Ok(wm_class(&r.value))
    };
    send(tx, &class()?)?;
    loop {
        if let Event::PropertyNotify(e) = c.wait_for_event()? {
            if e.atom == active {
                send(tx, &class()?)?;
            }
        }
    }
}

/// WM_CLASS traz "instância\0classe\0"; a classe é a segunda parte.
fn wm_class(raw: &[u8]) -> String {
    let mut parts = raw.split(|b| *b == 0).filter(|p| !p.is_empty());
    let first = parts.next().unwrap_or(b"");
    String::from_utf8_lossy(parts.next().unwrap_or(first)).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_class_from_both_systems() {
        assert_eq!(hyprland_class("activewindow>>steam_app_570,Dota 2, o jogo"), Some("steam_app_570"));
        assert_eq!(hyprland_class("activewindow>>,"), Some(""));
        assert_eq!(hyprland_class("activewindowv2>>55d0"), None);
        assert_eq!(wm_class(b"Navigator\0firefox\0"), "firefox");
        assert_eq!(wm_class(b"xterm\0"), "xterm");
    }
}
