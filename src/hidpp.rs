//! HID++ 2.0, o protocolo da Logitech para DPI, luzes e perfis. Aqui só há leituras.
use std::io::{self, Error, ErrorKind};

/// Dispositivo ligado direto por cabo.
const WIRED: u8 = 0xff;
const SW_ID: u8 = 0x0a;

pub trait Transport {
    fn send(&mut self, report: &[u8; 20]) -> io::Result<()>;
    /// Próximo relatório recebido, ou erro `TimedOut`.
    fn recv(&mut self) -> io::Result<Vec<u8>>;
}

pub fn call<T: Transport>(t: &mut T, feature_index: u8, function: u8, params: &[u8]) -> io::Result<Vec<u8>> {
    let fs = (function << 4) | SW_ID;
    let mut req = [0u8; 20];
    req[..4].copy_from_slice(&[0x11, WIRED, feature_index, fs]);
    req[4..4 + params.len()].copy_from_slice(params);
    t.send(&req)?;
    // Outros relatórios (notificações do mouse) podem chegar antes da resposta.
    for _ in 0..64 {
        let r = t.recv()?;
        if r.len() < 7 || !matches!(r[0], 0x10 | 0x11) || r[1] != WIRED {
            continue;
        }
        if r[2] == feature_index && r[3] == fs {
            return Ok(r[4..].to_vec());
        }
        if matches!(r[2], 0xff | 0x8f) && r[3] == feature_index && r[4] == fs {
            return Err(Error::new(ErrorKind::Other, format!("o mouse recusou o pedido (erro {:#04x})", r[5])));
        }
    }
    Err(Error::new(ErrorKind::TimedOut, "sem resposta HID++"))
}

/// Índice do recurso neste mouse, ou `None` se ele não o tiver.
pub fn feature_index<T: Transport>(t: &mut T, id: u16) -> io::Result<Option<u8>> {
    let r = call(t, 0, 0, &id.to_be_bytes())?;
    Ok((r[0] != 0).then_some(r[0]))
}

pub fn features<T: Transport>(t: &mut T) -> io::Result<Vec<u16>> {
    let set = feature_index(t, 0x0001)?
        .ok_or_else(|| Error::new(ErrorKind::Unsupported, "o mouse não lista seus recursos"))?;
    let count = call(t, set, 0, &[])?[0];
    (1..=count).map(|i| call(t, set, 1, &[i]).map(|r| u16::from_be_bytes([r[0], r[1]]))).collect()
}

pub fn dpi<T: Transport>(t: &mut T) -> io::Result<Option<u16>> {
    let Some(i) = feature_index(t, 0x2201)? else { return Ok(None) };
    let r = call(t, i, 2, &[0])?;
    Ok(Some(u16::from_be_bytes([r[1], r[2]])))
}

/// 1 = o mouse usa a própria memória; 2 = o computador controla.
pub fn onboard_mode<T: Transport>(t: &mut T) -> io::Result<Option<u8>> {
    let Some(i) = feature_index(t, 0x8100)? else { return Ok(None) };
    Ok(Some(call(t, i, 2, &[])?[0]))
}

/// Perfil ativo na memória do mouse: setor e a função de cada um dos 16 botões possíveis.
pub fn active_bindings<T: Transport>(t: &mut T) -> io::Result<(u16, Vec<[u8; 4]>)> {
    let i = feature_index(t, 0x8100)?
        .ok_or_else(|| Error::new(ErrorKind::Unsupported, "o mouse não tem perfis na memória"))?;
    let r = call(t, i, 4, &[])?;
    let sector = u16::from_be_bytes([r[0], r[1]]);
    let mut out = Vec::new();
    // Os botões ocupam os bytes 32 a 95 do perfil, 4 por botão.
    for offset in (32u16..96).step_by(16) {
        let (s, o) = (sector.to_be_bytes(), offset.to_be_bytes());
        let r = call(t, i, 5, &[s[0], s[1], o[0], o[1]])?;
        if r.len() < 16 {
            return Err(Error::new(ErrorKind::InvalidData, "leitura curta da memória do mouse"));
        }
        out.extend(r[..16].chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]));
    }
    Ok((sector, out))
}

