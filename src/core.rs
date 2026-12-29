//! Decide o que cada botão faz. Não toca em hardware, para poder ser testado.
use crate::config::{Action, Lights, Profile};
use crate::macros::{Engine, KeyEvent};
use evdev::{EventType, KeyCode, RelativeAxisCode};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    Key(KeyEvent),
    Dpi(u16),
    Profile(String),
    Lights(Lights),
}

pub struct Core {
    profiles: Vec<Profile>,
    current: usize,
    dpi: usize,
    held: u16,
    /// Botões cujo aperto virou ação: o evento normal deles fica escondido até soltar.
    taken: u16,
    /// Botão que segura o DPI temporário.
    shift: Option<u16>,
    engine: Engine,
    /// Programa em primeiro plano, em minúsculas.
    program: String,
    /// Perfil para onde voltar quando o programa sair do primeiro plano.
    before_program: Option<usize>,
}

impl Core {
    /// `profiles` nunca é vazio: `config::parse` garante.
    pub fn new(profiles: Vec<Profile>) -> Self {
        let dpi = profiles[0].dpi_start;
        Self { profiles, current: 0, dpi, held: 0, taken: 0, shift: None, engine: Engine::default(), program: String::new(), before_program: None }
    }

    fn profile(&self) -> &Profile {
        &self.profiles[self.current]
    }

    /// O que aplicar quando o mouse conecta.
    pub fn announce(&self) -> Vec<Effect> {
        let p = self.profile();
        vec![Effect::Profile(p.name.clone()), Effect::Dpi(self.current_dpi()), Effect::Lights(p.lights)]
    }

    /// Ativa o perfil do programa em primeiro plano, ou volta ao anterior.
    pub fn set_program(&mut self, class: &str) -> Vec<Effect> {
        self.program = class.trim().to_lowercase();
        let wanted = self.profiles.iter().position(|p| p.programs.contains(&self.program));
        let target = match wanted {
            Some(i) => {
                self.before_program.get_or_insert(self.current);
                i
            }
            None => match self.before_program.take() {
                Some(i) => i,
                None => return vec![],
            },
        };
        if target == self.current { vec![] } else { self.select(target) }
    }

    pub fn current_dpi(&self) -> u16 {
        self.profile().dpi[self.dpi]
    }

    /// Troca a configuração, mantendo o perfil de mesmo nome.
    pub fn reload(&mut self, profiles: Vec<Profile>) -> Vec<Effect> {
        let held = self.held;
        let mut out = self.release_all();
        // Quem ainda está apertado só age no próximo clique.
        self.held = held;
        // Fora do perfil automático, para reavaliar o programa com a configuração nova.
        let base = self.before_program.take().unwrap_or(self.current);
        let name = self.profiles[base].name.clone();
        self.profiles = profiles;
        let index = self.profiles.iter().position(|p| p.name == name).unwrap_or(0);
        out.extend(self.select(index));
        let program = self.program.clone();
        out.extend(self.set_program(&program));
        out
    }

    /// Solta tudo o que as macros seguram; usado ao sair e ao perder o mouse.
    pub fn release_all(&mut self) -> Vec<Effect> {
        self.held = 0;
        self.taken = 0;
        self.shift = None;
        self.engine.stop_all().into_iter().map(Effect::Key).collect()
    }

    fn select(&mut self, index: usize) -> Vec<Effect> {
        self.current = index;
        self.dpi = self.profile().dpi_start;
        self.shift = None;
        self.announce()
    }

    /// Recebe o conjunto de botões apertados, como o mouse informa.
    pub fn buttons(&mut self, mask: u16, now: Duration) -> Vec<Effect> {
        let changed = mask ^ self.held;
        self.held = mask;
        let mut out = Vec::new();
        for bit in (0..16u16).filter(|b| changed & (1 << b) != 0) {
            if mask & (1 << bit) != 0 {
                out.extend(self.press(bit, now));
            } else {
                self.taken &= !(1 << bit);
                out.extend(self.engine.release(bit).into_iter().map(Effect::Key));
                if self.shift == Some(bit) {
                    self.shift = None;
                    out.push(Effect::Dpi(self.current_dpi()));
                }
            }
        }
        out
    }

    fn press(&mut self, bit: u16, now: Duration) -> Vec<Effect> {
        let Some(action) = self.profile().actions.get(&bit).cloned() else { return vec![] };
        self.taken |= 1 << bit;
        match action {
            Action::Macro(m) => self.engine.press(bit, &m, now).into_iter().map(Effect::Key).collect(),
            Action::DpiUp => self.step_dpi((self.dpi + 1).min(self.profile().dpi.len() - 1)),
            Action::DpiDown => self.step_dpi(self.dpi.saturating_sub(1)),
            Action::DpiShift(d) => {
                self.shift = Some(bit);
                vec![Effect::Dpi(d)]
            }
            Action::NextProfile => self.select((self.current + 1) % self.profiles.len()),
            Action::Off => vec![],
        }
    }

    fn step_dpi(&mut self, index: usize) -> Vec<Effect> {
        self.dpi = index;
        // Com o DPI temporário ativo, o novo valor só aparece quando ele acabar.
        if self.shift.is_some() { vec![] } else { vec![Effect::Dpi(self.current_dpi())] }
    }

    pub fn poll(&mut self, now: Duration) -> Vec<Effect> {
        self.engine.poll(now).into_iter().map(Effect::Key).collect()
    }

    pub fn next_deadline(&self) -> Option<Duration> {
        self.engine.next_deadline()
    }

