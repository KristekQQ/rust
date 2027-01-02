//! Live state belongs to this encounter. Definitions are resolved once when
//! the character is selected. Neither hand needs a catalog lookup per frame.
use super::super::loadout::Skill;
use glam::Vec3;

pub const BLADE_IMPACT_SECONDS: f32 = 0.45;

#[derive(Clone, Copy)]
pub enum SkillButton {
    A,
    B,
}

/// Read-only snapshot for the blade shader, HUD and restart policy.
#[derive(Clone, Copy, Default)]
pub struct BladeSkills {
    pub charged: bool,
    pub empowered: bool,
    pub slots: [Option<Skill>; 2],
    pub impact: Option<(Vec3, f32)>,
    pub restart_left: f64,
}

#[derive(Default)]
pub(crate) struct SkillState {
    active: [Option<Skill>; 2],
    pub(crate) impact: Option<(Vec3, f32)>,
    pub(crate) restart_left: f64,
}

impl SkillState {
    pub(crate) fn activate(&mut self, button: SkillButton, skill: Skill) -> bool {
        let slot = &mut self.active[button as usize];
        if slot.is_some() {
            return false;
        }
        *slot = Some(skill);
        true
    }

    pub(super) fn charged(&self) -> bool {
        self.active
            .iter()
            .any(|skill| matches!(skill, Some(Skill::NextHit { .. })))
    }

    pub(crate) fn snapshot(&self) -> BladeSkills {
        BladeSkills {
            charged: self.charged(),
            empowered: self
                .active
                .iter()
                .any(|slot| matches!(slot, Some(Skill::Permanent { .. } | Skill::Timed { .. }))),
            slots: self.active,
            impact: self.impact,
            restart_left: self.restart_left,
        }
    }

    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    pub(crate) fn restore(&mut self, previous: BladeSkills, definitions: [Skill; 2]) {
        for ((slot, before), definition) in
            self.active.iter_mut().zip(previous.slots).zip(definitions)
        {
            if matches!(definition, Skill::Permanent { .. }) && before == Some(definition) {
                *slot = before;
            }
        }
    }

    /// The two hands share charges. Only a confirmed melee hit enters here.
    /// Add flat bonuses first, then combine multipliers and round once.
    pub(crate) fn strike(&mut self, base: u32) -> u32 {
        let mut amount = base;
        let mut factor = 1.0_f64;
        for slot in &mut self.active {
            match *slot {
                Some(Skill::NextHit { bonus }) => {
                    amount = amount.saturating_add(bonus);
                    *slot = None;
                }
                Some(Skill::Permanent { multiplier } | Skill::Timed { multiplier, .. }) => {
                    factor *= f64::from(multiplier);
                }
                None => {}
            }
        }
        (f64::from(amount) * factor).ceil() as u32
    }

    pub(super) fn victory(&mut self) {
        for slot in &mut self.active {
            if !matches!(slot, Some(Skill::Permanent { .. })) {
                *slot = None;
            }
        }
        self.restart_left = 3.;
    }

    pub(crate) fn advance(&mut self, seconds: f32) {
        for slot in &mut self.active {
            if let Some(Skill::Timed { seconds: left, .. }) = slot {
                *left -= seconds;
                if *left <= 0.00001 {
                    *slot = None;
                }
            }
        }
        self.restart_left -= f64::from(seconds);
        if self.restart_left < 0.00001 {
            self.restart_left = 0.;
        }
        if let Some((point, age)) = self.impact {
            let age = age + seconds;
            self.impact = (age < BLADE_IMPACT_SECONDS).then_some((point, age));
        }
    }
}
