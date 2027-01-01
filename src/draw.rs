//! Couleurs, formats et carte de base partagés par les designs.

use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontId, Pos2, Rect, Sense, Shape, Stroke, Ui, pos2, vec2,
};

use crate::sensors::{HISTORY, History, Probe};

pub const BG: Color32 = Color32::from_rgb(10, 11, 14);
// Légèrement transparent, pour laisser deviner le fond d'écran.
pub const CARD: Color32 = Color32::from_rgba_premultiplied(19, 21, 26, 220);
pub const TRACK: Color32 = Color32::from_rgb(40, 43, 52);
pub const TEXT: Color32 = Color32::from_rgb(232, 234, 240);
pub const DIM: Color32 = Color32::from_rgb(140, 146, 160);
pub const CPU: Color32 = Color32::from_rgb(86, 156, 255);
pub const GPU: Color32 = Color32::from_rgb(255, 110, 90);
pub const RAM: Color32 = Color32::from_rgb(170, 130, 255);
pub const DISK: Color32 = Color32::from_rgb(80, 200, 160);
pub const ALERT: Color32 = Color32::from_rgb(255, 80, 80);

/// Vert, orange puis rouge selon les seuils (en °C).
pub fn heat(t: f32, warm: f32, hot: f32) -> Color32 {
    if t >= hot {
        ALERT
    } else if t >= warm {
        Color32::from_rgb(255, 180, 60)
    } else {
        Color32::from_rgb(110, 220, 130)
    }
}

pub fn gib(b: u64) -> f64 {
    b as f64 / (1u64 << 30) as f64
}

pub fn rate(bytes_per_s: f32) -> String {
    let v = bytes_per_s as f64;
    if v >= 1048576.0 {
        format!("{:.1} Mio/s", v / 1048576.0)
    } else {
        format!("{:.0} Kio/s", v / 1024.0)
    }
}

pub fn opt(v: Option<f32>, unit: &str) -> String {
    v.map_or("—".into(), |v| format!("{v:.0} {unit}"))
}

/// Remplit `rect` avec l'image sans la déformer, quitte à rogner les bords.
pub fn cover(ui: &Ui, rect: Rect, texture: &egui::TextureHandle) {
    let image = texture.resolution_vec2();
    let scale = (rect.width() / image.x).max(rect.height() / image.y);
    let shown = vec2(
        rect.width() / (image.x * scale),
        rect.height() / (image.y * scale),
    );
    let uv = Rect::from_center_size(pos2(0.5, 0.5), shown);
    ui.painter().image(texture.id(), rect, uv, Color32::WHITE);
}

/// Dessine dans une carte, en empilant les éléments de haut en bas.
pub struct Card<'a> {
    ui: &'a Ui,
    pub inner: Rect,
    y: f32,
    /// Échelle du texte, pour rester lisible à toutes les tailles.
    k: f32,
}

impl<'a> Card<'a> {
    pub fn new(ui: &'a Ui, rect: Rect, title: &str, sub: &str, color: Color32, k: f32) -> Self {
        ui.painter().rect_filled(rect, 12.0, CARD);
        let inner = rect.shrink(14.0 * k);
        let p = ui.painter().with_clip_rect(inner);
        let t = p.text(
            inner.left_top(),
            Align2::LEFT_TOP,
            title,
            FontId::proportional(20.0 * k),
            color,
        );
        p.text(
            pos2(t.right() + 10.0 * k, t.bottom()),
            Align2::LEFT_BOTTOM,
            sub,
            FontId::proportional(13.0 * k),
            DIM,
        );
        Self {
            ui,
            inner,
            y: t.bottom() + 8.0 * k,
            k,
        }
    }

    pub fn text(&self, pos: Pos2, anchor: Align2, s: &str, size: f32, color: Color32) {
        self.ui.painter().with_clip_rect(self.inner).text(
            pos,
            anchor,
            s,
            FontId::proportional(size * self.k),
            color,
        );
    }

    /// Deux grosses valeurs : charge à gauche, température à droite.
    pub fn big(
        &mut self,
        left: &str,
        right: &str,
        right_color: Color32,
        range: Option<(f32, f32)>,
    ) {
        let (l, r) = (self.inner.left(), self.inner.right());
        self.text(pos2(l, self.y), Align2::LEFT_TOP, left, 52.0, TEXT);
        self.text(pos2(r, self.y), Align2::RIGHT_TOP, right, 52.0, right_color);
        self.y += 60.0 * self.k;
        if let Some((min, max)) = range {
            let s = format!("min {min:.0} °C · max {max:.0} °C");
            self.text(pos2(r, self.y), Align2::RIGHT_TOP, &s, 13.0, DIM);
        }
        self.y += 18.0 * self.k;
    }

