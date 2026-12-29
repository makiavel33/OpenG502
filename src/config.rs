//! Arquivo de configuração: perfis, DPI e a ação de cada botão.
use crate::macros::{Macro, Mode, Step};
use evdev::KeyCode;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::str::FromStr;

/// Nomes usados no arquivo, na ordem dos bits que o mouse envia.
pub const BUTTONS: [&str; 11] =
    ["esquerdo", "direito", "meio", "G4", "G5", "G6", "G7", "G8", "G9", "roda_direita", "roda_esquerda"];

pub const DEFAULT: &str = r#"# Configuração do macro-mouse. O serviço relê este arquivo quando ele muda.
#
# Botões: direito, meio, G4, G5, G6, G7, G8, G9, roda_direita, roda_esquerda
# Ações:
#   { tecla = "LEFTCTRL+C" }        segura a combinação enquanto o botão estiver apertado
#   { funcao = "dpi_mais" }         também dpi_menos, proximo_perfil e desligado
#   { dpi_temporario = 400 }        muda o DPI enquanto o botão estiver apertado
#   { macro = ["tecla G", "esperar 50", "apertar A", "soltar A"], modo = "uma_vez" }
#     modo: uma_vez, segurando (repete enquanto aperta) ou alternar (liga e desliga)
#     intervalo_ms: pausa entre repetições
# Cliques, roda, G4 e G5 que não aparecem aqui mantêm a função normal.
# G6, G7, G8 e G9 que não aparecem aqui ficam sem função enquanto o serviço roda.

# programas: o perfil entra sozinho quando um destes programas está em primeiro plano
# luzes: efeito fixa, respirar, ciclo ou desligada, para o logo e para os indicadores de dpi

[[perfil]]
nome = "Padrão"
dpi = [400, 800, 1200, 2400, 3200]
dpi_inicial = 1200

[perfil.botoes]
G6 = { dpi_temporario = 400 }
G7 = { funcao = "dpi_menos" }
G8 = { funcao = "dpi_mais" }
G9 = { funcao = "proximo_perfil" }
"#;

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Macro(Macro),
    DpiUp,
    DpiDown,
    DpiShift(u16),
    NextProfile,
    Off,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub name: String,
    pub dpi: Vec<u16>,
    pub dpi_start: usize,
    /// Classes de janela que ativam este perfil, em minúsculas.
    pub programs: Vec<String>,
    pub lights: Lights,
    /// Pela posição do bit em `BUTTONS`.
    pub actions: BTreeMap<u16, Action>,
}

/// `None` deixa a luz como o mouse a definiu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Lights {
    pub logo: Option<Light>,
    pub dpi: Option<Light>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Light {
    Off,
    Fixed([u8; 3]),
    Breathe { color: [u8; 3], period_ms: u16, brightness: u8 },
    Cycle { period_ms: u16, brightness: u8 },
}

