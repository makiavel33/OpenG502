//! Leitura direta dos botões (HID++ 0x8110), sem passar pelas funções do perfil.
//! Só no modo "computador" (0x8100) o mouse informa todos os botões.
use crate::config::{Light, Lights};
use crate::hidpp::{self, Transport};
use std::collections::VecDeque;
use std::io::{self, Error, ErrorKind};
use std::os::fd::{AsRawFd, RawFd};

/// Nome de cada bit, na ordem em que os botões aparecem na memória do G502 Hero.
pub const NAMES: [&str; 11] = [
    "clique esquerdo",
    "clique direito",
    "clique da roda",
    "G4",
    "G5",
    "G6",
    "G7",
    "G8",
    "G9",
    "roda para a direita",
    "roda para a esquerda",
];

const HOST: u8 = 2;

/// Guarda os avisos de botão que chegam no meio de um comando, para nenhum clique se perder.
struct Tap<T> {
    t: T,
    spy: u8,
    masks: VecDeque<u16>,
}

impl<T: Transport> Transport for Tap<T> {
    fn send(&mut self, report: &[u8; 20]) -> io::Result<()> {
        self.t.send(report)
    }
    fn recv(&mut self) -> io::Result<Vec<u8>> {
        loop {
            let r = self.t.recv()?;
            match button_mask(&r, self.spy) {
                Some(m) => self.masks.push_back(m),
                None => return Ok(r),
            }
        }
    }
}

fn button_mask(r: &[u8], spy: u8) -> Option<u16> {
    (r.len() >= 6 && r[0] == 0x11 && r[2] == spy && r[3] == 0).then(|| u16::from_be_bytes([r[4], r[5]]))
}

/// Enquanto existir, o mouse está sob controle do computador. Ao sair, volta ao modo anterior.
pub struct Spy<T: Transport> {
    t: Tap<T>,
    profiles: u8,
    dpi: Option<u8>,
    /// Recurso das luzes, se o computador assumiu o controle delas.
    lights: Option<u8>,
    previous: u8,
}

impl<T: Transport> Spy<T> {
    pub fn start(mut t: T) -> io::Result<Self> {
        let missing = || Error::new(ErrorKind::Unsupported, "o mouse não oferece leitura direta dos botões");
        let profiles = hidpp::feature_index(&mut t, 0x8100)?.ok_or_else(missing)?;
        let spy = hidpp::feature_index(&mut t, 0x8110)?.ok_or_else(missing)?;
        let previous = hidpp::call(&mut t, profiles, 2, &[])?[0];
        let dpi = hidpp::feature_index(&mut t, 0x2201)?;
        // A partir daqui qualquer falha passa pelo Drop, que desfaz a mudança.
        let t = Tap { t, spy, masks: VecDeque::new() };
        let mut s = Self { t, profiles, dpi, lights: None, previous };
        hidpp::call(&mut s.t, profiles, 1, &[HOST])?;
        hidpp::call(&mut s.t, spy, 1, &[])?;
        Ok(s)
    }

