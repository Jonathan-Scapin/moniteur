//! Les trois designs : Détaillé, Jauges et Compact.

use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui,
    pos2, vec2,
};

use crate::config::Config;
use crate::draw::*;
use crate::sensors::{Monitor, Probe, Ranges, Snapshot};

pub struct State<'a> {
    pub monitor: &'a Monitor,
    pub config: &'a Config,
    pub ranges: &'a Ranges,
    /// Montre aussi les sondes masquées, pour les réafficher.
    pub show_hidden: bool,
}

impl State<'_> {
    fn visible(&self, key: &str) -> bool {
        !self.config.hidden.contains(key)
    }

    /// La sonde visible qui dépasse le plus son seuil rouge.
    pub fn hottest(&self, wanted: impl Fn(&str) -> bool) -> Option<Probe> {
        self.monitor
            .now
            .probes()
            .into_iter()
            .filter(|p| wanted(&p.key) && self.visible(&p.key) && p.temp >= p.hot)
            .max_by(|a, b| (a.temp - a.hot).total_cmp(&(b.temp - b.hot)))
    }

    /// Lignes de sondes d'une carte. Renvoie la clé cliquée (droit).
    fn rows(&self, c: &mut Card, wanted: impl Fn(&str) -> bool) -> Option<String> {
        let mut clicked = None;
        for p in self.monitor.now.probes() {
            let hidden = !self.visible(&p.key);
            if wanted(&p.key)
                && (!hidden || self.show_hidden)
                && c.probe(&p, self.ranges.get(&p.key), hidden)
            {
                clicked = Some(p.key);
            }
        }
        clicked
    }
}

/// Bandeau rouge clignotant au bas de `rect`.
fn banner(ui: &Ui, rect: Rect, p: &Probe, k: f32) {
    let on = ui.input(|i| i.time.fract() < 0.5);
    let width = if on { 5.0 } else { 2.0 };
    ui.painter()
        .rect_stroke(rect, 12.0, Stroke::new(width, ALERT), StrokeKind::Inside);
    let strip = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 34.0 * k), rect.max);
    ui.painter().rect_filled(strip, 12.0, ALERT);
    ui.painter().with_clip_rect(strip).text(
        strip.center(),
        Align2::CENTER_CENTER,
        format!("SURCHAUFFE · {} {:.0} °C", p.label, p.temp),
        FontId::proportional(17.0 * k),
        Color32::WHITE,
    );
}

// ---------------------------------------------------------------- Détaillé

fn is_gpu(key: &str) -> bool {
    matches!(key, "gpu" | "junction" | "vram")
}

/// Sondes affichées dans la dernière carte.
fn is_other(key: &str) -> bool {
    key != "cpu" && !is_gpu(key)
}

pub fn detail(ui: &Ui, area: Rect, st: &State) -> Option<String> {
    let gap = 10.0;
    // Écran large : 4 colonnes. Sinon (portrait ou petite fenêtre) : 2 × 2.
    let cols: usize = if area.width() > area.height() * 1.5 {
        4
    } else {
        2
    };
    let rows = 4 / cols;
    let size = vec2(
        (area.width() - gap * (cols - 1) as f32) / cols as f32,
        (area.height() - gap * (rows - 1) as f32) / rows as f32,
    );
    let k = (size.x / 420.0).min(size.y / 500.0).clamp(0.6, 2.0);
    let cell = |i: usize| {
        let (x, y) = ((i % cols) as f32, (i / cols) as f32);
        Rect::from_min_size(
            area.min + vec2(x * (size.x + gap), y * (size.y + gap)),
            size,
        )
    };
    cpu(ui, cell(0), st, k);
    let a = gpu(ui, cell(1), st, k);
    memory(ui, cell(2), st, k);
    let b = other(ui, cell(3), st, k);

    if let Some(p) = st.hottest(|key| key == "cpu") {
        banner(ui, cell(0), &p, k);
    }
    if let Some(p) = st.hottest(is_gpu) {
        banner(ui, cell(1), &p, k);
    }
    if let Some(p) = st.hottest(is_other) {
        banner(ui, cell(3), &p, k);
    }
    a.or(b)
}

