//! Persisted preferences, compatibility sanitizing, and atomic JSON writes.

use crate::model::Agent;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const BUILTIN_PETS: [&str; 6] = ["cat", "kabuta", "doraemon", "pikachu", "goku", "buu"];
pub const STATE_KEYS: [&str; 7] = [
    "sleeping",
    "idle",
    "thinking",
    "working",
    "waiting",
    "done",
    "error",
];
pub const ANIM_PRESETS: [&str; 11] = [
    "sleepy", "breathe", "wobble", "bounce", "jump", "pulse", "shake", "float", "sway", "nod",
    "spin",
];

pub fn default_anim(state: &str) -> &'static str {
    match state {
        "sleeping" => "sleepy",
        "idle" => "breathe",
        "thinking" => "wobble",
        "working" => "bounce",
        "waiting" => "jump",
        "done" => "pulse",
        "error" => "shake",
        _ => "breathe",
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SourceFlags {
    pub claude: bool,
    pub codex: bool,
    pub swork: bool,
    pub deepseek: bool,
}

impl Default for SourceFlags {
    fn default() -> Self {
        Self {
            claude: true,
            codex: true,
            swork: true,
            deepseek: true,
        }
    }
}

impl SourceFlags {
    pub fn is_enabled(&self, agent: Agent) -> bool {
        match agent {
            Agent::Claude => self.claude,
            Agent::Codex => self.codex,
            Agent::Swork => self.swork,
            Agent::Deepseek => self.deepseek,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CustomPet {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_ext")]
    pub ext: String,
    #[serde(default = "default_speed")]
    pub speed: f64,
    #[serde(default)]
    pub anims: BTreeMap<String, String>,
}

fn default_ext() -> String {
    "png".to_string()
}

fn default_speed() -> f64 {
    1.0
}

impl CustomPet {
    pub fn new(id: impl Into<String>, name: impl Into<String>, ext: &str) -> Self {
        let mut anims = BTreeMap::new();
        for state in STATE_KEYS {
            anims.insert(state.to_string(), default_anim(state).to_string());
        }
        Self {
            id: id.into(),
            name: name.into(),
            ext: if ext.eq_ignore_ascii_case("gif") { "gif" } else { "png" }.to_string(),
            speed: 1.0,
            anims,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub sources: SourceFlags,
    pub active_pet: String,
    pub pets: Vec<CustomPet>,
    pub pet_size: u32,
    pub opacity: f64,
    pub click_through: bool,
    pub visible: bool,
    pub notify: bool,
    pub simple_mode: bool,
    pub pos: Option<[i32; 2]>,
    /// Island-mode physical anchor: `[horizontal center X, top Y]`.
    pub island_pos: Option<[i32; 2]>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            sources: SourceFlags::default(),
            active_pet: "cat".to_string(),
            pets: Vec::new(),
            pet_size: 120,
            opacity: 1.0,
            click_through: false,
            visible: true,
            notify: true,
            simple_mode: false,
            pos: None,
            island_pos: None,
        }
    }
}

fn finite_or(value: f64, fallback: f64) -> f64 {
    if value.is_finite() {
        value
    } else {
        fallback
    }
}

impl Settings {
    /// Converge untrusted or legacy data to the current contract.
    pub fn sanitize(&mut self) {
        self.pet_size = self.pet_size.clamp(64, 320);
        self.opacity = finite_or(self.opacity, 1.0).clamp(0.3, 1.0);

        let mut seen = std::collections::HashSet::new();
        self.pets.retain_mut(|pet| {
            if !crate::pets::is_safe_pet_id(&pet.id) || !seen.insert(pet.id.clone()) {
                return false;
            }
            pet.name = pet.name.trim().chars().take(40).collect::<String>();
            if pet.name.is_empty() {
                pet.name = "我的宠物".to_string();
            }
            pet.ext = if pet.ext.eq_ignore_ascii_case("gif") {
                "gif".to_string()
            } else {
                "png".to_string()
            };
            pet.speed = finite_or(pet.speed, 1.0).clamp(0.25, 3.0);
            let mut cleaned = BTreeMap::new();
            for state in STATE_KEYS {
                let value = pet.anims.get(state).map(String::as_str);
                let anim = match value {
                    Some(name) if ANIM_PRESETS.contains(&name) => name,
                    _ => default_anim(state),
                };
                cleaned.insert(state.to_string(), anim.to_string());
            }
            pet.anims = cleaned;
            true
        });

        let is_builtin = BUILTIN_PETS.contains(&self.active_pet.as_str());
        let is_custom = self.pets.iter().any(|pet| pet.id == self.active_pet);
        if !is_builtin && !is_custom {
            self.active_pet = "cat".to_string();
        }
    }
}

pub fn load_settings(data_dir: &Path) -> Settings {
    let path = settings_path(data_dir);
    let mut settings = fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<Settings>(&text).ok())
        .unwrap_or_default();
    settings.sanitize();
    settings
}

pub fn save_settings(data_dir: &Path, settings: &Settings) -> Result<()> {
    fs::create_dir_all(data_dir)
        .with_context(|| format!("无法创建设置目录 {}", data_dir.display()))?;
    let path = settings_path(data_dir);
    let json = serde_json::to_vec_pretty(settings)?;
    let tmp = data_dir.join(format!(".settings.json.tmp-{}", std::process::id()));
    {
        use std::io::Write;
        let mut file = fs::File::create(&tmp)
            .with_context(|| format!("无法写入临时设置文件 {}", tmp.display()))?;
        file.write_all(&json)?;
        file.sync_all()?;
    }
    fs::rename(&tmp, &path).with_context(|| format!("无法替换设置文件 {}", path.display()))?;
    Ok(())
}

pub fn settings_path(data_dir: &Path) -> PathBuf {
    data_dir.join("settings.json")
}

pub fn pets_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("pets")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

    fn temp_dir() -> PathBuf {
        let n = NEXT_DIR.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "vibe-pet-settings-test-{}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn defaults_match_the_contract() {
        let s = Settings::default();
        assert!(s.sources.claude && s.sources.codex && s.sources.swork && s.sources.deepseek);
        assert_eq!(s.active_pet, "cat");
        assert_eq!(s.pet_size, 120);
        assert_eq!(s.opacity, 1.0);
        assert!(s.visible && s.notify);
        assert!(!s.click_through);
        assert!(!s.simple_mode);
        assert_eq!(s.pos, None);
        assert_eq!(s.island_pos, None);
        assert!(s.pets.is_empty());
    }

    #[test]
    fn source_flags_follow_the_agent() {
        let flags = SourceFlags {
            claude: false,
            codex: true,
            swork: false,
            deepseek: true,
        };
        assert!(!flags.is_enabled(Agent::Claude));
        assert!(flags.is_enabled(Agent::Codex));
        assert!(!flags.is_enabled(Agent::Swork));
        assert!(flags.is_enabled(Agent::Deepseek));
    }

    #[test]
    fn numeric_ranges_are_clamped() {
        let mut s = Settings {
            pet_size: 1,
            opacity: 2.0,
            ..Default::default()
        };
        s.sanitize();
        assert_eq!(s.pet_size, 64);
        assert_eq!(s.opacity, 1.0);

        s.pet_size = 999;
        s.opacity = 0.01;
        s.sanitize();
        assert_eq!(s.pet_size, 320);
        assert_eq!(s.opacity, 0.3);
    }

    #[test]
    fn non_finite_numbers_fall_back() {
        let mut s = Settings {
            opacity: f64::NAN,
            ..Default::default()
        };
        s.sanitize();
        assert_eq!(s.opacity, 1.0);
    }

    #[test]
    fn empty_and_duplicate_pet_ids_are_dropped() {
        let mut a = CustomPet::new("pet-abc", "A", "png");
        a.name = "A".into();
        let mut b = a.clone();
        b.name = "B".into();
        let mut s = Settings {
            pets: vec![
                a,
                b,
                CustomPet::new("", "empty", "png"),
                CustomPet::new("../escape", "bad", "png"),
            ],
            ..Default::default()
        };
        s.sanitize();
        assert_eq!(s.pets.len(), 1);
        assert_eq!(s.pets[0].name, "A");
    }

    #[test]
    fn pet_extension_only_allows_png_and_gif() {
        let mut s = Settings {
            pets: vec![
                CustomPet::new("pet-a", "A", "jpg"),
                CustomPet::new("pet-b", "B", "GIF"),
            ],
            ..Default::default()
        };
        s.sanitize();
        assert_eq!(s.pets[0].ext, "png");
        assert_eq!(s.pets[1].ext, "gif");
    }

    #[test]
    fn speed_is_clamped_and_animations_are_validated() {
        let mut pet = CustomPet::new("pet-a", "A", "png");
        pet.speed = 0.01;
        pet.anims.insert("idle".into(), "does-not-exist".into());
        pet.anims.insert("unknown-state".into(), "jump".into());
        pet.anims.remove("done");
        let mut s = Settings {
            pets: vec![pet],
            ..Default::default()
        };
        s.sanitize();
        let pet = &s.pets[0];
        assert_eq!(pet.speed, 0.25);
        assert_eq!(pet.anims["idle"], "breathe");
        assert_eq!(pet.anims["done"], "pulse");
        assert!(!pet.anims.contains_key("unknown-state"));
        assert_eq!(pet.anims.len(), STATE_KEYS.len());
        assert!(ANIM_PRESETS.contains(&pet.anims["idle"].as_str()));
    }

    #[test]
    fn pet_speed_upper_bound_is_three() {
        let mut pet = CustomPet::new("pet-a", "A", "png");
        pet.speed = 7.0;
        let mut s = Settings {
            pets: vec![pet],
            ..Default::default()
        };
        s.sanitize();
        assert_eq!(s.pets[0].speed, 3.0);
    }

    #[test]
    fn missing_animations_take_their_defaults() {
        let mut pet = CustomPet::new("pet-a", "A", "png");
        pet.anims.clear();
        let mut s = Settings {
            pets: vec![pet],
            ..Default::default()
        };
        s.sanitize();
        for state in STATE_KEYS {
            assert_eq!(s.pets[0].anims[state], default_anim(state));
        }
    }

    #[test]
    fn unknown_active_pet_falls_back_to_cat() {
        for active in ["removed-pet", "", "pet-other"] {
            let mut s = Settings {
                active_pet: active.to_string(),
                ..Default::default()
            };
            s.sanitize();
            assert_eq!(s.active_pet, "cat");
        }
    }

    #[test]
    fn existing_custom_and_builtin_active_pets_are_preserved() {
        for id in BUILTIN_PETS {
            let mut s = Settings {
                active_pet: id.to_string(),
                ..Default::default()
            };
            s.sanitize();
            assert_eq!(s.active_pet, id);
        }
        let mut s = Settings {
            pets: vec![CustomPet::new("pet-abc", "A", "png")],
            active_pet: "pet-abc".into(),
            ..Default::default()
        };
        s.sanitize();
        assert_eq!(s.active_pet, "pet-abc");
    }

    #[test]
    fn legacy_json_missing_fields_loads_with_defaults() {
        let raw = r#"{"active_pet":"kabuta","pet_size":96}"#;
        let mut s: Settings = serde_json::from_str(raw).unwrap();
        s.sanitize();
        assert_eq!(s.active_pet, "kabuta");
        assert_eq!(s.pet_size, 96);
        assert!(s.sources.claude);
        assert!(s.sources.deepseek);
        assert!(s.notify);
        assert!(!s.simple_mode);
        assert_eq!(s.island_pos, None);
    }

    #[test]
    fn json_uses_the_contract_field_names() {
        let value = serde_json::to_value(Settings::default()).unwrap();
        for key in [
            "sources",
            "active_pet",
            "pets",
            "pet_size",
            "opacity",
            "click_through",
            "visible",
            "notify",
            "simple_mode",
            "pos",
            "island_pos",
        ] {
            assert!(value.get(key).is_some(), "missing {key}");
        }
        assert_eq!(value["sources"]["claude"], true);
        assert_eq!(value["pos"], serde_json::Value::Null);
        assert_eq!(value["simple_mode"], false);
        assert_eq!(value["island_pos"], serde_json::Value::Null);
    }

    #[test]
    fn missing_file_loads_defaults() {
        let dir = temp_dir();
        let s = load_settings(&dir);
        assert_eq!(s, Settings::default());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn corrupt_file_falls_back_to_sanitized_defaults() {
        let dir = temp_dir();
        fs::write(settings_path(&dir), "{not json").unwrap();
        assert_eq!(load_settings(&dir), Settings::default());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn save_then_load_round_trips() {
        let dir = temp_dir();
        let mut s = Settings {
            active_pet: "pet-abc".into(),
            pets: vec![CustomPet::new("pet-abc", "团子", "gif")],
            pos: Some([123, 456]),
            simple_mode: true,
            island_pos: Some([640, 92]),
            ..Default::default()
        };
        s.sanitize();
        save_settings(&dir, &s).unwrap();
        assert_eq!(load_settings(&dir), s);
        let tmp = dir.join(format!(".settings.json.tmp-{}", std::process::id()));
        assert!(!tmp.exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn load_sanitizes_hand_edited_values() {
        let dir = temp_dir();
        fs::write(
            settings_path(&dir),
            r#"{"pet_size":500,"opacity":0.1,"active_pet":"nope"}"#,
        )
        .unwrap();
        let s = load_settings(&dir);
        assert_eq!(s.pet_size, 320);
        assert_eq!(s.opacity, 0.3);
        assert_eq!(s.active_pet, "cat");
        fs::remove_dir_all(&dir).unwrap();
    }
}
