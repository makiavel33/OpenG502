//! Janela do macro-mouse: edita a configuração e liga ou desliga o serviço.
use macro_mouse::{config, service, status};
use serde::Deserialize;
use serde_json::{json, Value};
use std::fs;
use std::io;
use std::path::Path;
use std::process::Command;
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::platform::unix::WindowExtUnix;
use tao::window::WindowBuilder;
use wry::{WebViewBuilder, WebViewBuilderExtUnix};

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "lowercase")]
enum Request {
    Carregar,
    Salvar { config: config::RawConfig },
    Estado,
    Ligar,
    Desligar,
}

fn main() {
    // Em placas NVIDIA o WebKitGTK pode abrir uma janela em branco com este recurso.
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() && Path::new("/proc/driver/nvidia").exists() {
        // SAFETY: nenhuma outra linha de execução existe ainda.
        unsafe { std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1") };
    }
    if let Err(e) = run() {
        eprintln!("Não consegui abrir a janela: {e}");
        std::process::exit(1);
    }
}

fn page() -> String {
    include_str!("../ui/index.html")
        .replace("/*CSS_MOUSE*/", include_str!("../ui/mouse.css"))
        .replace("/*CSS_APP*/", include_str!("../ui/app.css"))
        .replace("<!--TOPO-->", include_str!("../ui/topo.svg"))
        .replace("<!--LADO-->", include_str!("../ui/lado.svg"))
        .replace("/*JS*/", include_str!("../ui/app.js"))
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let event_loop = EventLoopBuilder::<String>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_title("macro-mouse")
        .with_inner_size(LogicalSize::new(1240.0, 800.0))
        .with_min_inner_size(LogicalSize::new(420.0, 360.0))
        .build(&event_loop)?;
    let proxy = event_loop.create_proxy();
    let webview = WebViewBuilder::new()
        .with_html(page())
        .with_ipc_handler(move |r| {
            let proxy = proxy.clone();
            let body = r.into_body();
            // Fora da linha da interface: ligar o serviço pode levar alguns segundos.
            std::thread::spawn(move || {
                let _ = proxy.send_event(answer(&body).to_string());
            });
        })
        .with_navigation_handler(|url| url.starts_with("about:") || url.starts_with("data:"))
        .build_gtk(window.default_vbox().ok_or("janela sem área de conteúdo")?)?;
    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(json) => {
                // JSON é um literal JavaScript válido.
                let _ = webview.evaluate_script(&format!("window.fromApp({json})"));
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *flow = ControlFlow::Exit,
            _ => {}
        }
    });
}

fn answer(body: &str) -> Value {
    match serde_json::from_str(body) {
        Ok(Request::Carregar) => match load() {
            Ok(c) => json!({ "config": c }),
            Err(e) => json!({ "erro": e }),
        },
        Ok(Request::Salvar { config }) => match save(&config) {
            Ok(()) => json!({ "salvo": true }),
            Err(e) => json!({ "salvo": false, "erro": e }),
        },
        Ok(Request::Estado) => state(),
        Ok(Request::Ligar) => after(systemctl("start")),
        Ok(Request::Desligar) => after(systemctl("stop")),
        Err(e) => json!({ "salvo": false, "erro": format!("configuração inválida: {e}") }),
    }
}

fn state() -> Value {
    match status::read() {
        Some(s) => {
            let mut v = json!(s);
            v["ligado"] = json!(true);
            json!({ "estado": v })
        }
        None => json!({ "estado": { "ligado": false } }),
    }
}

fn after(r: Result<(), String>) -> Value {
    let mut v = state();
    if let Err(e) = r {
        v["erro"] = json!(e);
    }
    v
}

fn systemctl(verb: &str) -> Result<(), String> {
    let out = Command::new("systemctl")
        .args(["--user", verb, "macro-mouse.service"])
        .output()
        .map_err(|e| format!("systemctl: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    Err(format!("Não consegui mudar o motor. {}", String::from_utf8_lossy(&out.stderr).trim()))
}

fn load() -> Result<config::RawConfig, String> {
    let path = service::config_path().map_err(|e| e.to_string())?;
    // Cria o arquivo padrão na primeira vez e confere o conteúdo.
    service::load_config(&path).map_err(|e| e.to_string())?;
    config::read_raw(&fs::read_to_string(&path).map_err(|e| e.to_string())?)
}

fn save(raw: &config::RawConfig) -> Result<(), String> {
    let text = config::write_raw(raw)?;
    let path = service::config_path().map_err(|e| e.to_string())?;
    write_file(&path, &text).map_err(|e| format!("{}: {e}", path.display()))
}

fn write_file(path: &Path, text: &str) -> io::Result<()> {
    // Quem guarda a configuração num repositório usa um link; grava no arquivo de verdade.
    let path = &fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if let Ok(old) = fs::read_to_string(path) {
        if old == text {
            return Ok(());
        }
        if config::is_handwritten(&old) {
            fs::write(path.with_file_name("config-escrita-a-mao.toml"), old)?;
        }
    }
    let new = path.with_file_name("config.toml.novo");
    fs::write(&new, text)?;
    fs::rename(new, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Toda tecla que a janela grava precisa existir no motor.
    #[test]
    fn recorded_keys_are_known_to_the_engine() {
        let js = include_str!("../ui/app.js");
        let table = js.split("const KEYS = {").nth(1).unwrap().split("};").next().unwrap();
        let mut names: Vec<String> = table
            .split(',')
            .filter_map(|p| p.trim().split_once(':').map(|(_, v)| v.trim_matches('"').to_string()))
            .collect();
        assert!(names.len() > 50);
        names.extend(('A'..='Z').map(String::from));
        names.extend((0..10).flat_map(|n| [n.to_string(), format!("KP{n}")]));
        names.extend((1..=24).map(|n| format!("F{n}")));
        names.extend(["BTN_LEFT", "BTN_RIGHT", "BTN_MIDDLE"].map(String::from));
        for n in names {
            let text = format!("[[perfil]]\nnome='a'\ndpi=[800]\ndpi_inicial=800\n[perfil.botoes]\nG4={{tecla='{n}'}}");
            config::parse(&text).unwrap();
        }
    }
    #[test]
    fn invalid_request_is_reported() {
        assert_eq!(answer(r#"{"cmd":"salvar","config":{"perfil":[]}}"#)["salvo"], false);
    }
}
