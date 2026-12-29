//! Motor de macros. Não toca em hardware nem no relógio: recebe o tempo e devolve
//! as teclas a emitir, o que permite testá-lo sem mouse.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Step {
    /// Código de tecla ou botão do Linux (KEY_*, BTN_*).
    Down(u16),
    Up(u16),
    DelayMs(u64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    /// Executa uma vez por clique, até o fim.
    Once,
    /// Repete enquanto o botão estiver pressionado.
    WhileHeld,
    /// Um clique começa a repetir, outro para.
    Toggle,
    /// Executa uma vez e mantém as teclas apertadas até soltar o botão.
    Hold,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Macro {
    pub mode: Mode,
    pub steps: Vec<Step>,
    /// Pausa entre repetições.
    pub gap_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyEvent {
    pub code: u16,
    pub down: bool,
}

/// Intervalo mínimo entre repetições, para uma macro sem atrasos não travar o sistema.
const MIN_GAP_MS: u64 = 5;

struct Running {
    mac: Macro,
    next: usize,
    due: Duration,
    held: Vec<u16>,
}

#[derive(Default)]
pub struct Engine {
    running: BTreeMap<u16, Running>,
    /// Quantas macros seguram cada tecla; só solta quando chega a zero.
    refs: BTreeMap<u16, usize>,
}

impl Engine {
    /// `trigger` é o botão do mouse que disparou a macro.
    pub fn press(&mut self, trigger: u16, mac: &Macro, now: Duration) -> Vec<KeyEvent> {
        if let Some(r) = self.running.get(&trigger) {
            return match r.mac.mode {
                Mode::Toggle => self.stop(trigger),
                _ => Vec::new(),
            };
        }
        if mac.steps.is_empty() {
            return Vec::new();
        }
        let r = Running { mac: mac.clone(), next: 0, due: now, held: Vec::new() };
        self.running.insert(trigger, r);
        self.poll(now)
    }

    pub fn release(&mut self, trigger: u16) -> Vec<KeyEvent> {
        match self.running.get(&trigger) {
            Some(r) if matches!(r.mac.mode, Mode::WhileHeld | Mode::Hold) => self.stop(trigger),
            _ => Vec::new(),
        }
    }

    /// Para uma macro e solta tudo o que ela deixou pressionado.
    pub fn stop(&mut self, trigger: u16) -> Vec<KeyEvent> {
        let mut out = Vec::new();
        if let Some(r) = self.running.remove(&trigger) {
            for code in r.held.into_iter().rev() {
                unref(&mut self.refs, code, &mut out);
            }
        }
        out
    }

    pub fn stop_all(&mut self) -> Vec<KeyEvent> {
        let ids: Vec<u16> = self.running.keys().copied().collect();
        ids.into_iter().flat_map(|t| self.stop(t)).collect()
    }

    /// Quando `poll` precisa ser chamado de novo.
    pub fn next_deadline(&self) -> Option<Duration> {
        self.running.values().map(|r| r.due).filter(|d| *d != Duration::MAX).min()
    }

    pub fn poll(&mut self, now: Duration) -> Vec<KeyEvent> {
        let mut out = Vec::new();
        let mut finished = Vec::new();
        for (&trigger, r) in self.running.iter_mut() {
            while r.due <= now {
                match r.mac.steps.get(r.next) {
                    Some(Step::Down(c)) => {
                        r.next += 1;
                        if !r.held.contains(c) {
                            r.held.push(*c);
                            let n = self.refs.entry(*c).or_insert(0);
                            *n += 1;
                            if *n == 1 {
                                out.push(KeyEvent { code: *c, down: true });
                            }
                        }
                    }
                    Some(Step::Up(c)) => {
                        r.next += 1;
                        if let Some(i) = r.held.iter().position(|h| h == c) {
                            r.held.remove(i);
                            unref(&mut self.refs, *c, &mut out);
                        }
                    }
                    Some(Step::DelayMs(ms)) => {
                        r.next += 1;
                        r.due += Duration::from_millis(*ms);
                    }
                    None if r.mac.mode == Mode::Once => {
                        finished.push(trigger);
                        break;
                    }
                    None if r.mac.mode == Mode::Hold => r.due = Duration::MAX,
                    None => {
                        r.next = 0;
                        // Conta a partir de `now`: após uma pausa longa não dispara repetições acumuladas.
                        r.due = now + Duration::from_millis(r.mac.gap_ms.max(MIN_GAP_MS));
                    }
                }
            }
        }
        for t in finished {
            out.extend(self.stop(t));
        }
        out
    }
}

fn unref(refs: &mut BTreeMap<u16, usize>, code: u16, out: &mut Vec<KeyEvent>) {
    if let Some(n) = refs.get_mut(&code) {
        *n -= 1;
        if *n == 0 {
            refs.remove(&code);
            out.push(KeyEvent { code, down: false });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const T: u16 = 0x113;
    fn ms(n: u64) -> Duration { Duration::from_millis(n) }
    fn d(code: u16) -> KeyEvent { KeyEvent { code, down: true } }
    fn u(code: u16) -> KeyEvent { KeyEvent { code, down: false } }
    fn mac(mode: Mode, steps: Vec<Step>) -> Macro { Macro { mode, steps, gap_ms: 10 } }
    fn tap() -> Vec<Step> { vec![Step::Down(30), Step::DelayMs(20), Step::Up(30)] }

    #[test]
    fn once_respects_delay_and_ignores_release() {
        let mut e = Engine::default();
        assert_eq!(e.press(T, &mac(Mode::Once, tap()), ms(0)), [d(30)]);
        assert_eq!(e.release(T), []);
        assert_eq!(e.poll(ms(19)), []);
        assert_eq!(e.next_deadline(), Some(ms(20)));
        assert_eq!(e.poll(ms(20)), [u(30)]);
        assert_eq!(e.next_deadline(), None);
    }
    #[test]
    fn while_held_repeats_and_releases_keys_on_stop() {
        let mut e = Engine::default();
        let m = mac(Mode::WhileHeld, tap());
        e.press(T, &m, ms(0));
        assert_eq!(e.poll(ms(20)), [u(30)]);
        assert_eq!(e.poll(ms(30)), [d(30)]);
        assert_eq!(e.release(T), [u(30)]);
        assert_eq!(e.poll(ms(999)), []);
    }
    #[test]
    fn toggle_stops_on_second_press() {
        let mut e = Engine::default();
        let m = mac(Mode::Toggle, tap());
        assert_eq!(e.press(T, &m, ms(0)), [d(30)]);
        assert_eq!(e.release(T), []);
        assert_eq!(e.press(T, &m, ms(5)), [u(30)]);
        assert_eq!(e.next_deadline(), None);
    }
    #[test]
    fn repeating_macro_without_delays_terminates() {
        let mut e = Engine::default();
        let m = Macro { mode: Mode::Toggle, steps: vec![Step::Down(30), Step::Up(30)], gap_ms: 0 };
        assert_eq!(e.press(T, &m, ms(0)).len(), 2);
        assert_eq!(e.next_deadline(), Some(ms(5)));
    }
    #[test]
    fn shared_key_is_released_only_by_the_last_macro() {
        let mut e = Engine::default();
        let m = mac(Mode::WhileHeld, vec![Step::Down(42), Step::DelayMs(1000)]);
        assert_eq!(e.press(1, &m, ms(0)), [d(42)]);
        assert_eq!(e.press(2, &m, ms(0)), []);
        assert_eq!(e.release(1), []);
        assert_eq!(e.release(2), [u(42)]);
    }
    #[test]
    fn once_releases_forgotten_keys() {
        let mut e = Engine::default();
        assert_eq!(e.press(T, &mac(Mode::Once, vec![Step::Down(42)]), ms(0)), [d(42), u(42)]);
    }
}