fn cpu(ui: &Ui, rect: Rect, st: &State, k: f32) {
    let (m, s) = (st.monitor, &st.monitor.now);
    let mut c = Card::new(ui, rect, "CPU", &m.cpu_name, CPU, k);
    let t = s.cpu_temp;
    c.big(
        &format!("{:.0} %", s.cpu_usage),
        &opt(t, "°C"),
        t.map_or(DIM, |t| heat(t, 70.0, 85.0)),
        st.ranges.get("cpu"),
    );
    let ghz = s.cpu_ghz.map_or("—".into(), |v| format!("{v:.2} GHz"));
    c.row("Fréquence max", &ghz, TEXT);
    c.cores(&s.cores, CPU);
    c.row("Courbes : charge (bleu), température (gris)", "2 min", DIM);
    c.graph(&[(&m.cpu_temp_hist, DIM), (&m.cpu_hist, CPU)]);
}

fn gpu(ui: &Ui, rect: Rect, st: &State, k: f32) -> Option<String> {
    let (m, s) = (st.monitor, &st.monitor.now);
    let mut c = Card::new(ui, rect, "GPU", "Radeon", GPU, k);
    let t = s.gpu_edge;
    c.big(
        &opt(s.gpu_usage, "%"),
        &opt(t, "°C"),
        t.map_or(DIM, |t| heat(t, 70.0, 85.0)),
        st.ranges.get("gpu"),
    );
    let clicked = st.rows(&mut c, |key| matches!(key, "junction" | "vram"));
    c.row("Consommation", &opt(s.gpu_watts, "W"), TEXT);
    c.row("Ventilateur", &opt(s.gpu_fan, "tr/min"), TEXT);
    c.row("Fréquence", &opt(s.gpu_mhz, "MHz"), TEXT);
    if let Some((used, total)) = s.vram {
        c.bar("VRAM", used, total, GPU);
    }
    c.row("Courbes : charge (rouge), junction (gris)", "2 min", DIM);
    c.graph(&[(&m.gpu_temp_hist, DIM), (&m.gpu_hist, GPU)]);
    clicked
}

fn memory(ui: &Ui, rect: Rect, st: &State, k: f32) {
    let (m, s) = (st.monitor, &st.monitor.now);
    let mut c = Card::new(ui, rect, "Mémoire", "", RAM, k);
    c.bar("RAM", s.ram.0, s.ram.1, RAM);
    if s.swap.1 > 0 {
        c.bar("Swap", s.swap.0, s.swap.1, RAM);
    }
    c.graph(&[(&m.ram_hist, RAM)]);
}

fn other(ui: &Ui, rect: Rect, st: &State, k: f32) -> Option<String> {
    let s = &st.monitor.now;
    let mut c = Card::new(ui, rect, "Disque, réseau, carte mère", "", DISK, k);
    if let Some((used, total)) = s.disk {
        c.bar("Disque système", used, total, DISK);
    }
    c.row("Lecture", &rate(s.disk_read), TEXT);
    c.row("Écriture", &rate(s.disk_write), TEXT);
    c.row("Réception", &rate(s.net_down), TEXT);
    c.row("Envoi", &rate(s.net_up), TEXT);
    let clicked = st.rows(&mut c, is_other);
    // En mode simple il n'y a pas de barre de boutons : on rappelle les commandes.
    if !st.config.advanced {
        c.row(
            "Clic droit : masquer · M : masquées · R : min/max · F11",
            "",
            DIM,
        );
    }
    clicked
}

// ------------------------------------------------------------------ Jauges

struct Gauge {
    title: &'static str,
    value: String,
    /// Remplissage de l'arc, de 0 à 1.
    fill: f32,
    color: Color32,
    note: String,
    /// Sonde représentée, pour le masquage.
    key: Option<&'static str>,
}

fn ratio((used, total): (u64, u64)) -> f32 {
    used as f32 / total.max(1) as f32
}

