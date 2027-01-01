#!/bin/sh
# Compile Moniteur et l'installe pour l'utilisateur courant (sans droits root).
set -eu
cd "$(dirname "$0")"

bin="$HOME/.local/bin/moniteur"
icons="$HOME/.local/share/icons/hicolor"
desktop="$HOME/.local/share/applications/moniteur.desktop"

cargo build --release --locked
install -Dm755 target/release/moniteur "$bin"
install -Dm644 assets/icone.png "$icons/256x256/apps/moniteur.png"
mkdir -p "$(dirname "$desktop")"
sed "s|@BIN@|$bin|" packaging/moniteur.desktop >"$desktop"

# Un cache d'icônes périmé masquerait la nouvelle icône.
if command -v gtk-update-icon-cache >/dev/null; then
    gtk-update-icon-cache -f -t "$icons"
fi
echo "Moniteur installé : $bin"
