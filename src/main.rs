mod config;
mod draw;
mod sensors;
mod tray;
mod views;

use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Key, Layout, Rect, Sense, Ui, UiBuilder, ViewportCommand, pos2, vec2,
};

use config::{Config, Design};
use sensors::{Monitor, Ranges};
use tray::{Command, Tray};

// Deux secondes : assez pour surveiller, et deux fois moins de travail qu'à une.
const PERIOD: Duration = Duration::from_secs(2);
const BAR: f32 = 34.0;

struct App {
    monitor: Monitor,
    next: Instant,
    config: Config,
    ranges: Ranges,
    /// Touche M : montre aussi les sondes masquées, pour les réafficher.
    show_hidden: bool,
    /// Dernier état plein écran vu, pour n'enregistrer que les changements.
    seen_fullscreen: Option<bool>,
    commands: Receiver<Command>,
    background: Option<egui::TextureHandle>,
    tray: Option<ksni::blocking::Handle<Tray>>,
}

impl App {
    /// Recopie l'état dans le menu de l'icône.
    fn sync_tray(&self) {
        let Some(tray) = &self.tray else { return };
        let (advanced, design) = (self.config.advanced, self.config.design);
        let hidden = self.config.hidden.len();
        let fullscreen = self.seen_fullscreen.unwrap_or(false);
        tray.update(move |t| {
            t.advanced = advanced;
            t.design = design;
            t.hidden = hidden;
            t.fullscreen = fullscreen;
        });
    }

    /// Enregistre les réglages et met le menu à jour.
    fn changed(&self) {
        self.config.save();
        self.sync_tray();
    }

    fn run(&mut self, ctx: &egui::Context, command: Command) {
        match command {
            Command::Fullscreen => {
                let full = self.seen_fullscreen.unwrap_or(false);
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!full));
            }
            Command::Advanced(on) => {
                self.config.advanced = on;
                self.changed();
            }
            Command::Design(d) => {
                self.config.design = d;
                self.changed();
            }
            Command::RestoreAll => {
                self.config.hidden.clear();
                self.changed();
            }
            Command::ResetRanges => {
                self.ranges.clear();
                self.ranges.record(&self.monitor.now.probes());
            }
            Command::Quit => ctx.send_viewport_cmd(ViewportCommand::Close),
        }
        ctx.request_repaint();
    }

    /// Barre de boutons au bas de la fenêtre.
    fn toolbar(&mut self, ui: &mut Ui, rect: Rect) {
        let mut command = None;
        let layout = Layout::left_to_right(Align::Center);
        ui.scope_builder(UiBuilder::new().max_rect(rect).layout(layout), |ui| {
            for d in Design::ALL {
                if ui
                    .selectable_label(self.config.design == d, d.label())
                    .clicked()
                {
                    command = Some(Command::Design(d));
                }
            }
            ui.separator();
            let hidden = self.config.hidden.len();
            if hidden > 0 && ui.button(format!("Réafficher ({hidden})")).clicked() {
                command = Some(Command::RestoreAll);
            }
            if ui.button("Min/max à zéro").clicked() {
                command = Some(Command::ResetRanges);
            }
            if ui.button("Plein écran (F11)").clicked() {
                command = Some(Command::Fullscreen);
            }
            if ui.button("Mode simple").clicked() {
                command = Some(Command::Advanced(false));
            }
            ui.weak("Clic droit : masquer");
        });
        if let Some(command) = command {
            self.run(ui.ctx(), command);
        }
    }
}

impl eframe::App for App {
    /// Appelé même quand la fenêtre est cachée : le menu reste utilisable.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(command) = self.commands.try_recv() {
            self.run(ctx, command);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        if Instant::now() >= self.next {
            self.monitor.refresh();
            self.ranges.record(&self.monitor.now.probes());
            self.next = Instant::now() + PERIOD;
        }

