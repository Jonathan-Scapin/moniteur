# Moniteur

[![Codé avec Claude Code](https://img.shields.io/badge/cod%C3%A9%20avec-Claude%20Code-D97757?logo=claude&logoColor=white)](https://claude.com/claude-code)

Tableau de bord matériel pour un second écran, sous Linux : utilisation et températures de tous les composants d'un coup d'œil. Écrit en Rust avec [egui](https://github.com/emilk/egui).

![Design détaillé](docs/captures/detaille.png)

## Fonctions

- **CPU** : charge globale et par cœur, température, fréquence, courbes sur 2 minutes
- **GPU** (AMD) : charge, températures (dont point chaud et mémoire vidéo), consommation, ventilateur, VRAM
- **Mémoire** : RAM et swap
- **Disque, réseau, carte mère** : espace disque, débits, températures du SSD, des puces réseau et de la carte mère
- **Min/max** de chaque sonde depuis le lancement
- **Alerte** visuelle clignotante au-delà du seuil rouge (quand la fenêtre est visible)
- **Sondes masquables** au clic droit
- **Icône dans la barre du haut** : mode, design, plein écran, réinitialisations, quitter
- Plein écran, mode et design mémorisés

## Modes et designs

Le mode **simple** (par défaut) montre le design détaillé, sans boutons. Le mode **avancé** ajoute une barre de boutons et le choix du design.

| Jauges | Compact |
|---|---|
| ![Jauges](docs/captures/jauges.png) | ![Compact](docs/captures/compact.png) |

## Installation

Il faut une version récente de [Rust](https://rustup.rs) (testé avec 1.95).

```bash
./install.sh
```

Le script compile, copie le programme dans `~/.local/bin`, installe l'icône et crée l'entrée du menu d'applications.

Pour désinstaller :

```bash
rm ~/.local/bin/moniteur ~/.local/share/applications/moniteur.desktop ~/.local/share/icons/hicolor/256x256/apps/moniteur.png
```

Sous GNOME, l'icône de la barre du haut demande l'extension [AppIndicator](https://extensions.gnome.org/extension/615/appindicator-support/).

## Commandes

| Action | Effet |
|---|---|
| Clic droit sur une sonde | Masquer ou réafficher |
| `M` | Montrer les sondes masquées |
| `R` | Remettre les min/max à zéro |
| `A` | Mode simple / avancé |
| `D` | Design suivant (mode avancé) |
| `F11` / `Échap` | Plein écran / en sortir |

Les réglages sont dans `~/.config/moniteur/config`.

## Performances

Mesures sur un i5-12400F avec une RX 6700 XT, Fedora 44, fenêtre affichée sur un écran virtuel (`mutter --headless`), design détaillé.

| Mesure | Première version | Actuelle |
|---|---|---|
| Processeur (% d'un cœur) | 0,35 à 0,46 | 0,10 |
| Mémoire vidéo | 218 Mio | 29 Mio |
| Mémoire résidente (RSS) | 95 à 98 Mio | 87 Mio |
| Taille du programme | 26 à 31 Mio | 9 Mio |

La mémoire résidente vient surtout des bibliothèques graphiques partagées (part proportionnelle : environ 39 Mio). Quand la fenêtre est entièrement cachée, elle n'est plus redessinée et les capteurs ne sont plus lus : les courbes et les min/max ne couvrent pas cette période, et aucune alerte n'est donnée.

Ce qui limite la consommation :

- une lecture toutes les 2 secondes, et un affichage redessiné seulement à ce moment (ou quand on interagit) ;
- les capteurs lents (carte mère, SSD, réseau, espace disque) relus toutes les 6 secondes ;
- le moteur OpenGL (`glow`) plutôt que `wgpu` ;
- une compilation avec optimisation à l'édition de liens.

Pour mesurer le coût d'une lecture des capteurs :

```bash
cargo test --release perf -- --ignored --nocapture
```

## Code

| Fichier | Rôle |
|---|---|
| `src/sensors.rs` | Lecture de `/proc` et `/sys`, sondes, min/max |
| `src/views.rs` | Les trois designs et les alertes |
| `src/draw.rs` | Couleurs, cartes, barres, courbes |
| `src/main.rs` | Fenêtre, clavier, barre de boutons |
| `src/tray.rs` | Icône et menu de la barre du haut |
| `src/config.rs` | Réglages mémorisés |

```bash
cargo test
```

## Limites

- Linux uniquement.
- GPU : seuls les AMD sont lus (pilote `amdgpu`, le premier trouvé).
- Les sondes de carte mère (`gigabyte_wmi`) et des puces réseau (`r8169`, `mt7921`) correspondent à la machine de développement ; ailleurs, les lignes absentes ne s'affichent simplement pas.
- La consommation du processeur n'est pas affichée : Linux exige les droits administrateur pour la lire.
- Sous Wayland, l'app ne peut pas choisir sur quel écran s'ouvrir.

## Crédits

Les idées, les choix et les essais sur la machine sont de Jonathan Scapin. Le code et la documentation ont été écrits en grande partie par [Claude](https://claude.com/claude-code), l'IA d'Anthropic. L'icône et le fond ont été générés avec Gemini.

## Licence

[MIT](LICENSE) : reprenez, modifiez et redistribuez le code librement, en gardant la mention de copyright.
