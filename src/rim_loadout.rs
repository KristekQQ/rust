use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Deserialize)]
#[serde(try_from = "Catalog")]
pub struct Loadout {
    pub character: String,
    pub weapon_id: String,
    pub hooks: Hooks,
    pub weapon: Weapon,
    pub skills: [Skill; 2],
}

impl Default for Loadout {
    fn default() -> Self {
        Self {
            character: "hunter".into(),
            weapon_id: "blade".into(),
            hooks: Hooks::default(),
            weapon: Weapon::default(),
            skills: [
                Skill::NextHit { bonus: 20 },
                Skill::Permanent { multiplier: 1.5 },
            ],
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, serde::Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Hooks {
    pub shot_mps: f32,
    pub return_mps: f32,
    pub wall_ratio: f32,
    pub acceleration_scale: f32,
    pub ramp_seconds: f32,
}

impl Default for Hooks {
    fn default() -> Self {
        Self {
            shot_mps: 232.,
            return_mps: 160.,
            wall_ratio: 3.,
            acceleration_scale: 0.67,
            ramp_seconds: 0.09,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Weapon {
    pub body: u32,
    pub dive: u32,
    pub critical: u32,
    pub dive_critical: u32,
    pub ranged: u32,
    pub ranged_critical: u32,
}

impl Default for Weapon {
    fn default() -> Self {
        Self {
            body: 10,
            dive: 24,
            critical: 55,
            dive_critical: 100,
            ranged: 4,
            ranged_critical: 25,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Skill {
    NextHit { bonus: u32 },
    Permanent { multiplier: f32 },
    Timed { multiplier: f32, seconds: f32 },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Catalog {
    active_character: String,
    characters: BTreeMap<String, Character>,
    hooks: BTreeMap<String, Hooks>,
    weapons: BTreeMap<String, Weapon>,
    skills: BTreeMap<String, Skill>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Character {
    hooks: String,
    weapon: String,
    skills: SkillSlots,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SkillSlots {
    a: String,
    b: String,
}

fn positive_finite(value: f32) -> bool {
    value.is_finite() && value > 0.
}

fn bounded_positive(value: f32, maximum: f32) -> bool {
    value > 0. && value <= maximum
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.trim() == id
}

impl TryFrom<Catalog> for Loadout {
    type Error = String;

    fn try_from(catalog: Catalog) -> Result<Self, Self::Error> {
        for (id, hooks) in &catalog.hooks {
            if !valid_id(id)
                || !bounded_positive(hooks.shot_mps, 10_000.)
                || !bounded_positive(hooks.return_mps, 10_000.)
                || !(hooks.wall_ratio > 1. && hooks.wall_ratio <= 8.)
                || !bounded_positive(hooks.acceleration_scale, 4.)
                || !bounded_positive(hooks.ramp_seconds, 60.)
            {
                return Err(format!("invalid hooks profile {id:?}"));
            }
        }
        for (id, weapon) in &catalog.weapons {
            let damage = [
                weapon.body,
                weapon.dive,
                weapon.critical,
                weapon.dive_critical,
                weapon.ranged,
                weapon.ranged_critical,
            ];
            if !valid_id(id) || damage.contains(&0) {
                return Err(format!("invalid weapon profile {id:?}"));
            }
        }
        for (id, skill) in &catalog.skills {
            let valid = match *skill {
                Skill::NextHit { bonus } => bonus > 0,
                Skill::Permanent { multiplier } => bounded_positive(multiplier, 100.),
                Skill::Timed {
                    multiplier,
                    seconds,
                } => bounded_positive(multiplier, 100.) && positive_finite(seconds),
            };
            if !valid_id(id) || !valid {
                return Err(format!("invalid skill profile {id:?}"));
            }
        }
        for (id, character) in &catalog.characters {
            if !valid_id(id) {
                return Err(format!("invalid character ID {id:?}"));
            }
            if !catalog.hooks.contains_key(&character.hooks) {
                return Err(format!(
                    "character {id:?} refers to unknown hooks {:?}",
                    character.hooks
                ));
            }
            if !catalog.weapons.contains_key(&character.weapon) {
                return Err(format!(
                    "character {id:?} refers to unknown weapon {:?}",
                    character.weapon
                ));
            }
            for (slot, skill_id) in [("A", &character.skills.a), ("B", &character.skills.b)] {
                if !catalog.skills.contains_key(skill_id) {
                    return Err(format!(
                        "character {id:?} slot {slot} refers to unknown skill {skill_id:?}"
                    ));
                }
            }
        }
        let character = catalog
            .characters
            .get(&catalog.active_character)
            .ok_or_else(|| format!("unknown activeCharacter {:?}", catalog.active_character))?;
        Ok(Self {
            character: catalog.active_character,
            weapon_id: character.weapon.clone(),
            hooks: catalog.hooks[&character.hooks],
            weapon: catalog.weapons[&character.weapon],
            skills: [
                catalog.skills[&character.skills.a],
                catalog.skills[&character.skills.b],
            ],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    const SAMPLE: &str = include_str!("../examples/thalassa/loadouts.json");

    #[test]
    fn selected_profile_uses_authored_values_instead_of_fallbacks() {
        let mut sample: Value = serde_json::from_str(SAMPLE).unwrap();
        sample["activeCharacter"] = json!("hunter");
        sample["hooks"]["standard"]["returnMps"] = json!(173.);
        sample["weapons"]["blade"]["dive"] = json!(31);
        sample["skills"]["charge"]["bonus"] = json!(9);
        let loadout: Loadout = serde_json::from_value(sample).unwrap();
        assert_eq!(loadout.character, "hunter");
        assert_eq!(loadout.hooks.return_mps, 173.);
        assert_eq!(loadout.weapon.dive, 31);
        assert_eq!(loadout.skills[0], Skill::NextHit { bonus: 9 });
    }

    #[test]
    fn selecting_another_character_resolves_the_same_skill_in_both_slots() {
        let mut sample: Value = serde_json::from_str(SAMPLE).unwrap();
        sample["activeCharacter"] = json!("vanguard");
        sample["characters"]["vanguard"]["skills"]["b"] = json!("surge");
        let loadout: Loadout = serde_json::from_value(sample).unwrap();
        assert_eq!(loadout.character, "vanguard");
        assert_eq!(loadout.weapon_id, "cleaver");
        assert_eq!(loadout.hooks.shot_mps, 210.);
        assert_eq!(loadout.weapon.body, 14);
        assert_eq!(
            loadout.skills,
            [Skill::Timed {
                multiplier: 2.,
                seconds: 6.
            }; 2]
        );
    }

    #[test]
    fn validates_selection_and_inactive_entries() {
        let sample: Value = serde_json::from_str(SAMPLE).unwrap();
        let mut changed = sample.clone();
        changed["activeCharacter"] = json!("missing");
        assert!(serde_json::from_value::<Loadout>(changed)
            .unwrap_err()
            .to_string()
            .contains("activeCharacter"));

        let mut changed = sample.clone();
        changed["characters"]["vanguard"]["skills"]["b"] = json!("missing");
        assert!(serde_json::from_value::<Loadout>(changed)
            .unwrap_err()
            .to_string()
            .contains("vanguard"));

        let mut changed = sample.clone();
        changed["hooks"]["heavy"]["wallRatio"] = json!(1.);
        assert!(serde_json::from_value::<Loadout>(changed)
            .unwrap_err()
            .to_string()
            .contains("heavy"));

        let mut changed = sample;
        changed["skills"]["surge"]["seconds"] = json!(-1.);
        assert!(serde_json::from_value::<Loadout>(changed)
            .unwrap_err()
            .to_string()
            .contains("surge"));
    }
}