        let fullscreen = ui.input(|i| i.viewport().fullscreen);
        let full = fullscreen.unwrap_or(false);
        // On n'enregistre que les changements : l'état peut être inconnu ou
        // encore ancien pendant les premières images.
        if let Some(now) = fullscreen {
            let before = self.seen_fullscreen.replace(now);
            if before.is_some_and(|b| b != now) {
                self.config.fullscreen = now;
                self.changed();
            } else if before.is_none() {
                self.sync_tray();
            }
        }
        let (toggle, leave, hidden, reset, design, mode) = ui.input(|i| {
            (
                i.key_pressed(Key::F11),
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::M),
                i.key_pressed(Key::R),
                i.key_pressed(Key::D),
                i.key_pressed(Key::A),
            )
        });
        if toggle || (leave && full) {
            self.run(ui.ctx(), Command::Fullscreen);
        }
        if hidden {
            self.show_hidden = !self.show_hidden;
        }
        if reset {
            self.run(ui.ctx(), Command::ResetRanges);
        }
        if mode {
            self.run(ui.ctx(), Command::Advanced(!self.config.advanced));
        }
        if design && self.config.advanced {
            self.run(ui.ctx(), Command::Design(self.config.design.next()));
        }

        let window = ui.max_rect();
        ui.painter().rect_filled(window, 0.0, draw::BG);
        if let Some(texture) = &self.background {
            draw::cover(ui, window, texture);
        }
        // En plein écran, la barre n'apparaît que si la souris est en bas.
        let near_bottom = ui.input(|i| {
            i.pointer
                .hover_pos()
                .is_some_and(|p| p.y > window.bottom() - 2.0 * BAR)
        });
        let show_bar = self.config.advanced && (!full || near_bottom);
        let mut area = window.shrink(10.0);
        if show_bar {
            area.max.y -= BAR;
        }

        let mut clicked = None;
        ui.scope_builder(UiBuilder::new().sense(Sense::hover()), |ui| {
            let state = views::State {
                monitor: &self.monitor,
                config: &self.config,
                ranges: &self.ranges,
                show_hidden: self.show_hidden,
            };
            clicked = match self.config.shown_design() {
                Design::Detail => views::detail(ui, area, &state),
                Design::Gauges => views::gauges(ui, area, &state),
                Design::Compact => views::compact(ui, area, &state),
            };
        });
        if show_bar {
            let bar = Rect::from_min_size(
                pos2(window.left() + 10.0, window.bottom() - BAR - 4.0),
                vec2(window.width() - 20.0, BAR),
            );
            self.toolbar(ui, bar);
        }
        if let Some(key) = clicked {
            if !self.config.hidden.remove(&key) {
                self.config.hidden.insert(key);
            }
            self.changed();
            ui.ctx().request_repaint();
        }

        let wait = self.next.saturating_duration_since(Instant::now());
        let overheating = self
            .monitor
            .now
            .probes()
            .iter()
            .any(|p| p.temp >= p.hot && !self.config.hidden.contains(&p.key));
        // Le bandeau d'alerte clignote : il faut redessiner plus souvent.
        ui.ctx().request_repaint_after(if overheating {
            wait.min(Duration::from_millis(500))
        } else {
            wait
        });
    }
}

/// Le fond d'écran est intégré au programme : aucun fichier à installer.
fn load_background(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let image = image::load_from_memory(include_bytes!("../assets/fond.jpg"))
        .inspect_err(|e| eprintln!("Fond d'écran illisible : {e}"))
        .ok()?
        .to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    let pixels = egui::ColorImage::from_rgba_unmultiplied(size, &image);
    Some(ctx.load_texture("fond", pixels, egui::TextureOptions::LINEAR))
}

fn main() -> eframe::Result {
    let config = Config::load();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("moniteur")
            .with_title("Moniteur")
            .with_inner_size([960.0, 1040.0])
            .with_fullscreen(config.fullscreen),
        ..Default::default()
    };
    eframe::run_native(
        "Moniteur",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_theme(egui::Theme::Dark);
            let monitor = Monitor::new();
            let mut ranges = Ranges::default();
            ranges.record(&monitor.now.probes());
            let (tx, commands) = channel();
            let tray = Tray::start(&config, tx, cc.egui_ctx.clone());
            Ok(Box::new(App {
                monitor,
                next: Instant::now() + PERIOD,
                config,
                ranges,
                show_hidden: false,
                seen_fullscreen: None,
                commands,
                tray,
                background: load_background(&cc.egui_ctx),
            }))
        }),
    )
}