fn gauge_list(s: &Snapshot, ranges: &Ranges) -> Vec<Gauge> {
    let max = |key| {
        ranges
            .get(key)
            .map_or(String::new(), |(_, m)| format!("max {m:.0} °C"))
    };
    let mut all = Vec::new();
    let mut add = |title, value: String, fill: f32, color, note: String, key| {
        all.push(Gauge {
            title,
            value,
            fill: fill.clamp(0.0, 1.0),
            color,
            note,
            key,
        });
    };
    let ghz = s.cpu_ghz.map_or(String::new(), |v| format!("{v:.2} GHz"));
    add(
        "CPU",
        format!("{:.0} %", s.cpu_usage),
        s.cpu_usage / 100.0,
        CPU,
        ghz,
        None,
    );
    if let Some(t) = s.cpu_temp {
        add(
            "Temp. CPU",
            format!("{t:.0}°"),
            t / 100.0,
            heat(t, 70.0, 85.0),
            max("cpu"),
            Some("cpu"),
        );
    }
    if let Some(u) = s.gpu_usage {
        add(
            "GPU",
            format!("{u:.0} %"),
            u / 100.0,
            GPU,
            opt(s.gpu_watts, "W"),
            None,
        );
    }
    if let Some(t) = s.gpu_edge {
        add(
            "Temp. GPU",
            format!("{t:.0}°"),
            t / 100.0,
            heat(t, 70.0, 85.0),
            opt(s.gpu_fan, "tr/min"),
            Some("gpu"),
        );
    }
    if let Some(t) = s.gpu_junction {
        add(
            "Point chaud",
            format!("{t:.0}°"),
            t / 110.0,
            heat(t, 85.0, 100.0),
            max("junction"),
            Some("junction"),
        );
    }
    let mem = |(u, t): (u64, u64)| format!("{:.1} / {:.0} Gio", gib(u), gib(t));
    add(
        "RAM",
        format!("{:.0} %", 100.0 * ratio(s.ram)),
        ratio(s.ram),
        RAM,
        mem(s.ram),
        None,
    );
    if let Some(v) = s.vram {
        add(
            "VRAM",
            format!("{:.0} %", 100.0 * ratio(v)),
            ratio(v),
            GPU,
            mem(v),
            None,
        );
    }
    if let Some(d) = s.disk {
        let note = s
            .nvme_temp
            .map_or(String::new(), |t| format!("SSD {t:.0} °C"));
        add(
            "Disque",
            format!("{:.0} %", 100.0 * ratio(d)),
            ratio(d),
            DISK,
            note,
            None,
        );
    }
    all
}

/// Arc de 270°, ouvert vers le bas.
fn arc(center: Pos2, radius: f32, fraction: f32) -> Vec<Pos2> {
    let steps = (90.0 * fraction).ceil().max(1.0) as usize;
    (0..=steps)
        .map(|i| {
            let a = (135.0 + 270.0 * fraction * i as f32 / steps as f32).to_radians();
            center + radius * vec2(a.cos(), a.sin())
        })
        .collect()
}

pub fn gauges(ui: &Ui, area: Rect, st: &State) -> Option<String> {
    let all: Vec<Gauge> = gauge_list(&st.monitor.now, st.ranges)
        .into_iter()
        .filter(|g| g.key.is_none_or(|k| st.show_hidden || st.visible(k)))
        .collect();
    let n = all.len().max(1);
    // Nombre de colonnes qui donne les plus grosses jauges.
    let side =
        |cols: usize| (area.width() / cols as f32).min(area.height() / n.div_ceil(cols) as f32);
    let cols = (1..=n)
        .max_by(|a, b| side(*a).total_cmp(&side(*b)))
        .unwrap_or(1);
    let rows = n.div_ceil(cols);
    let size = vec2(area.width() / cols as f32, area.height() / rows as f32);
    let mut clicked = None;
    for (i, g) in all.iter().enumerate() {
        let min = area.min + vec2((i % cols) as f32 * size.x, (i / cols) as f32 * size.y);
        let cell = Rect::from_min_size(min, size).shrink(5.0);
        ui.painter().rect_filled(cell, 12.0, CARD);
        let r = cell.width().min(cell.height()) * 0.38;
        let center = cell.center() + vec2(0.0, r * 0.08);
        let p = ui.painter().with_clip_rect(cell);
        p.add(Shape::line(
            arc(center, r, 1.0),
            Stroke::new(r * 0.16, TRACK),
        ));
        p.add(Shape::line(
            arc(center, r, g.fill),
            Stroke::new(r * 0.16, g.color),
        ));
        let text = |dy: f32, s: &str, size: f32, color| {
            p.text(
                center + vec2(0.0, dy * r),
                Align2::CENTER_CENTER,
                s,
                FontId::proportional(size * r),
                color,
            );
        };
        text(-0.45, g.title, 0.17, DIM);
        text(0.0, &g.value, 0.48, TEXT);
        text(0.45, &g.note, 0.15, DIM);
        if let Some(key) = g.key {
            let response = ui.interact(cell, egui::Id::unique(("jauge", key)), Sense::click());
            if response.secondary_clicked() {
                clicked = Some(key.to_owned());
            }
            if !st.visible(key) {
                text(0.85, "(masquée)", 0.15, DIM);
            }
        }
    }
    if let Some(p) = st.hottest(|_| true) {
        banner(ui, area, &p, 1.2);
    }
    clicked
}

