//! Acesso ao G502 Hero: eventos do Linux (evdev), HID++ (hidraw) e saída virtual (uinput).
use crate::hidpp::Transport;
use evdev::uinput::VirtualDevice;
use evdev::{AttributeSet, Device, EventType, InputEvent, KeyCode, RelativeAxisCode};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Error, ErrorKind, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::path::PathBuf;
use std::time::Duration;

pub const VENDOR: u16 = 0x046d;
pub const PRODUCT: u16 = 0xc08b;

/// Nós do mouse que puderam ser abertos, e os que falharam (normalmente por permissão).
pub fn open_inputs() -> io::Result<(Vec<(PathBuf, Device)>, Vec<(PathBuf, Error)>)> {
    let (mut ok, mut failed) = (Vec::new(), Vec::new());
    for entry in fs::read_dir("/sys/class/input")? {
        let entry = entry?;
        let name = entry.file_name();
        if !name.to_string_lossy().starts_with("event") {
            continue;
        }
        let id = |f: &str| {
            fs::read_to_string(entry.path().join("device/id").join(f))
                .ok()
                .and_then(|s| u16::from_str_radix(s.trim(), 16).ok())
        };
        if id("vendor") != Some(VENDOR) || id("product") != Some(PRODUCT) {
            continue;
        }
        let path = PathBuf::from("/dev/input").join(&name);
        match Device::open(&path) {
            Ok(d) => ok.push((path, d)),
            Err(e) => failed.push((path, e)),
        }
    }
    ok.sort_by(|a, b| a.0.cmp(&b.0));
    Ok((ok, failed))
}

/// Espera dados em algum dos descritores e devolve os índices prontos.
pub fn wait(fds: &[RawFd], timeout: Duration) -> io::Result<Vec<usize>> {
    let mut p: Vec<libc::pollfd> =
        fds.iter().map(|&fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 }).collect();
    // Arredonda para cima, para não girar em falso quando falta menos de 1 ms.
    let ms = timeout.as_micros().div_ceil(1000).min(i32::MAX as u128) as i32;
    // SAFETY: `p` é válido e tem exatamente `p.len()` elementos durante a chamada.
    if unsafe { libc::poll(p.as_mut_ptr(), p.len() as libc::nfds_t, ms) } < 0 {
        let e = Error::last_os_error();
        return if e.kind() == ErrorKind::Interrupted { Ok(vec![]) } else { Err(e) };
    }
    Ok(p.iter().enumerate().filter(|(_, x)| x.revents != 0).map(|(i, _)| i).collect())
}

pub struct HidRaw(File);

/// Procura a interface HID++ do mouse. `Ok(None)` se o mouse não estiver ligado.
pub fn open_hidpp() -> io::Result<Option<HidRaw>> {
    let Ok(dir) = fs::read_dir("/sys/class/hidraw") else { return Ok(None) };
    for entry in dir {
        let entry = entry?;
        let dev = entry.path().join("device");
        let uevent = fs::read_to_string(dev.join("uevent")).unwrap_or_default();
        if !uevent.to_uppercase().contains(&format!("{VENDOR:08X}:{PRODUCT:08X}")) {
            continue;
        }
        // HID++ longo: relatório 0x11 numa página de uso do fabricante (0xff00).
        let desc = fs::read(dev.join("report_descriptor")).unwrap_or_default();
        let has = |pat: &[u8]| desc.windows(pat.len()).any(|w| w == pat);
        if has(&[0x06, 0x00, 0xff]) && has(&[0x85, 0x11]) {
            let path = PathBuf::from("/dev").join(entry.file_name());
            return OpenOptions::new().read(true).write(true).open(path).map(|f| Some(HidRaw(f)));
        }
    }
    Ok(None)
}

impl AsRawFd for HidRaw {
    fn as_raw_fd(&self) -> RawFd {
        self.0.as_raw_fd()
    }
}

impl Transport for HidRaw {
    fn send(&mut self, r: &[u8; 20]) -> io::Result<()> {
        self.0.write_all(r)
    }
    fn recv(&mut self) -> io::Result<Vec<u8>> {
        if wait(&[self.0.as_raw_fd()], Duration::from_secs(1))?.is_empty() {
            return Err(Error::new(ErrorKind::TimedOut, "o mouse não respondeu"));
        }
        let mut b = [0u8; 64];
        let n = self.0.read(&mut b)?;
        Ok(b[..n].to_vec())
    }
}

/// Botões de mouse e de controle; o resto é teclado.
fn is_button(code: u16) -> bool {
    (0x100..0x160).contains(&code)
}

/// Mouse e teclado virtuais separados, para o sistema classificar cada um corretamente.
pub struct Output {
    mouse: VirtualDevice,
    keyboard: VirtualDevice,
}

impl Output {
    pub fn new(inputs: &[(PathBuf, Device)]) -> io::Result<Self> {
        let mut buttons = AttributeSet::<KeyCode>::new();
        let mut keys = AttributeSet::<KeyCode>::new();
        let mut axes = AttributeSet::<RelativeAxisCode>::new();
        // Todas as teclas comuns, pois uma macro pode usar qualquer uma.
        (1..0xf0).for_each(|c| keys.insert(KeyCode::new(c)));
        for (_, d) in inputs {
            for k in d.supported_keys().into_iter().flat_map(|s| s.iter()) {
                if is_button(k.code()) { buttons.insert(k) } else { keys.insert(k) }
            }
            d.supported_relative_axes().into_iter().flat_map(|s| s.iter()).for_each(|a| axes.insert(a));
        }
        Ok(Self {
            mouse: VirtualDevice::builder()?
                .name("Macro Mouse (mouse)")
                .with_keys(&buttons)?
                .with_relative_axes(&axes)?
                .build()?,
            keyboard: VirtualDevice::builder()?.name("Macro Mouse (teclado)").with_keys(&keys)?.build()?,
        })
    }

    /// `emit` acrescenta o SYN; quem chama passa um quadro por vez.
    pub fn emit(&mut self, frame: &[InputEvent]) -> io::Result<()> {
        let (keys, mouse): (Vec<InputEvent>, Vec<InputEvent>) = frame
            .iter()
            .filter(|e| matches!(e.event_type(), EventType::KEY | EventType::RELATIVE))
            .partition(|e| e.event_type() == EventType::KEY && !is_button(e.code()));
        if !mouse.is_empty() {
            self.mouse.emit(&mouse)?;
        }
        if !keys.is_empty() {
            self.keyboard.emit(&keys)?;
        }
        Ok(())
    }
}
