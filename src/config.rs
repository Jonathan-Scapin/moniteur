//! Réglages conservés entre deux lancements (~/.config/moniteur/config).

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::{env, fs};

#[derive(Default, Debug, PartialEq, Clone, Copy)]
pub enum Design {
    #[default]
    Detail,
    Gauges,
    Compact,
}

impl Design {
    pub const ALL: [Self; 3] = [Self::Detail, Self::Gauges, Self::Compact];

    pub fn label(self) -> &'static str {
        match self {
            Self::Detail => "Détaillé",
            Self::Gauges => "Jauges",
            Self::Compact => "Compact",
        }
    }

    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }
}

#[derive(Default, Debug, PartialEq)]
pub struct Config {
    /// Mode avancé : barre de boutons et choix du design.
    pub advanced: bool,
    pub design: Design,
    pub fullscreen: bool,
    /// Clés des sondes masquées.
    pub hidden: BTreeSet<String>,
}

fn path() -> Option<PathBuf> {
    let base = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(env::var_os("HOME")?).join(".config")))?;
    Some(base.join("moniteur/config"))
}

impl Config {
    fn parse(text: &str) -> Self {
        let mut c = Self::default();
        for line in text.lines() {
            match line.split_once('=') {
                Some(("plein_ecran", v)) => c.fullscreen = v == "oui",
                Some(("mode", v)) => c.advanced = v == "avance",
                Some(("design", v)) => {
                    c.design = Design::ALL
                        .into_iter()
                        .find(|d| d.label() == v)
                        .unwrap_or_default();
                }
                Some(("masquee", v)) => {
                    c.hidden.insert(v.to_owned());
                }
                _ => {}
            }
        }
        c
    }

    fn serialize(&self) -> String {
        let mut s = format!(
            "plein_ecran={}\n",
            if self.fullscreen { "oui" } else { "non" }
        );
        s += &format!("mode={}\n", if self.advanced { "avance" } else { "simple" });
        s += &format!("design={}\n", self.design.label());
        for key in &self.hidden {
            s += &format!("masquee={key}\n");
        }
        s
    }

    /// Le mode simple affiche toujours le design détaillé.
    pub fn shown_design(&self) -> Design {
        if self.advanced {
            self.design
        } else {
            Design::Detail
        }
    }

    pub fn load() -> Self {
        path()
            .and_then(|p| fs::read_to_string(p).ok())
            .map(|t| Self::parse(&t))
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(p) = path() else { return };
        let result = p
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| {
                // Écrire à côté puis renommer : jamais de fichier à moitié écrit.
                let tmp = p.with_extension("tmp");
                fs::write(&tmp, self.serialize())?;
                fs::rename(&tmp, &p)
            });
        if let Err(e) = result {
            eprintln!("Réglages non enregistrés ({}) : {e}", p.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let c = Config {
            advanced: true,
            design: Design::Compact,
            fullscreen: true,
            hidden: ["carte1".to_owned(), "wifi".to_owned()].into(),
        };
        assert_eq!(Config::parse(&c.serialize()), c);
        assert_eq!(Config::parse("n'importe quoi\n"), Config::default());
    }
}
