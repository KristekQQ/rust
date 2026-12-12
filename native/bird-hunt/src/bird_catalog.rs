//! Game tuning shared by native VR and the desktop WASM simulation.
use serde_json::Value;
use std::sync::OnceLock;

// Gameplay slot identities stay stable even if someone reorders the JSON keys.
const IDS: [&str; super::SPECIES] = ["blue", "duck", "cock", "green", "pistachio", "flight"];

fn catalog() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/birds.json")).expect("invalid birds.json")
    })
}

fn unsigned(obj: &Value, field: &str) -> u32 {
    obj[field]
        .as_u64()
        .and_then(|v| v.try_into().ok())
        .unwrap_or_else(|| panic!("expected unsigned integer for {field} in birds.json"))
}

fn bird(index: usize) -> &'static Value {
    &catalog()["birds"][IDS[index % IDS.len()]]
}

pub fn name(index: usize) -> &'static str {
    bird(index)["name"].as_str().expect("missing bird name")
}

pub fn species_points(index: usize) -> u32 {
    unsigned(bird(index), "base_points")
}

pub fn gold_multiplier() -> u32 {
    unsigned(&catalog()["gold_variant"], "point_multiplier")
}

pub fn base_points_at_depth(index: usize, depth: f32) -> u32 {
    let rules = &catalog()["scoring"];
    let threshold = |key: &str| rules[key].as_f64().expect("invalid depth in birds.json") as f32;
    let bonus = if depth >= threshold("far_depth_m") {
        unsigned(rules, "far_bonus_points")
    } else if depth >= threshold("medium_depth_m") {
        unsigned(rules, "medium_bonus_points")
    } else {
        0
    };
    species_points(index) + bonus
}

pub fn nutrition(index: usize, seed: u32) -> [f32; 4] {
    let species = bird(index);
    let weighing = &catalog()["weighing"];
    let min = unsigned(weighing, "variation_percent_min");
    let max = unsigned(weighing, "variation_percent_max");
    let percent = min + seed % (1 + max - min);
    let mass = (unsigned(species, "typical_weight_g") * percent + 50) / 100;
    let extra = if super::golden(index) {
        unsigned(&catalog()["gold_variant"], "extra_weight_g")
    } else {
        0
    };
    let grams = (mass + extra) as f32;
    let nutrient = |key: &str| {
        species["per_100_g"][key]
            .as_f64()
            .expect("invalid nutrient in birds.json") as f32
            * grams
            / 100.
    };
    [
        grams,
        nutrient("carbs_g"),
        nutrient("protein_g"),
        nutrient("fat_g"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn all_six_profiles_have_unique_base_awards_and_valid_composition() {
        let mut awards = BTreeSet::new();
        assert_eq!(catalog()["birds"].as_object().unwrap().len(), IDS.len());
        for i in 0..IDS.len() {
            assert!(!name(i).is_empty());
            assert!(species_points(i) > 0 && awards.insert(species_points(i)));
            for seed in [0, 10, 20] {
                let [mass, carbs, protein, fat] = nutrition(i, seed);
                assert!(mass > 0.);
                assert!([carbs, protein, fat]
                    .iter()
                    .all(|v| v.is_finite() && *v >= 0.));
                assert!(carbs + protein + fat <= mass);
            }
        }
    }
}
