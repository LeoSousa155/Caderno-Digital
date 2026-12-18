#!/bin/bash
# Easy uninstall helper installed as /Applications/Desinstalar Caderno Digital.command.
set -e

APP="/Applications/Caderno Digital.app"
CONFIG_DIR="$HOME/.config/CadernoDigital"
DATA_DIR="$HOME/.local/share/CadernoDigital"

choice="$(osascript -e 'display dialog "Remover o Caderno Digital e também os cadernos e configurações guardados?" buttons {"Cancelar", "Manter dados", "Remover tudo"} default button "Remover tudo"' 2>/dev/null || true)"

case "$choice" in
    *"Cancelar"*|"")
        exit 0
        ;;
    *"Remover tudo"*)
        rm -rf "$APP" "$CONFIG_DIR" "$DATA_DIR"
        ;;
    *"Manter dados"*)
        rm -rf "$APP"
        ;;
esac

pkgutil --forget com.cadernodigital.app >/dev/null 2>&1 || true
rm -f "$0" 2>/dev/null || true

osascript -e 'display dialog "Caderno Digital foi desinstalado." buttons {"OK"} default button 1' >/dev/null 2>&1 || true