    /// Ligne de sonde : min–max puis valeur. Renvoie vrai sur un clic droit
    /// (un clic gauche ne masque rien : trop facile à faire par erreur).
    pub fn probe(&mut self, p: &Probe, range: Option<(f32, f32)>, hidden: bool) -> bool {
        let rect = Rect::from_min_size(
            pos2(self.inner.left(), self.y),
            vec2(self.inner.width(), 21.0 * self.k),
        );
        let response = self
            .ui
            .interact(
                rect.intersect(self.inner),
                egui::Id::unique(("sonde", &p.key)),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(if hidden {
                "Clic droit pour réafficher"
            } else {
                "Clic droit pour masquer"
            });
        if response.hovered() {
            self.ui.painter().rect_filled(rect, 4.0, TRACK);
        }
        if let Some((min, max)) = range {
            let x = self.inner.right() - 60.0 * self.k;
            let s = format!("{min:.0} – {max:.0}");
            self.text(pos2(x, self.y), Align2::RIGHT_TOP, &s, 13.0, DIM);
        }
        let color = if hidden {
            DIM
        } else {
            heat(p.temp, p.warm, p.hot)
        };
        let label = if hidden {
            format!("{} (masquée)", p.label)
        } else {
            p.label.clone()
        };
        self.row(&label, &format!("{:.0} °C", p.temp), color);
        response.secondary_clicked()
    }

    pub fn row(&mut self, label: &str, value: &str, color: Color32) {
        let (l, r) = (self.inner.left(), self.inner.right());
        self.text(pos2(l, self.y), Align2::LEFT_TOP, label, 15.0, DIM);
        self.text(pos2(r, self.y), Align2::RIGHT_TOP, value, 15.0, color);
        self.y += 21.0 * self.k;
    }

    pub fn bar(&mut self, label: &str, used: u64, total: u64, color: Color32) {
        let value = format!("{:.1} / {:.1} Gio", gib(used), gib(total));
        self.row(label, &value, TEXT);
        let h = 10.0 * self.k;
        let rect =
            Rect::from_min_size(pos2(self.inner.left(), self.y), vec2(self.inner.width(), h));
        let p = self.ui.painter().with_clip_rect(self.inner);
        p.rect_filled(rect, h / 2.0, TRACK);
        let mut fill = rect;
        fill.set_width(rect.width() * (used as f32 / total.max(1) as f32).clamp(0.0, 1.0));
        p.rect_filled(fill, h / 2.0, color);
        self.y += h + 10.0 * self.k;
    }

    /// Une barre verticale par cœur logique.
    pub fn cores(&mut self, values: &[f32], color: Color32) {
        let h = 44.0 * self.k;
        let gap = 3.0;
        let n = values.len().max(1) as f32;
        // Jamais négatif, même avec beaucoup de cœurs dans une fenêtre étroite.
        let w = ((self.inner.width() - gap * (n - 1.0)) / n).max(1.0);
        let p = self.ui.painter().with_clip_rect(self.inner);
        for (i, v) in values.iter().enumerate() {
            let x = self.inner.left() + i as f32 * (w + gap);
            let track = Rect::from_min_size(pos2(x, self.y), vec2(w, h));
            p.rect_filled(track, 2.0, TRACK);
            let mut fill = track;
            fill.min.y = track.max.y - h * (v / 100.0).clamp(0.0, 1.0);
            p.rect_filled(fill, 2.0, color);
        }
        self.y += h + 10.0 * self.k;
    }

    /// Courbes sur la place restante, échelle fixe de 0 à 100 (% et °C).
    pub fn graph(&mut self, series: &[(&History, Color32)]) {
        let rect = Rect::from_min_max(pos2(self.inner.left(), self.y + 4.0), self.inner.max);
        if rect.height() < 30.0 {
            return;
        }
        let p = self.ui.painter().with_clip_rect(rect.expand(1.0));
        for i in 0..=4 {
            let y = rect.top() + rect.height() * i as f32 / 4.0;
            p.line_segment(
                [pos2(rect.left(), y), pos2(rect.right(), y)],
                Stroke::new(1.0, TRACK),
            );
        }
        for (hist, color) in series {
            let offset = HISTORY - hist.0.len();
            let points: Vec<Pos2> = hist
                .0
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    pos2(
                        rect.left() + rect.width() * (i + offset) as f32 / (HISTORY - 1) as f32,
                        rect.bottom() - rect.height() * (v / 100.0).clamp(0.0, 1.0),
                    )
                })
                .collect();
            p.add(Shape::line(points, Stroke::new(2.0, *color)));
        }
    }
}
