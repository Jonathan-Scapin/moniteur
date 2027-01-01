//! Icône dans la barre du haut (protocole StatusNotifierItem).
//! Sous GNOME, elle demande l'extension « AppIndicator ».

use std::sync::mpsc::Sender;

use eframe::egui;
use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::{CheckmarkItem, RadioGroup, RadioItem, StandardItem};

use crate::config::{Config, Design};

pub enum Command {
    Fullscreen,
    Advanced(bool),
    Design(Design),
    RestoreAll,
    ResetRanges,
    Quit,
}

pub struct Tray {
    pub advanced: bool,
    pub design: Design,
    pub fullscreen: bool,
    pub hidden: usize,
    tx: Sender<Command>,
    ctx: egui::Context,
}

impl Tray {
    fn send(&self, command: Command) {
        if self.tx.send(command).is_ok() {
            self.ctx.request_repaint();
        }
    }

    /// Lance l'icône. Renvoie `None` si le bureau n'en propose pas.
    pub fn start(config: &Config, tx: Sender<Command>, ctx: egui::Context) -> Option<Handle<Self>> {
        let tray = Self {
            advanced: config.advanced,
            design: config.design,
            fullscreen: false,
            hidden: config.hidden.len(),
            tx,
            ctx,
        };
        tray.spawn()
            .inspect_err(|e| eprintln!("Pas d'icône dans la barre du haut : {e}"))
            .ok()
    }
}

/// L'icône intégrée au programme, au format attendu (ARGB).
fn icon() -> Option<ksni::Icon> {
    let image = image::load_from_memory(include_bytes!("../assets/icone.png")).ok()?;
    let small = image.resize(64, 64, image::imageops::FilterType::Lanczos3);
    let rgba = small.to_rgba8();
    Some(ksni::Icon {
        width: rgba.width() as i32,
        height: rgba.height() as i32,
        data: rgba
            .pixels()
            .flat_map(|p| [p[3], p[0], p[1], p[2]])
            .collect(),
    })
}

impl ksni::Tray for Tray {
    fn id(&self) -> String {
        "moniteur".into()
    }

    fn title(&self) -> String {
        "Moniteur".into()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        icon().into_iter().collect()
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        let action = |label: String, enabled: bool, command: fn() -> Command| {
            StandardItem {
                label,
                enabled,
                activate: Box::new(move |t: &mut Self, _| t.send(command())),
                ..Default::default()
            }
            .into()
        };
        let mut items = vec![
            CheckmarkItem {
                label: "Plein écran".into(),
                checked: self.fullscreen,
                activate: Box::new(|t: &mut Self, _| t.send(Command::Fullscreen)),
                ..Default::default()
            }
            .into(),
            ksni::MenuItem::Separator,
            RadioGroup {
                selected: usize::from(self.advanced),
                select: Box::new(|t: &mut Self, i, _| t.send(Command::Advanced(i == 1))),
                options: ["Mode simple", "Mode avancé"]
                    .into_iter()
                    .map(|label| RadioItem {
                        label: label.into(),
                        ..Default::default()
                    })
                    .collect(),
            }
            .into(),
            ksni::MenuItem::Separator,
        ];
        // La liste garde toujours la même forme : ajouter ou retirer des entrées
        // brouille l'ordre des séparateurs sous GNOME. En mode simple, les
        // designs sont seulement cachés.
        items.push(
            RadioGroup {
                selected: Design::ALL
                    .iter()
                    .position(|d| *d == self.design)
                    .unwrap_or(0),
                select: Box::new(|t: &mut Self, i, _| {
                    if let Some(d) = Design::ALL.get(i) {
                        t.send(Command::Design(*d));
                    }
                }),
                options: Design::ALL
                    .iter()
                    .map(|d| RadioItem {
                        label: d.label().into(),
                        visible: self.advanced,
                        ..Default::default()
                    })
                    .collect(),
            }
            .into(),
        );
        items.push(ksni::MenuItem::Separator);
        items.extend([
            action(
                format!("Réafficher les sondes masquées ({})", self.hidden),
                self.hidden > 0,
                || Command::RestoreAll,
            ),
            action("Remettre les min/max à zéro".into(), true, || {
                Command::ResetRanges
            }),
            ksni::MenuItem::Separator,
            action("Quitter".into(), true, || Command::Quit),
        ]);
        items
    }
}
