use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    En,
    It,
}
impl Language {
    pub fn text(self, it: &'static str, en: &'static str) -> &'static str {
        match self {
            Self::It => it,
            Self::En => en,
        }
    }
}

#[derive(Clone, PartialEq, Default, Deserialize, Serialize)]
pub struct Profile {
    pub path: String,
    pub monitor: bool,
    pub margin: [i32; 4],
    pub interval: u32,
}
#[derive(Clone, PartialEq, Default, Deserialize, Serialize)]
pub struct Config {
    #[serde(default)]
    pub language: Language,
    pub profiles: Vec<Profile>,
    pub key: u16,
    pub log: usize,
    #[serde(default)]
    pub theme: usize,
    #[serde(default)]
    pub exit_on_close: bool,
    #[serde(default)]
    pub auto_updates: bool,
}
impl Profile {
    pub fn matches(&self, path: &str) -> bool {
        !path.is_empty()
            && (self.path.eq_ignore_ascii_case(path)
                || self.path.to_lowercase() == path.to_lowercase())
    }
    pub fn bounds(&self, path: &str, paused: bool, rect: [i32; 4]) -> Option<[i32; 4]> {
        if paused || !self.matches(path) {
            return None;
        }
        self.inset(rect)
    }
    pub fn inset(&self, [l, t, r, b]: [i32; 4]) -> Option<[i32; 4]> {
        if self.margin.iter().any(|v| !(0..=32767).contains(v)) {
            return None;
        }
        let [a, c, d, e] = self.margin;
        let out = [
            l.checked_add(a)?,
            t.checked_add(c)?,
            r.checked_sub(d)?,
            b.checked_sub(e)?,
        ];
        (out[0] < out[2] && out[1] < out[3]).then_some(out)
    }
}
pub fn imported(text: &str) -> Option<Vec<Profile>> {
    let data: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    Some(
        data["AppLocks"]
            .as_array()?
            .iter()
            .filter_map(|row| {
                let path = row["Path"].as_str()?;
                if !path.to_ascii_lowercase().ends_with(".exe") {
                    return None;
                }
                let margin = ["Left", "Top", "Right", "Bottom"]
                    .map(|k| row["Margin"][k].as_i64().unwrap_or(0).clamp(0, 32767) as i32);
                Some(Profile {
                    path: path.into(),
                    margin,
                    monitor: row["Type"] == 1 || row["Type"] == "Monitor",
                    interval: row["ReapplyLockInterval"]
                        .as_u64()
                        .unwrap_or(0)
                        .min(i32::MAX as u64) as u32,
                })
            })
            .collect(),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn existing_settings_keep_tray_behavior() {
        let mut cfg: Config = serde_json::from_str(r#"{"profiles":[],"log":0,"key":0}"#).unwrap();
        assert!(!cfg.exit_on_close);
        cfg.exit_on_close = true;
        assert!(
            serde_json::from_str::<Config>(&serde_json::to_string(&cfg).unwrap())
                .unwrap()
                .exit_on_close
        );
    }
    #[test]
    fn english_is_default_for_new_and_legacy_settings() {
        assert_eq!(Config::default().language, Language::En);
        let cfg: Config = serde_json::from_str(r#"{"profiles":[],"log":0,"key":0}"#).unwrap();
        assert_eq!(cfg.language, Language::En);
    }
    #[test]
    fn language_round_trip() {
        for (language, code, label) in [
            (Language::It, "it", "Profili"),
            (Language::En, "en", "Profiles"),
        ] {
            let cfg = Config {
                language,
                ..Default::default()
            };
            let json = serde_json::to_value(cfg).unwrap();
            assert_eq!(json["language"], code);
            let restored: Config = serde_json::from_value(json).unwrap();
            assert_eq!(restored.language.text("Profili", "Profiles"), label);
        }
    }
    #[test]
    fn import_multiple() {
        let data = r#"{"AppLocks":[{"Path":"Demo\\Play.exe","Type":1,"Margin":{"Left":3,"Bottom":2},"ReapplyLockInterval":500},{"Path":"Demo\\App.exe","Type":0},{"Path":null}]}"#;
        let items = imported(data).unwrap();
        assert_eq!(items.len(), 2);
        assert!(items[0].monitor);
        assert_eq!(items[0].margin, [3, 0, 0, 2]);
        assert_eq!(items[0].interval, 500);
        assert!(!items[1].monitor);
        assert_eq!(items[1].interval, 0);
    }
    #[test]
    fn focus() {
        let p = Profile {
            path: "Demo\\Game.exe".into(),
            margin: [5, 6, 7, 8],
            ..Default::default()
        };
        assert_eq!(
            p.bounds("demo\\game.EXE", false, [-1920, 0, 0, 1080]),
            Some([-1915, 6, -7, 1072])
        );
        assert_eq!(p.bounds("Other\\Game.exe", false, [0, 0, 100, 100]), None);
        assert_eq!(p.bounds("Demo\\Game.exe", true, [0, 0, 100, 100]), None);
        assert_eq!(p.bounds("Demo\\Game.exe", false, [0, 0, 10, 10]), None);
    }
}
