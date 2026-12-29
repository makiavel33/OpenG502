//! Leitura direta dos botões (HID++ 0x8110), sem passar pelas funções do perfil.
//! Só no modo "computador" (0x8100) o mouse informa todos os botões.
use crate::hidpp::{self, Transport};
use std::io::{self, Error, ErrorKind};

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

/// Enquanto existir, o mouse está sob controle do computador. Ao sair, volta ao modo anterior.
pub struct Spy<T: Transport> {
    t: T,
    profiles: u8,
    spy: u8,
    previous: u8,
}

impl<T: Transport> Spy<T> {
    pub fn start(mut t: T) -> io::Result<Self> {
        let missing = || Error::new(ErrorKind::Unsupported, "o mouse não oferece leitura direta dos botões");
        let profiles = hidpp::feature_index(&mut t, 0x8100)?.ok_or_else(missing)?;
        let spy = hidpp::feature_index(&mut t, 0x8110)?.ok_or_else(missing)?;
        let previous = hidpp::call(&mut t, profiles, 2, &[])?[0];
        // A partir daqui qualquer falha passa pelo Drop, que desfaz a mudança.
        let mut s = Self { t, profiles, spy, previous };
        hidpp::call(&mut s.t, profiles, 1, &[HOST])?;
        hidpp::call(&mut s.t, spy, 1, &[])?;
        Ok(s)
    }

    /// Botões pressionados agora, um bit por botão; `None` se nada mudou dentro do prazo.
    pub fn next(&mut self) -> io::Result<Option<u16>> {
        match self.t.recv() {
            Ok(r) if r.len() >= 6 && r[0] == 0x11 && r[2] == self.spy && r[3] == 0 => {
                Ok(Some(u16::from_be_bytes([r[4], r[5]])))
            }
            Ok(_) => Ok(None),
            Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::Interrupted) => Ok(None),
            Err(e) => Err(e),
        }
    }
}

impl<T: Transport> Drop for Spy<T> {
    fn drop(&mut self) {
        let a = hidpp::call(&mut self.t, self.spy, 2, &[]);
        let b = hidpp::call(&mut self.t, self.profiles, 1, &[self.previous]);
        if a.is_err() || b.is_err() {
            eprintln!("Não consegui devolver o mouse ao modo normal. Desconecte e reconecte o cabo.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::VecDeque, rc::Rc};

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
                (0, 0) => r[4] = if q[5] == 0x00 { 3 } else { 4 },
                (3, 2) => r[4] = 1,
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
        s.t.queue.push_back(vec![0x11, 0xff, 4, 0, 0x00, 0x08, 0]);
        assert_eq!(s.next().unwrap(), Some(1 << 3));
        assert_eq!(s.next().unwrap(), None);
        drop(s);
        assert_eq!(*log.borrow(), [(3, 2, 0), (3, 1, 2), (4, 1, 0), (4, 2, 0), (3, 1, 1)]);
    }
    #[test]
    fn restores_mode_when_spy_is_refused() {
        let (f, log) = fake(true);
        assert!(Spy::start(f).is_err());
        assert_eq!(log.borrow().last(), Some(&(3, 1, 1)));
    }
}