/// O arquivo como está escrito. A janela lê e grava por aqui.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawConfig {
    perfil: Vec<RawProfile>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawProfile {
    nome: String,
    dpi: Vec<u16>,
    dpi_inicial: u16,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    programas: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    luzes: BTreeMap<String, RawLight>,
    #[serde(default)]
    botoes: BTreeMap<String, RawAction>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLight {
    efeito: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    periodo_ms: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    brilho: Option<u8>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawAction {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tecla: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    funcao: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dpi_temporario: Option<u16>,
    #[serde(rename = "macro", default, skip_serializing_if = "Option::is_none")]
    passos: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    modo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    intervalo_ms: Option<u64>,
}

const SAVED_HEADER: &str = "# Gravado pela janela do macro-mouse. Também pode ser editado à mão.\n\n";

pub fn read_raw(text: &str) -> Result<RawConfig, String> {
    toml::from_str(text).map_err(|e| e.to_string())
}

/// Texto pronto para gravar, só se o serviço conseguir lê-lo de volta.
pub fn write_raw(raw: &RawConfig) -> Result<String, String> {
    let text = format!("{SAVED_HEADER}{}", toml::to_string_pretty(raw).map_err(|e| e.to_string())?);
    parse(&text)?;
    Ok(text)
}

/// O arquivo foi escrito à mão (ou é o padrão), com comentários que a janela não preserva?
pub fn is_handwritten(text: &str) -> bool {
    !text.starts_with(SAVED_HEADER) && text != DEFAULT
}

pub fn parse(text: &str) -> Result<Vec<Profile>, String> {
    let raw = read_raw(text)?;
    if raw.perfil.is_empty() {
        return Err("é preciso ter ao menos um perfil".into());
    }
    raw.perfil
        .into_iter()
        .map(|p| {
            let name = p.nome.clone();
            profile(p).map_err(|e| format!("perfil \"{name}\": {e}"))
        })
        .collect()
}

fn profile(p: RawProfile) -> Result<Profile, String> {
    p.dpi.iter().try_for_each(|d| check_dpi(*d))?;
    let dpi_start = p
        .dpi
        .iter()
        .position(|d| *d == p.dpi_inicial)
        .ok_or("dpi_inicial precisa estar na lista dpi")?;
    let mut lights = Lights::default();
    for (zone, raw) in p.luzes {
        let l = light(raw).map_err(|e| format!("luz {zone}: {e}"))?;
        match zone.as_str() {
            "logo" => lights.logo = Some(l),
            "dpi" => lights.dpi = Some(l),
            _ => return Err(format!("luz desconhecida: {zone}")),
        }
    }
    let mut actions = BTreeMap::new();
    for (button, raw) in p.botoes {
        let bit = BUTTONS.iter().position(|b| *b == button).ok_or(format!("botão desconhecido: {button}"))?;
        if bit == 0 {
            return Err("o clique esquerdo não pode ser trocado, para você nunca ficar sem ele".into());
        }
        actions.insert(bit as u16, action(raw).map_err(|e| format!("{button}: {e}"))?);
    }
    let programs = p.programas.iter().map(|s| s.trim().to_lowercase()).collect();
    Ok(Profile { name: p.nome, dpi: p.dpi, dpi_start, programs, lights, actions })
}

fn light(l: RawLight) -> Result<Light, String> {
    let color = || {
        let hex = l.cor.as_deref().and_then(|c| c.strip_prefix('#')).filter(|h| h.len() == 6);
        let n = hex.and_then(|h| u32::from_str_radix(h, 16).ok()).ok_or("cor precisa ser como \"#19a9e2\"")?;
        let [_, r, g, b] = n.to_be_bytes();
        Ok::<_, String>([r, g, b])
    };
    let period_ms = l.periodo_ms.unwrap_or(5000);
    let brightness = l.brilho.unwrap_or(100);
    if !(1..=100).contains(&brightness) {
        return Err("brilho vai de 1 a 100".into());
    }
    if !(1000..=20000).contains(&period_ms) {
        return Err("periodo_ms vai de 1000 a 20000".into());
    }
    match l.efeito.as_str() {
        "desligada" => Ok(Light::Off),
        "fixa" => {
            let scale = |v: u8| (v as u16 * brightness as u16 / 100) as u8;
            Ok(Light::Fixed(color()?.map(scale)))
        }
        "respirar" => Ok(Light::Breathe { color: color()?, period_ms, brightness }),
        "ciclo" => Ok(Light::Cycle { period_ms, brightness }),
        e => Err(format!("efeito desconhecido: {e}")),
    }
}

/// Limites do sensor HERO 25K.
fn check_dpi(d: u16) -> Result<(), String> {
    if (100..=25600).contains(&d) && d % 50 == 0 {
        Ok(())
    } else {
        Err(format!("DPI {d} inválido: use de 100 a 25600, de 50 em 50"))
    }
}

fn action(a: RawAction) -> Result<Action, String> {
    if a.passos.is_none() && (a.modo.is_some() || a.intervalo_ms.is_some()) {
        return Err("modo e intervalo_ms só valem para macro".into());
    }
    match (a.tecla, a.funcao, a.dpi_temporario, a.passos) {
        (Some(t), None, None, None) => {
            let steps = keys(&t)?.into_iter().map(Step::Down).collect();
            Ok(Action::Macro(Macro { mode: Mode::Hold, steps, gap_ms: 0 }))
        }
        (None, Some(f), None, None) => match f.as_str() {
            "dpi_mais" => Ok(Action::DpiUp),
            "dpi_menos" => Ok(Action::DpiDown),
            "proximo_perfil" => Ok(Action::NextProfile),
            "desligado" => Ok(Action::Off),
            _ => Err(format!("função desconhecida: {f}")),
        },
        (None, None, Some(d), None) => check_dpi(d).map(|_| Action::DpiShift(d)),
        (None, None, None, Some(list)) => {
            let mode = match a.modo.as_deref() {
                None | Some("uma_vez") => Mode::Once,
                Some("segurando") => Mode::WhileHeld,
                Some("alternar") => Mode::Toggle,
                Some(m) => return Err(format!("modo desconhecido: {m}")),
            };
            let mut steps = Vec::new();
            for s in &list {
                step(s, &mut steps).map_err(|e| format!("passo \"{s}\": {e}"))?;
            }
            Ok(Action::Macro(Macro { mode, steps, gap_ms: a.intervalo_ms.unwrap_or(50) }))
        }
        _ => Err("use exatamente um entre tecla, funcao, dpi_temporario e macro".into()),
    }
}

fn step(s: &str, out: &mut Vec<Step>) -> Result<(), String> {
    let (verb, arg) = s.trim().split_once(' ').ok_or("falta o valor")?;
    match verb {
        "esperar" => out.push(Step::DelayMs(arg.trim().parse().map_err(|_| "tempo inválido, use milissegundos")?)),
        "apertar" => out.extend(keys(arg)?.into_iter().map(Step::Down)),
        "soltar" => out.extend(keys(arg)?.into_iter().map(Step::Up)),
        "tecla" => {
            let k = keys(arg)?;
            out.extend(k.iter().copied().map(Step::Down));
            // Alguns jogos ignoram toques mais curtos que um quadro.
            out.push(Step::DelayMs(20));
            out.extend(k.into_iter().rev().map(Step::Up));
        }
        _ => return Err("use tecla, apertar, soltar ou esperar".into()),
    }
    Ok(())
}

/// "LEFTCTRL+C", "KEY_C" ou "BTN_LEFT".
fn keys(s: &str) -> Result<Vec<u16>, String> {
    s.split('+')
        .map(|k| {
            let k = k.trim().to_uppercase();
            let full = if k.starts_with("KEY_") || k.starts_with("BTN_") { k.clone() } else { format!("KEY_{k}") };
            KeyCode::from_str(&full).map(|c| c.code()).map_err(|_| format!("tecla desconhecida: {k}"))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn with(botoes: &str) -> Result<Vec<Profile>, String> {
        parse(&format!("[[perfil]]\nnome='a'\ndpi=[800]\ndpi_inicial=800\n[perfil.botoes]\n{botoes}"))
    }
    #[test]
    fn default_file_is_valid() {
        let p = parse(DEFAULT).unwrap();
        assert_eq!((p[0].dpi[p[0].dpi_start], p[0].actions.len()), (1200, 4));
    }
    #[test]
    fn parses_keys_and_macros() {
        let p = with("G4={tecla='leftctrl+c'}\nG5={macro=['tecla G','esperar 5'],modo='segurando',intervalo_ms=7}").unwrap();
        let Action::Macro(k) = &p[0].actions[&3] else { panic!() };
        assert_eq!((k.mode, &k.steps[..]), (Mode::Hold, &[Step::Down(29), Step::Down(46)][..]));
        let Action::Macro(m) = &p[0].actions[&4] else { panic!() };
        assert_eq!(m.steps, [Step::Down(34), Step::DelayMs(20), Step::Up(34), Step::DelayMs(5)]);
        assert_eq!((m.mode, m.gap_ms), (Mode::WhileHeld, 7));
    }
    #[test]
    fn window_round_trip_keeps_everything() {
        let text = "[[perfil]]\nnome='Jogo \"x\"'\ndpi=[800]\ndpi_inicial=800\nprogramas=['Steam_App_1']\n[perfil.luzes]\nlogo={efeito='fixa',cor='#ff8000',brilho=50}\n[perfil.botoes]\nG4={macro=['tecla A'],modo='alternar'}\nG9={funcao='desligado'}";
        let saved = write_raw(&read_raw(text).unwrap()).unwrap();
        let p = parse(&saved).unwrap();
        assert_eq!(p, parse(text).unwrap());
        assert_eq!(p[0].programs, ["steam_app_1"]);
        assert_eq!(p[0].lights.logo, Some(Light::Fixed([127, 64, 0])));
        assert!(!is_handwritten(&saved) && is_handwritten(text) && !is_handwritten(DEFAULT));
    }
    #[test]
    fn explains_mistakes() {
        for (text, expected) in [
            ("G4={tecla='XYZW'}", "tecla desconhecida"),
            ("G99={tecla='A'}", "botão desconhecido"),
            ("esquerdo={tecla='A'}", "clique esquerdo"),
            ("G4={tecla='A',funcao='desligado'}", "exatamente um"),
            ("G4={dpi_temporario=50}", "DPI 50"),
            ("G4={macro=['esperar x']}", "tempo inválido"),
        ] {
            let e = with(text).unwrap_err();
            assert!(e.contains(expected), "{text}: {e}");
        }
    }
}
