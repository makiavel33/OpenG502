//! O que o serviço conta para a janela, e a garantia de que só há um serviço.
use serde::{Deserialize, Serialize};
use std::fs::{self, File, TryLockError};
use std::io::{self, Error, ErrorKind};
use std::path::PathBuf;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Status {
    pub conectado: bool,
    pub perfil: String,
    pub dpi: u16,
    /// Programas que estiveram em primeiro plano, do mais recente ao mais antigo.
    pub programas: Vec<String>,
    /// Último problema que não impediu o serviço de continuar.
    pub aviso: Option<String>,
}

fn dir() -> io::Result<PathBuf> {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .ok_or_else(|| Error::new(ErrorKind::NotFound, "XDG_RUNTIME_DIR não está definido"))?;
    let dir = PathBuf::from(base).join("macro-mouse");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Quem mantém o arquivo devolvido é o único serviço em execução.
pub fn lock() -> io::Result<File> {
    let f = File::options().create(true).truncate(false).write(true).open(dir()?.join("servico.lock"))?;
    match f.try_lock() {
        Ok(()) => Ok(f),
        Err(TryLockError::WouldBlock) => {
            Err(Error::new(ErrorKind::AddrInUse, "o serviço já está ligado em outro lugar"))
        }
        Err(TryLockError::Error(e)) => Err(e),
    }
}

impl Status {
    pub fn write(&self) -> io::Result<()> {
        let dir = dir()?;
        let new = dir.join("estado.novo");
        fs::write(&new, serde_json::to_vec(self)?)?;
        fs::rename(new, dir.join("estado.json"))
    }
}

/// `None` se o serviço estiver desligado.
pub fn read() -> Option<Status> {
    match lock() {
        Err(e) if e.kind() == ErrorKind::AddrInUse => {}
        _ => return None,
    }
    let text = fs::read(dir().ok()?.join("estado.json")).ok()?;
    serde_json::from_slice(&text).ok()
}
