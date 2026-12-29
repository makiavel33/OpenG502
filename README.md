# OpenG502

Macros, perfis, DPI e luzes para o Logitech G502 HERO no Linux, com uma janela própria. Uma alternativa ao G HUB que funciona sem conta e sem nuvem.

O programa instalado se chama `macro-mouse`.

![Janela do macro-mouse](assets/janela.png)

- **Os 11 botões**: tecla ou atalho, macro, DPI, próximo perfil ou desligado. O clique esquerdo é fixo.
- **Macros**: grave digitando, edite cada passo e cada espera, e escolha entre rodar uma vez, repetir enquanto segura ou ligar e desligar.
- **Perfis por programa**: o perfil entra sozinho quando o jogo ou programa abre.
- **Luzes**: logo e indicadores de DPI, por perfil.
- Nada é gravado na memória do mouse. Com o motor desligado, ele volta a funcionar como antes.

## Instalar

```sh
git clone https://github.com/makiavel33/OpenG502.git && cd OpenG502 && ./instalar.sh
```

O instalador compila o programa (precisa de Rust e WebKitGTK 4.1, e ele diz o comando se faltar), instala em `~/.local/bin` e liga o motor em todo login. Só pede sudo se faltar a biblioteca da janela ou a permissão para o mouse, e mostra o comando antes. Rode de novo para atualizar. `./instalar.sh --remover` desinstala.

## O que já foi testado

| | Arch com Hyprland | Pop!_OS |
|---|---|---|
| Botões, macros e DPI | testado no mouse | falta testar |
| Janela e perfil por programa | testado no mouse | falta testar |
| Luzes | comandos aceitos, falta conferir no olho | falta testar |

A troca de perfil por programa reconhece janelas no Hyprland e em qualquer ambiente X11. Em outros ambientes Wayland, como o COSMIC e o GNOME, só as janelas do XWayland são vistas, o que inclui a maioria dos jogos.

## Como funciona

O motor (`macro-mouse servico`) conversa com o mouse por HID++ e envia as teclas por um teclado e mouse virtuais do Linux (`uinput`). A janela só edita `~/.config/macro-mouse/config.toml`, que também pode ser editado à mão: o motor relê o arquivo quando ele muda. Em caso de erro, continua valendo a configuração anterior.

| Comando | Para que serve |
|---|---|
| `macro-mouse config` | confere o arquivo de configuração |
| `macro-mouse info` | mostra o que foi detectado e as permissões |
| `macro-mouse direto` | mostra cada botão apertado (desligue o motor antes) |
| `journalctl --user -u macro-mouse -e` | mensagens do motor |

Alguns jogos online proíbem macros. Confira as regras do jogo antes de usar.

Testes: `cargo test --workspace`.

Projeto independente, sem ligação com a Logitech. Logitech, G HUB e G502 são marcas da Logitech.
