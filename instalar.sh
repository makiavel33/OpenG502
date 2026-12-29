#!/usr/bin/env bash
# Instala o macro-mouse para o usuário atual. Só usa sudo para o que faltar, e pergunta antes.
#   ./instalar.sh             instala ou atualiza
#   ./instalar.sh --remover   desinstala (a configuração fica guardada)
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"

BIN="$HOME/.local/bin"
DADOS="${XDG_DATA_HOME:-$HOME/.local/share}"
UNIDADES="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
REGRA=/etc/udev/rules.d/70-macro-mouse.rules
MODULO=/etc/modules-load.d/macro-mouse.conf

if [ "$(id -u)" = 0 ]; then
    echo "Rode sem sudo: o programa é instalado só para o seu usuário." >&2
    exit 1
fi

if [ "${1:-}" = --remover ]; then
    systemctl --user disable --now macro-mouse.service 2>/dev/null || true
    rm -f "$BIN/macro-mouse" "$BIN/macro-mouse-janela" "$UNIDADES/macro-mouse.service" \
        "$DADOS/applications/macro-mouse.desktop" "$DADOS/icons/hicolor/scalable/apps/macro-mouse.svg"
    systemctl --user daemon-reload || true
    echo "macro-mouse removido. A configuração continua em ~/.config/macro-mouse."
    for f in "$REGRA" "$MODULO"; do
        [ ! -e "$f" ] || echo "Para apagar também a permissão do sistema: sudo rm $f"
    done
    exit 0
fi

# Devolve 0 se o comando com sudo rodou. Sem terminal, só mostra o comando.
com_sudo() {
    local motivo=$1 resposta
    shift
    echo
    echo "$motivo"
    echo "  sudo $*"
    if [ ! -t 0 ]; then
        echo "  (não executado: rode esse comando num terminal)"
        return 1
    fi
    read -r -p "Posso rodar agora? [S/n] " resposta
    case "$resposta" in
        [nN]*) return 1 ;;
        *) sudo "$@" ;;
    esac
}

arch=no
if command -v pacman >/dev/null; then arch=yes; fi

# As saídas vão para uma variável porque "comando | grep -q" pode falhar à toa com pipefail.
roda() {
    local saida
    [ -x "$1" ] && saida=$(ldd "$1" 2>&1) && [[ $saida != *"not found"* ]]
}
tem_webkit() {
    local saida
    saida=$(PATH="$PATH:/usr/sbin:/sbin" ldconfig -p 2>/dev/null) || true
    [[ $saida == *libwebkit2gtk-4.1.so.0* ]]
}

# 1. Biblioteca da janela.
if ! tem_webkit; then
    if [ $arch = yes ]; then
        com_sudo "Falta a biblioteca que desenha a janela." pacman -S --needed webkit2gtk-4.1 || true
    else
        com_sudo "Falta a biblioteca que desenha a janela." apt-get install -y libwebkit2gtk-4.1-0 || true
    fi
fi

# 2. Programas: usa os prontos de bin/ se funcionarem neste sistema; senão, compila.
origem=bin
if ! roda bin/macro-mouse || { tem_webkit && ! roda bin/macro-mouse-janela; }; then
    if ! command -v cargo >/dev/null; then
        echo "Não há programa pronto para este sistema e falta o Rust para compilar." >&2
        if [ $arch = yes ]; then
            echo "Rode: sudo pacman -S --needed rust base-devel webkit2gtk-4.1 && ./instalar.sh" >&2
        else
            echo "Rode: sudo apt install -y build-essential libwebkit2gtk-4.1-dev && curl --proto '=https' -sSf https://sh.rustup.rs | sh -s -- -y && . ~/.cargo/env && ./instalar.sh" >&2
        fi
        exit 1
    fi
    echo "Compilando para este sistema. Leva alguns minutos."
    cargo build --release --locked --workspace
    origem="${CARGO_TARGET_DIR:-target}/release"
fi

# 3. Arquivos do usuário.
install -Dm755 "$origem/macro-mouse" "$BIN/macro-mouse"
install -Dm755 "$origem/macro-mouse-janela" "$BIN/macro-mouse-janela"
install -Dm644 instalar/macro-mouse.service "$UNIDADES/macro-mouse.service"
install -Dm644 assets/macro-mouse.svg "$DADOS/icons/hicolor/scalable/apps/macro-mouse.svg"
mkdir -p "$DADOS/applications"
sed "s|@BIN@|$BIN|" instalar/macro-mouse.desktop >"$DADOS/applications/macro-mouse.desktop"
update-desktop-database -q "$DADOS/applications" 2>/dev/null || true

# 4. Permissões, só se o usuário ainda não tiver acesso.
acesso() {
    local d u
    [ -w /dev/uinput ] || return 1
    for d in /sys/class/hidraw/hidraw*; do
        u=$(cat "$d/device/uevent" 2>/dev/null || true)
        case "$u" in *0000046D:0000C08B*) [ -w "/dev/${d##*/}" ] || return 1 ;; esac
    done
    for d in /dev/input/by-id/usb-Logitech_G502_HERO*event*; do
        [ ! -e "$d" ] || [ -r "$d" ] || return 1
    done
}
if ! acesso; then
    com_sudo "Falta permissão para usar o mouse. Vou instalar uma regra do sistema." \
        sh "$PWD/instalar/permissoes.sh" || true
fi

# 5. Liga agora e em todo login.
systemctl --user daemon-reload
systemctl --user enable macro-mouse.service
systemctl --user restart macro-mouse.service
sleep 2

echo
if systemctl --user is-active --quiet macro-mouse.service; then
    echo "Pronto. Procure por macro-mouse no menu de programas."
else
    echo "Instalei, mas o motor não ficou ligado. As últimas mensagens dele:"
    journalctl --user -u macro-mouse.service -n 15 --no-pager || true
    exit 1
fi
acesso || echo "Ainda falta permissão para o mouse: veja o comando com sudo mostrado acima."
tem_webkit || echo "A janela só abre depois de instalar a biblioteca mostrada acima. As macros já funcionam."