    /// Botões pressionados agora, um bit por botão; `None` se nada mudou dentro do prazo.
    pub fn next(&mut self) -> io::Result<Option<u16>> {
        if let Some(m) = self.t.masks.pop_front() {
            return Ok(Some(m));
        }
        match self.t.t.recv() {
            Ok(r) => Ok(button_mask(&r, self.t.spy)),
            Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::Interrupted) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Só na memória temporária: a configuração gravada no mouse não muda.
    pub fn set_lights(&mut self, lights: &Lights) -> io::Result<()> {
        if lights.logo.is_none() && lights.dpi.is_none() {
            return Ok(());
        }
        let i = hidpp::feature_index(&mut self.t, 0x8070)?
            .ok_or_else(|| Error::new(ErrorKind::Unsupported, "o mouse não permite mudar as luzes"))?;
        if self.lights.is_none() {
            hidpp::call(&mut self.t, i, 8, &[1])?;
            self.lights = Some(i);
        }
        let zones = hidpp::call(&mut self.t, i, 0, &[])?[0];
        for zone in 0..zones {
            let info = hidpp::call(&mut self.t, i, 1, &[zone])?;
            let (location, effects) = (u16::from_be_bytes([info[1], info[2]]), info[3]);
            let Some(light) = (if location == LOGO { lights.logo } else { lights.dpi }) else { continue };
            let (id, data) = light_data(light);
            // O mouse espera a posição do efeito na lista da zona, não o código dele.
            let mut position = None;
            for e in 0..effects {
                let r = hidpp::call(&mut self.t, i, 2, &[zone, e])?;
                if u16::from_be_bytes([r[2], r[3]]) == id {
                    position = Some(e);
                    break;
                }
            }
            let position =
                position.ok_or_else(|| Error::new(ErrorKind::Unsupported, "o mouse não tem esse efeito de luz"))?;
            let mut p = [0u8; 13];
            p[0] = zone;
            p[1] = position;
            p[2..12].copy_from_slice(&data);
            hidpp::call(&mut self.t, i, 3, &p)?;
        }
        Ok(())
    }

    /// Há avisos já recebidos, que não vão acordar um `poll` no descritor.
    pub fn has_pending(&self) -> bool {
        !self.t.masks.is_empty()
    }

    pub fn set_dpi(&mut self, dpi: u16) -> io::Result<()> {
        let i = self.dpi.ok_or_else(|| Error::new(ErrorKind::Unsupported, "o mouse não permite mudar o DPI"))?;
        let [hi, lo] = dpi.to_be_bytes();
        hidpp::call(&mut self.t, i, 3, &[0, hi, lo]).map(|_| ())
    }
}

const LOGO: u16 = 2;

/// Código do efeito e seus parâmetros.
fn light_data(l: Light) -> (u16, [u8; 10]) {
    let mut d = [0u8; 10];
    match l {
        Light::Off => (0x00, d),
        Light::Fixed(c) => {
            d[..3].copy_from_slice(&c);
            (0x01, d)
        }
        Light::Cycle { period_ms, brightness } => {
            d[5..7].copy_from_slice(&period_ms.to_be_bytes());
            d[7] = brightness;
            (0x03, d)
        }
        Light::Breathe { color, period_ms, brightness } => {
            d[..3].copy_from_slice(&color);
            d[3..5].copy_from_slice(&period_ms.to_be_bytes());
            d[6] = brightness;
            (0x0a, d)
        }
    }
}

impl<T: Transport + AsRawFd> AsRawFd for Spy<T> {
    fn as_raw_fd(&self) -> RawFd {
        self.t.t.as_raw_fd()
    }
}

impl<T: Transport> Drop for Spy<T> {
    fn drop(&mut self) {
        if let Some(i) = self.lights {
            let _ = hidpp::call(&mut self.t, i, 8, &[0]);
        }
        let spy = self.t.spy;
        let a = hidpp::call(&mut self.t, spy, 2, &[]);
        let b = hidpp::call(&mut self.t, self.profiles, 1, &[self.previous]);
        if a.is_err() || b.is_err() {
            eprintln!("Não consegui devolver o mouse ao modo normal. Desconecte e reconecte o cabo.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};

    struct Fake {
        log: Rc<RefCell<Vec<(u8, u8, u8)>>>,
        queue: VecDeque<Vec<u8>>,
        refuse_spy: bool,
    }
    impl Transport for Fake {
        fn send(&mut self, q: &[u8; 20]) -> io::Result<()> {
            let (idx, function) = (q[2], q[3] >> 4);
            let mut r = q.to_vec();
            match (idx, function) {
                (0, 0) => r[4] = match (q[4], q[5]) { (0x81, 0x00) => 3, (0x81, 0x10) => 4, _ => 5 },
                (3, 2) => r[4] = 1,
                // Um clique chega antes da resposta ao comando de DPI.
                (5, 3) => self.queue.push_back(vec![0x11, 0xff, 4, 0, 0x00, 0x20, 0]),
                (4, 1) if self.refuse_spy => r = vec![0x11, 0xff, 0xff, q[2], q[3], 5, 0],
                _ => {}
            }
            if idx != 0 {
                self.log.borrow_mut().push((idx, function, q[4]));
            }
            self.queue.push_back(r);
            Ok(())
        }
        fn recv(&mut self) -> io::Result<Vec<u8>> {
            self.queue.pop_front().ok_or_else(|| ErrorKind::TimedOut.into())
        }
    }
    fn fake(refuse_spy: bool) -> (Fake, Rc<RefCell<Vec<(u8, u8, u8)>>>) {
        let log = Rc::default();
        (Fake { log: Rc::clone(&log), queue: VecDeque::new(), refuse_spy }, log)
    }
    #[test]
    fn reads_mask_and_restores_mode() {
        let (f, log) = fake(false);
        let mut s = Spy::start(f).unwrap();
        s.t.t.queue.push_back(vec![0x11, 0xff, 4, 0, 0x00, 0x08, 0]);
        assert_eq!(s.next().unwrap(), Some(1 << 3));
        assert_eq!(s.next().unwrap(), None);
        drop(s);
        assert_eq!(*log.borrow(), [(3, 2, 0), (3, 1, 2), (4, 1, 0), (4, 2, 0), (3, 1, 1)]);
    }
    #[test]
    fn click_during_dpi_change_is_kept() {
        let mut s = Spy::start(fake(false).0).unwrap();
        s.set_dpi(1600).unwrap();
        assert!(s.has_pending());
        assert_eq!(s.next().unwrap(), Some(1 << 5));
    }
    #[test]
    fn restores_mode_when_spy_is_refused() {
        let (f, log) = fake(true);
        assert!(Spy::start(f).is_err());
        assert_eq!(log.borrow().last(), Some(&(3, 1, 1)));
    }
}
