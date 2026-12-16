use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

const PROFILES_CONFIG_PATH: &str = "/data/adb/secreto_space/game_profiles.json";
/// Global preset override written by the powercfg contract (Scene/upref modes).
/// Per-game custom configs take precedence; empty/absent means per-game default.
pub const GLOBAL_PRESET_PATH: &str = "/data/adb/secreto_space/global_preset";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum Preset {
    Battery,
    Balanced,
    Performance,
    Esports,
}

impl Preset {
    pub fn as_str(&self) -> &'static str {
        match self {
            Preset::Battery => "BATTERY",
            Preset::Balanced => "BALANCED",
            Preset::Performance => "PERFORMANCE",
            Preset::Esports => "ESPORTS",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_uppercase().as_str() {
            // powercfg writes "ECO"; the old mapping dropped it to Balanced,
            // so choosing Eco from an external UI silently became Balanced.
            "ECO" | "BATTERY" | "POWERSAVE" => Preset::Battery,
            "BALANCE" | "BALANCED" | "DEFAULT" => Preset::Balanced,
            "PERFORMANCE" => Preset::Performance,
            "FAST" | "ESPORTS" => Preset::Esports,
            _ => Preset::Balanced,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CustomGameConfig {
    pub preset: String,
    pub auto_bbr: bool,
    /// Pause charging while the game runs on AC power. `serde(default)` keeps
    /// every profile file written before this field existed valid.
    #[serde(default)]
    pub auto_bypass: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct GameProfile {
    pub name: String,
    pub preset: String,
    pub gpu_gov: String,
    pub gpu_min: u32,
    /// GPU ceiling. Before this field existed every preset shared the hardware
    /// maximum (1053 MHz), which is the main reason the tiers felt identical.
    pub gpu_max: u32,
    pub cpu0_gov: String,
    pub cpu4_gov: String,
    pub cpu0_min: u32,
    pub cpu4_min: u32,
    pub cpu0_max: u32,
    pub cpu4_max: u32,
    pub warn_min: u32,
    pub auto_bbr: bool,
}

impl GameProfile {
    pub fn load_custom_configs() -> HashMap<String, CustomGameConfig> {
        if let Ok(data) = fs::read_to_string(PROFILES_CONFIG_PATH) {
            if let Ok(map) = serde_json::from_str::<HashMap<String, CustomGameConfig>>(&data) {
                return map;
            }
        }
        HashMap::new()
    }

    pub fn save_custom_config(pkg: &str, preset: &str, auto_bbr: bool) -> Result<(), String> {
        let mut configs = Self::load_custom_configs();
        // Keep an auto-bypass choice the user already made for this game.
        let auto_bypass = configs.get(pkg).map(|c| c.auto_bypass).unwrap_or(false);
        configs.insert(
            pkg.to_string(),
            CustomGameConfig {
                preset: preset.to_string(),
                auto_bbr,
                auto_bypass,
            },
        );
        Self::write_configs(&configs)
    }

    /// Change only the preset, keeping whatever auto-BBR and auto-bypass choices
    /// the game already has.
    pub fn save_preset_only(pkg: &str, preset: &str) -> Result<(), String> {
        let mut configs = Self::load_custom_configs();
        let auto_bbr = configs
            .get(pkg)
            .map(|c| c.auto_bbr)
            .unwrap_or_else(|| Self::default_preset_for(pkg).1);
        let auto_bypass = configs.get(pkg).map(|c| c.auto_bypass).unwrap_or(false);
        configs.insert(
            pkg.to_string(),
            CustomGameConfig {
                preset: preset.to_string(),
                auto_bbr,
                auto_bypass,
            },
        );
        Self::write_configs(&configs)
    }

    /// Read the per-game auto-bypass choice (default false).
    pub fn auto_bypass_for(pkg: &str) -> bool {
        Self::load_custom_configs()
            .get(pkg)
            .map(|c| c.auto_bypass)
            .unwrap_or(false)
    }

    /// Persist the per-game auto-bypass choice, keeping preset and auto-BBR.
    pub fn set_auto_bypass(pkg: &str, enabled: bool) -> Result<(), String> {
        let mut configs = Self::load_custom_configs();
        let (preset, auto_bbr) = configs
            .get(pkg)
            .map(|c| (c.preset.clone(), c.auto_bbr))
            .unwrap_or_else(|| {
                let (p, bbr) = Self::default_preset_for(pkg);
                (p.as_str().to_string(), bbr)
            });
        configs.insert(
            pkg.to_string(),
            CustomGameConfig {
                preset,
                auto_bbr,
                auto_bypass: enabled,
            },
        );
        Self::write_configs(&configs)
    }

    fn write_configs(configs: &HashMap<String, CustomGameConfig>) -> Result<(), String> {
        if let Some(parent) = Path::new(PROFILES_CONFIG_PATH).parent() {
            let _ = fs::create_dir_all(parent);
        }

        match serde_json::to_string_pretty(configs) {
            Ok(json) => {
                let tmp = format!("{}.tmp", PROFILES_CONFIG_PATH);
                let write_res = (|| -> std::io::Result<()> {
                    let mut f = OpenOptions::new()
                        .create(true)
                        .write(true)
                        .truncate(true)
                        .open(&tmp)?;
                    f.write_all(json.as_bytes())?;
                    f.sync_all()?;
                    Ok(())
                })();
                match write_res {
                    Ok(()) => {
                        if let Err(e) = fs::rename(&tmp, PROFILES_CONFIG_PATH) {
                            let _ = fs::remove_file(&tmp);
                            return Err(format!("Failed to replace profiles file: {}", e));
                        }
                        Ok(())
                    }
                    Err(e) => {
                        let _ = fs::remove_file(&tmp);
                        Err(format!("Failed to write profiles file: {}", e))
                    }
                }
            }
            Err(e) => Err(format!("Serialization error: {}", e)),
        }
    }

    pub fn default_preset_for(pkg: &str) -> (Preset, bool) {
        match pkg {
            "com.tencent.ig"
            | "com.pubg.krmobile"
            | "com.activision.callofduty.shooter"
            | "com.garena.game.codm" => (Preset::Performance, true),
            "com.miHoYo.Yuanshen" | "com.miHoYo.hkrpg" => (Preset::Esports, false),
            "com.dts.freefireth" | "com.dts.freefiremax" => (Preset::Battery, true),
            "com.mobile.legends"
            | "com.mobilechess.gp"
            | "com.riotgames.league.wildrift"
            | "com.tencent.tmgp.sgame"
            | "com.levelinfinite.sgameGlobal" => (Preset::Balanced, true),
            _ => (Preset::Balanced, false),
        }
    }

    pub fn build(name: &str, preset: Preset, auto_bbr: bool) -> Self {
        let p_str = preset.as_str().to_string();
        match preset {
            // ECO: 30 FPS yang stabil dan dingin. Ceiling GPU 385 MHz and CPU
            // caps at step 5/4 keep the whole package below the 75 C predictive
            // band, so the ~30 FPS target is met by dropping resolution (720p)
            // instead of by heating the SoC. Dynamic is the low-power GPU
            // governor (low bins trip at 90/70% utilisation).
            Preset::Battery => Self {
                name: name.into(),
                preset: p_str,
                gpu_gov: "Dynamic".into(),
                gpu_min: 260000,
                gpu_max: 385000,
                cpu0_gov: "energy_adaptive".into(),
                cpu4_gov: "energy_adaptive".into(),
                cpu0_min: 702000,
                cpu4_min: 1040000,
                cpu0_max: 1118000,
                cpu4_max: 1352000,
                warn_min: 260000,
                auto_bbr,
            },
            // BALANCED: 60 FPS with the CPU deliberately capped. 764 MHz is the
            // first thermal cap in the vendor GPU table, and big 1898 MHz is the
            // clock the HAL itself clamps to at 83 C, so this tier never fights
            // the platform: it simply never asks for more than the platform will
            // sustain anyway.
            Preset::Balanced => Self {
                name: name.into(),
                preset: p_str,
                gpu_gov: "Booster".into(),
                gpu_min: 455000,
                gpu_max: 764000,
                cpu0_gov: "energy_adaptive".into(),
                cpu4_gov: "energy_adaptive".into(),
                cpu0_min: 910000,
                cpu4_min: 1352000,
                cpu0_max: 1534000,
                cpu4_max: 1898000,
                warn_min: 338000,
                auto_bbr,
            },
            // PERFORMANCE: maximum CPU, but honest about heat. Full 1742/2314
            // MHz ceilings and a 949 MHz GPU let it hit peak FPS immediately;
            // the reactive 82 C WARN then steps the ceilings down (the HAL would
            // clamp them around 83 C regardless). 949 rather than 1053 keeps a
            // step of headroom so the first throttle is a step, not a cliff.
            Preset::Performance => Self {
                name: name.into(),
                preset: p_str,
                gpu_gov: "Booster".into(),
                gpu_min: 572000,
                gpu_max: 949000,
                cpu0_gov: "energy_adaptive".into(),
                cpu4_gov: "energy_adaptive".into(),
                cpu0_min: 1118000,
                cpu4_min: 1664000,
                cpu0_max: 1742000,
                cpu4_max: 2314000,
                warn_min: 455000,
                auto_bbr,
            },
            // ESPORTS: no performance drop while the device is thermally sane.
            // This is the L0 (peak) rung of the closed-loop ladder in
            // `esports.rs`; the daemon replaces this profile with L1..L6 as the
            // SoC heats up and climbs back to L0 when it cools. Governors stay
            // pinned to `performance` across every rung so a throttle step never
            // pays a governor-switch stall.
            Preset::Esports => Self {
                name: name.into(),
                preset: p_str,
                gpu_gov: "Booster".into(),
                gpu_min: 683000,
                gpu_max: 1053000,
                cpu0_gov: "performance".into(),
                cpu4_gov: "performance".into(),
                cpu0_min: 1534000,
                cpu4_min: 1768000,
                cpu0_max: 1742000,
                cpu4_max: 2314000,
                warn_min: 455000,
                auto_bbr,
            },
        }
    }

    pub fn for_package(pkg: &str) -> Self {
        let custom_map = Self::load_custom_configs();
        if let Some(cfg) = custom_map.get(pkg) {
            let preset = Preset::from_str(&cfg.preset);
            return Self::build(pkg, preset, cfg.auto_bbr);
        }

        // Global override from the powercfg contract (Scene/upref-style modes).
        // Custom per-game configs still win over this.
        if let Ok(s) = fs::read_to_string(GLOBAL_PRESET_PATH) {
            let t = s.trim().to_uppercase();
            if !t.is_empty() {
                let bbr = Self::default_preset_for(pkg).1;
                return Self::build(pkg, Preset::from_str(&t), bbr);
            }
        }

        let (def_preset, def_bbr) = Self::default_preset_for(pkg);
        Self::build(pkg, def_preset, def_bbr)
    }

    pub fn summary(&self) -> String {
        format!(
            "{} • {} {}-{}M • CPU4 {:.2}-{:.2}G{}",
            self.preset,
            self.gpu_gov,
            self.gpu_min / 1000,
            self.gpu_max / 1000,
            self.cpu4_min as f64 / 1_000_000.0,
            self.cpu4_max as f64 / 1_000_000.0,
            if self.auto_bbr { " • BBR" } else { "" }
        )
    }

    /// Convert to the writable form the apply layer consumes.
    pub fn to_boost(&self, name: &str) -> crate::apply::BoostProfile {
        crate::apply::BoostProfile {
            name: name.to_string(),
            gpu_gov: self.gpu_gov.clone(),
            gpu_min: self.gpu_min,
            gpu_max: self.gpu_max,
            cpu0_gov: self.cpu0_gov.clone(),
            cpu4_gov: self.cpu4_gov.clone(),
            cpu0_min: self.cpu0_min,
            cpu4_min: self.cpu4_min,
            cpu0_max: self.cpu0_max,
            cpu4_max: self.cpu4_max,
        }
    }
}