    /// O evento normal deste botão deve ser escondido, porque ele tem outra função?
    pub fn hides(&self, kind: EventType, code: u16, value: i32) -> bool {
        let bit = match kind {
            EventType::KEY => match KeyCode::new(code) {
                KeyCode::BTN_RIGHT => 1,
                KeyCode::BTN_MIDDLE => 2,
                KeyCode::BTN_SIDE => 3,
                KeyCode::BTN_EXTRA => 4,
                _ => return false,
            },
            EventType::RELATIVE
                if [RelativeAxisCode::REL_HWHEEL.0, RelativeAxisCode::REL_HWHEEL_HI_RES.0].contains(&code) =>
            {
                if value > 0 { 9 } else { 10 }
            }
            _ => return false,
        };
        // O soltar sempre passa: é inofensivo e evita um botão preso se o perfil mudar no meio.
        let releasing = kind == EventType::KEY && value == 0;
        !releasing && (self.taken & (1 << bit) != 0 || self.profile().actions.contains_key(&bit))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::parse;

    const TWO: &str = "
[[perfil]]
nome='um'
dpi=[400,800,1600]
dpi_inicial=800
[perfil.botoes]
G4={tecla='A'}
G6={dpi_temporario=400}
G7={funcao='dpi_menos'}
G8={funcao='dpi_mais'}
G9={funcao='proximo_perfil'}
roda_direita={tecla='B'}
[[perfil]]
nome='dois'
dpi=[3200]
dpi_inicial=3200
";
    fn core() -> Core { Core::new(parse(TWO).unwrap()) }
    fn ms(n: u64) -> Duration { Duration::from_millis(n) }
    fn key(code: u16, down: bool) -> Effect { Effect::Key(KeyEvent { code, down }) }
    const G4: u16 = 1 << 3;
    const G6: u16 = 1 << 5;
    const G7: u16 = 1 << 6;
    const G8: u16 = 1 << 7;
    const G9: u16 = 1 << 8;

    #[test]
    fn remap_holds_key_until_release() {
        let mut c = core();
        assert_eq!(c.buttons(G4, ms(0)), [key(30, true)]);
        assert_eq!(c.next_deadline(), None);
        assert_eq!(c.poll(ms(5000)), []);
        assert_eq!(c.buttons(0, ms(5001)), [key(30, false)]);
    }
    #[test]
    fn dpi_stops_at_the_ends() {
        let mut c = core();
        assert_eq!(c.buttons(G8, ms(0)), [Effect::Dpi(1600)]);
        c.buttons(0, ms(1));
        assert_eq!(c.buttons(G8, ms(2)), [Effect::Dpi(1600)]);
        for _ in 0..4 { c.buttons(0, ms(3)); c.buttons(G7, ms(4)); }
        assert_eq!(c.current_dpi(), 400);
    }
    #[test]
    fn temporary_dpi_returns_to_the_new_value() {
        let mut c = core();
        assert_eq!(c.buttons(G6, ms(0)), [Effect::Dpi(400)]);
        assert_eq!(c.buttons(G6 | G8, ms(1)), []);
        assert_eq!(c.buttons(G8, ms(2)), [Effect::Dpi(1600)]);
    }
    #[test]
    fn changing_profile_mid_press_still_releases_the_key() {
        let mut c = core();
        c.buttons(G4, ms(0));
        assert_eq!(c.buttons(G4 | G9, ms(1))[..2], [Effect::Profile("dois".into()), Effect::Dpi(3200)]);
        assert_eq!(c.buttons(G9, ms(2)), [key(30, false)]);
    }
    #[test]
    fn reload_releases_keys_and_keeps_profile() {
        let mut c = core();
        c.buttons(G9, ms(0));
        assert_eq!(c.reload(parse(TWO).unwrap())[0], Effect::Profile("dois".into()));
        let mut c = core();
        c.buttons(G4, ms(0));
        assert_eq!(c.reload(parse(TWO).unwrap())[0], key(30, false));
        assert_eq!(c.buttons(G4, ms(1)), []);
        assert_eq!(c.buttons(0, ms(2)), []);
        assert_eq!(c.buttons(G4, ms(3)), [key(30, true)]);
    }
    #[test]
    fn program_changes_profile_and_returns() {
        let text = TWO.replace("nome='dois'", "nome='dois'\nprogramas=['Jogo']");
        let mut c = Core::new(parse(&text).unwrap());
        assert_eq!(c.set_program("firefox"), []);
        assert_eq!(c.set_program("jogo")[0], Effect::Profile("dois".into()));
        assert_eq!(c.set_program("JOGO"), []);
        // Regravar a configuração com o jogo aberto não perde o perfil do jogo nem o de volta.
        c.reload(parse(&text).unwrap());
        assert_eq!(c.current_dpi(), 3200);
        assert_eq!(c.set_program("firefox")[0], Effect::Profile("um".into()));
        assert_eq!(c.set_program("firefox"), []);
    }
    #[test]
    fn hides_only_reassigned_buttons() {
        let c = core();
        let hw = RelativeAxisCode::REL_HWHEEL.0;
        assert!(c.hides(EventType::KEY, KeyCode::BTN_SIDE.code(), 1));
        assert!(!c.hides(EventType::KEY, KeyCode::BTN_SIDE.code(), 0));
        assert!(!c.hides(EventType::KEY, KeyCode::BTN_LEFT.code(), 1));
        assert!(!c.hides(EventType::KEY, KeyCode::BTN_EXTRA.code(), 1));
        assert!(c.hides(EventType::RELATIVE, hw, 1));
        assert!(!c.hides(EventType::RELATIVE, hw, -1));
        assert!(!c.hides(EventType::RELATIVE, RelativeAxisCode::REL_X.0, 5));
    }
}