// ----------------------------------------------------------------- Compact

pub fn compact(ui: &Ui, area: Rect, st: &State) -> Option<String> {
    let s = &st.monitor.now;
    ui.painter().rect_filled(area, 12.0, CARD);
    let inner = area.shrink(14.0);
    let p = ui.painter().with_clip_rect(inner);
    let probes: Vec<Probe> = s
        .probes()
        .into_iter()
        .filter(|q| st.show_hidden || st.visible(&q.key))
        .collect();
    // Les sondes sont rangées sur deux colonnes, ou plus si c'est large.
    let cols = ((inner.width() / 380.0) as usize).clamp(1, 4);
    let lines = 5.0 * 1.9 + probes.len().div_ceil(cols) as f32 + 2.5;
    let h = (inner.height() / lines).min(inner.width() / 22.0).min(34.0);
    let font = FontId::proportional(h * 0.75);
    let text = |pos: Pos2, anchor: Align2, value: &str, color: Color32| {
        p.text(pos, anchor, value, font.clone(), color);
    };
    let mut y = inner.top();

    let vram = s.vram.unwrap_or((0, 1));
    let disk = s.disk.unwrap_or((0, 1));
    let loads = [
        ("CPU", s.cpu_usage / 100.0, CPU),
        ("GPU", s.gpu_usage.unwrap_or(0.0) / 100.0, GPU),
        ("RAM", ratio(s.ram), RAM),
        ("VRAM", ratio(vram), GPU),
        ("Disque", ratio(disk), DISK),
    ];
    for (label, fill, color) in loads {
        text(pos2(inner.left(), y), Align2::LEFT_TOP, label, TEXT);
        let value = format!("{:.0} %", 100.0 * fill);
        text(pos2(inner.right(), y), Align2::RIGHT_TOP, &value, TEXT);
        let bar = Rect::from_min_size(pos2(inner.left(), y + h), vec2(inner.width(), h * 0.4));
        p.rect_filled(bar, h * 0.2, TRACK);
        let mut full = bar;
        full.set_width(bar.width() * fill.clamp(0.0, 1.0));
        p.rect_filled(full, h * 0.2, color);
        y += h * 1.9;
    }

    let mut clicked = None;
    let width = inner.width() / cols as f32;
    for (i, q) in probes.iter().enumerate() {
        let min = pos2(
            inner.left() + (i % cols) as f32 * width,
            y + (i / cols) as f32 * h,
        );
        let cell = Rect::from_min_size(min, vec2(width - 16.0, h));
        let hidden = !st.visible(&q.key);
        let color = if hidden {
            DIM
        } else {
            heat(q.temp, q.warm, q.hot)
        };
        text(cell.left_top(), Align2::LEFT_TOP, &q.label, DIM);
        text(
            cell.right_top(),
            Align2::RIGHT_TOP,
            &format!("{:.0} °C", q.temp),
            color,
        );
        let response = ui
            .interact(
                cell.intersect(inner),
                egui::Id::unique(("compact", &q.key)),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Clic droit pour masquer ou réafficher");
        if response.secondary_clicked() {
            clicked = Some(q.key.clone());
        }
    }
    y += probes.len().div_ceil(cols) as f32 * h + h * 0.5;
    let net = format!(
        "Réseau : reçu {}, envoyé {}  ·  Disque : lu {}, écrit {}",
        rate(s.net_down),
        rate(s.net_up),
        rate(s.disk_read),
        rate(s.disk_write)
    );
    p.text(
        pos2(inner.left(), y),
        Align2::LEFT_TOP,
        net,
        FontId::proportional(h * 0.6),
        DIM,
    );
    if let Some(q) = st.hottest(|_| true) {
        banner(ui, area, &q, 1.2);
    }
    clicked
}