pub fn binding_name(b: [u8; 4]) -> String {
    match b {
        [0x80, 0x01, hi, lo] => match u16::from_be_bytes([hi, lo]) {
            0x01 => "clique esquerdo".into(),
            0x02 => "clique direito".into(),
            0x04 => "clique do meio".into(),
            0x08 => "voltar (BTN_SIDE)".into(),
            0x10 => "avançar (BTN_EXTRA)".into(),
            m => format!("botões {m:#06x}"),
        },
        [0x80, 0x02, m, k] => format!("tecla {k:#04x} com modificadores {m:#04x}"),
        [0x80, 0x03, hi, lo] => format!("mídia {:#06x}", u16::from_be_bytes([hi, lo])),
        [0x90, f, ..] => match f {
            0x01 => "inclinar para a esquerda",
            0x02 => "inclinar para a direita",
            0x03 => "aumentar DPI",
            0x04 => "diminuir DPI",
            0x05 => "alternar DPI",
            0x06 => "DPI padrão",
            0x07 => "DPI temporário",
            0x08 => "próximo perfil",
            0x09 => "perfil anterior",
            0x0a => "alternar perfil",
            0x0b => "G-Shift",
            _ => "função especial",
        }
        .into(),
        [0x00, ..] => "macro na memória do mouse".into(),
        [0xff, ..] => "desligado".into(),
        _ => "desconhecido".into(),
    }
}

pub fn feature_name(id: u16) -> &'static str {
    match id {
        0x0001 => "lista de recursos",
        0x0003 => "versão do firmware",
        0x0005 => "nome do dispositivo",
        0x1b04 => "botões remapeáveis",
        0x2201 | 0x2202 => "DPI",
        0x8060 | 0x8061 => "taxa de atualização",
        0x8070 | 0x8071 => "luzes",
        0x8100 => "perfis na memória",
        0x8110 => "leitura direta dos botões",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    #[derive(Default)]
    struct Fake { queue: VecDeque<Vec<u8>> }
    impl Transport for Fake {
        fn send(&mut self, q: &[u8; 20]) -> io::Result<()> {
            // Uma notificação alheia sempre chega antes.
            self.queue.push_back(vec![0x11, 0xff, 0x09, 0x00, 0, 0, 0]);
            let mut r = q.to_vec();
            match (q[2], q[3] >> 4) {
                (0, 0) => r[4] = match u16::from_be_bytes([q[4], q[5]]) { 0x0001 => 1, 0x2201 => 2, 0x8100 => 3, _ => 0 },
                (1, 0) => r[4] = 3,
                (1, 1) => r[4..6].copy_from_slice(&[0x0001u16, 0x2201, 0x8100][q[4] as usize - 1].to_be_bytes()),
                (2, 2) => r[4..7].copy_from_slice(&[0, 0x06, 0x40]),
                (3, 4) => r[4..6].copy_from_slice(&[0x00, 0x02]),
                // Cada botão responde com o próprio deslocamento, para conferir a ordem.
                (3, 5) => {
                    assert_eq!(q[4..6], [0x00, 0x02]);
                    (0..16).for_each(|n| r[4 + n] = q[7] + n as u8);
                }
                _ => r = vec![0x11, 0xff, 0xff, q[2], q[3], 0x05, 0],
            }
            self.queue.push_back(r);
            Ok(())
        }
        fn recv(&mut self) -> io::Result<Vec<u8>> {
            self.queue.pop_front().ok_or_else(|| ErrorKind::TimedOut.into())
        }
    }
    #[test]
    fn reads_features_and_dpi() {
        let mut f = Fake::default();
        assert_eq!(features(&mut f).unwrap(), [0x0001, 0x2201, 0x8100]);
        assert_eq!(dpi(&mut f).unwrap(), Some(1600));
        assert_eq!(feature_index(&mut f, 0x8070).unwrap(), None);
    }
    #[test]
    fn reads_bindings_in_order() {
        let (sector, b) = active_bindings(&mut Fake::default()).unwrap();
        assert_eq!((sector, b.len()), (2, 16));
        assert_eq!((b[0], b[15]), ([32, 33, 34, 35], [92, 93, 94, 95]));
        assert_eq!(binding_name([0x80, 0x01, 0x00, 0x08]), "voltar (BTN_SIDE)");
    }
    #[test]
    fn reports_device_errors() {
        assert!(onboard_mode(&mut Fake::default()).unwrap_err().to_string().contains("0x05"));
    }
}
