//! Mostra a classe da janela ativa a cada troca, para conferir a detecção num sistema novo.
use std::io::{BufRead, BufReader};
fn main() -> std::io::Result<()> {
    let s = macro_mouse::focus::watch()?;
    s.set_nonblocking(false)?;
    for line in BufReader::new(s).lines() {
        println!("{}", line?);
    }
    Ok(())
}
