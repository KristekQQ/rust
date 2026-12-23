/// Generic opt-in XR round timer, advanced once per platform frame.
#[derive(Clone, Copy)]
pub struct RoundClock {
    pub duration: f32,
    pub remaining: f32,
}
impl RoundClock {
    pub fn new(seconds: f32) -> Option<Self> {
        (seconds.is_finite() && (1.0..=3600.0).contains(&seconds)).then_some(Self {
            duration: seconds,
            remaining: seconds,
        })
    }
    pub fn advance(&mut self, dt: f32) {
        if dt.is_finite() && dt > 0.0 {
            self.remaining = (self.remaining - dt).max(0.0);
        }
    }
    pub fn finished(&self) -> bool {
        self.remaining <= 0.0
    }
}

pub const CAT_BOOST_MULTIPLIER: u64 = 2;
pub const CAT_BOOST_SECONDS: f32 = 20.0;

/// Guaranteed reward for each registered original cut in chain mode.
pub const CHAIN_HIT_POINTS: u64 = 10;

/// Pending bonus; guaranteed hit points are already in ComboScore::score.
#[derive(Clone, Debug)]
pub struct FruitChain {
    pub kind: String,
    pub count: u32,
    pub points: u32,
    /// Actual earned bonus; None retains nominal values for fixtures.
    pub earned_bonus: Option<u64>,
}
impl FruitChain {
    /// Total earned by the stored fruit: guaranteed hits and chain bonus.
    pub fn total_points(&self) -> u64 {
        u64::from(self.count)
            .saturating_mul(CHAIN_HIT_POINTS)
            .saturating_add(self.value())
    }
    pub fn value(&self) -> u64 {
        self.earned_bonus.unwrap_or_else(|| self.nominal_value())
    }
    fn nominal_value(&self) -> u64 {
        if self.count < 3 {
            return 0;
        }
        let n = u64::from(self.count);
        // The triangular factor fits u64 for every u32 count. Divide before
        // multiplying by points so only the final reward saturates.
        ((n - 2) * (n - 1) / 2).saturating_mul(u64::from(self.points))
    }
}

/// Optional object-tagged scoring. Only original targets can award points;
/// fragments never inherit a target registration.
#[derive(Default)]
pub struct ComboScore {
    pub enabled: bool,
    pub chain_mode: bool,
    pub chains: [Option<FruitChain>; 2],
    pub rejected: u32,
    pub last_lost_bonus: u64,
    pub score: u64,
    pub triples: u32,
    pub streak: u32,
    pub kind: String,
    pub targets: std::collections::BTreeMap<u32, (String, u32, bool)>,
    cat_wild_remaining: f32,
    streak_points: u32,
    display_kind: String,
    display_count: u32,
    chain_wild: [bool; 2],
    last_chain_total: u64,
    chain_limit: Option<u32>,
    boost_chain_bonus: bool,
    boost_rows: Option<[(String, u32); 2]>,
    // Only games with dedicated boost rows lock the drink to each launch.
    boosted_targets: Vec<u32>,
    last_hit_tier: u32,
    last_hit_gains: [u64; 2],
    // Relative creation order: 0 = vacant, 1 = older, 2 = newer.
    // Bounded ranks avoid counter overflow during arbitrarily long rounds.
    chain_age: [u8; 2],
}
impl ComboScore {
    /// After drinking, boost awards for twenty seconds of round time.
    pub fn activate_cat_wild(&mut self) {
        if self.cat_wild_remaining <= 0.0 {
            self.cat_wild_remaining = CAT_BOOST_SECONDS;
        }
    }
    pub fn advance_cat_wild(&mut self, dt: f32) {
        if dt.is_finite() && dt > 0.0 {
            self.cat_wild_remaining = (self.cat_wild_remaining - dt).max(0.0);
        }
    }
    fn xp_multiplier(&self) -> u64 {
        if self.cat_wild_remaining > 0. {
            CAT_BOOST_MULTIPLIER
        } else {
            1
        }
    }
    pub fn cat_wild_remaining(&self) -> f32 {
        self.cat_wild_remaining
    }

    /// Independent bonuses never enter or alter fruit chains. The live sprite
    /// controller consumes each target once before passing its reward here.
    pub fn award_round_bonus(&mut self, round: Option<RoundClock>, points: u32) -> u64 {
        if !round.is_some_and(|round| !round.finished()) {
            return 0;
        }
        let before = self.score;
        let multiplier = self.xp_multiplier();
        self.score = self.score.saturating_add(u64::from(points) * multiplier);
        self.score - before
    }
    pub fn register(&mut self, id: u32, kind: &str, points: u32, wild: bool) -> bool {
        if kind.is_empty()
            || kind.len() > 16
            || !kind.bytes().all(|c| c.is_ascii_alphanumeric() || c == b' ')
            || !(1..=1_000_000).contains(&points)
            || self
                .targets
                .values()
                .any(|(k, p, _)| k == kind && *p != points)
        {
            return false;
        }
        self.enabled = true;
        self.targets.insert(id, (kind.into(), points, wild));
        if self.boost_rows.is_some() {
            self.boosted_targets
                .retain(|&target| target != id && self.targets.contains_key(&target));
            if self.cat_wild_remaining > 0. {
                self.boosted_targets.push(id);
            }
        }
        true
    }
    /// Artwork and payout must agree even if the drink begins or ends mid-flight.
    pub fn target_boosted(&self, id: u32) -> bool {
        if self.boost_rows.is_some() {
            self.boosted_targets.contains(&id) && self.targets.contains_key(&id)
        } else {
            self.cat_wild_remaining > 0.
        }
    }
    pub fn retain_targets(&mut self, mut live: impl FnMut(u32) -> bool) {
        self.targets.retain(|&id, _| live(id));
        self.boosted_targets
            .retain(|id| self.targets.contains_key(id));
    }
    pub fn reset(&mut self) {
        *self = Self {
            enabled: self.enabled,
            chain_mode: self.chain_mode,
            chain_limit: self.chain_limit,
            boost_chain_bonus: self.boost_chain_bonus,
            boost_rows: self.boost_rows.take(),
            targets: std::mem::take(&mut self.targets),
            ..Self::default()
        };
    }
    /// Optional per-row auto-bank. Unconfigured games keep open-ended chains.
    pub fn set_chain_limit(&mut self, limit: u32) {
        self.chain_limit = (limit > 0).then_some(limit);
    }
    /// Opt in to line bonuses in addition to the drink's guaranteed payout.
    pub fn set_boost_chain_bonus(&mut self, enabled: bool) {
        self.boost_chain_bonus = enabled;
    }
    /// Use fixed symbols and prices for both rows on each boosted cut.
    /// Existing rows keep their progress and adopt these symbols on the cut.
    pub fn set_boost_rows(&mut self, rows: [(&str, u32); 2]) {
        self.boost_rows = Some(rows.map(|(kind, points)| (kind.into(), points)));
        self.set_boost_chain_bonus(true);
    }
    /// Highest row count reached by this hit, including rows banked immediately.
    pub fn last_hit_tier(&self) -> u32 {
        self.last_hit_tier
    }
    /// Actual score credited per row before a full row is cleared.
    pub fn last_hit_gains(&self) -> [u64; 2] {
        self.last_hit_gains
    }
    pub fn set_chain_mode(&mut self, enabled: bool) {
        if self.chain_mode == enabled {
            return;
        }
        self.chain_mode = enabled;
        self.reset();
    }
    /// Consume an original target once. A third ordinary kind replaces the
    /// oldest chain; its previously earned reward remains in the score.
    pub fn hit_chain(&mut self, id: u32) -> Option<bool> {
        self.last_hit_tier = 0;
        self.last_hit_gains = [0; 2];
        let boosted = self.target_boosted(id);
        let (kind, points, wild) = self.targets.remove(&id)?;
        self.last_lost_bonus = 0;
        if boosted {
            self.boosted_targets.retain(|&target| target != id);
            // credit_chain always adds its guaranteed ten. Store the remainder
            // on each stock, including the boosted part of that guaranteed hit.
            let multiplier = CAT_BOOST_MULTIPLIER;
            for index in 0..self.chains.len() {
                let (kind, points, wild) = self.boost_rows.as_ref().map_or_else(
                    || (kind.clone(), points, true),
                    |rows| (rows[index].0.clone(), rows[index].1, false),
                );
                let per_stock = (CHAIN_HIT_POINTS + u64::from(points)) * multiplier;
                self.credit_chain(
                    index,
                    kind,
                    points,
                    wild,
                    Some(per_stock - CHAIN_HIT_POINTS),
                );
            }
            return Some(true);
        }
        let slot = if wild {
            self.chains
                .iter()
                .enumerate()
                .filter_map(|(index, chain)| chain.as_ref().map(|c| (index, c.count)))
                .min_by_key(|&(index, count)| (count, index))
                .map(|(index, _)| index)
                .or(Some(0))
        } else {
            self.chains
                .iter()
                .position(|chain| chain.as_ref().is_some_and(|c| c.kind == kind))
                .or_else(|| {
                    self.chain_wild
                        .iter()
                        .enumerate()
                        .position(|(index, wild)| *wild && self.chains[index].is_some())
                })
                .or_else(|| self.chains.iter().position(Option::is_none))
                .or_else(|| (0..self.chains.len()).min_by_key(|&index| self.chain_age[index]))
        };
        let index = slot?;
        self.credit_chain(index, kind, points, wild, None);
        Some(true)
    }
    fn credit_chain(
        &mut self,
        index: usize,
        kind: String,
        points: u32,
        wild: bool,
        fixed_bonus: Option<u64>,
    ) {
        let before = self.score;
        self.score = self.score.saturating_add(CHAIN_HIT_POINTS);
        let relabel = !wild && (self.chain_wild[index] || fixed_bonus.is_some());
        if !wild
            && !relabel
            && self.chains[index]
                .as_ref()
                .is_some_and(|chain| chain.kind != kind)
        {
            // Chain growth is credited immediately, so replacing its display
            // row cannot remove points already earned.
            self.last_lost_bonus = 0;
            self.chains[index] = None;
        }
        let earned_bonus = self.chain_bonus_points(index);
        let old_value = self.chains[index]
            .as_ref()
            .map_or(0, FruitChain::nominal_value);
        let old_count = self.chains[index].as_ref().map_or(0, |chain| chain.count);
        if let Some(chain) = self.chains[index].as_mut() {
            if relabel {
                chain.kind = kind;
                chain.points = points;
                self.chain_wild[index] = false;
            }
            chain.count = chain.count.saturating_add(1);
        } else {
            let other = 1 - index;
            self.chain_age[other] = u8::from(self.chains[other].is_some());
            self.chain_age[index] = 2;
            self.chains[index] = Some(FruitChain {
                earned_bonus: None,
                kind: if wild && self.boost_rows.is_none() {
                    "ZOLIK".into()
                } else {
                    kind
                },
                count: 1,
                points,
            });
            self.chain_wild[index] = wild;
        }
        let chain = self.chains[index]
            .as_ref()
            .expect("chain was inserted or grown");
        let new_value = chain.nominal_value();
        let new_count = chain.count;
        self.last_hit_tier = self.last_hit_tier.max(new_count);
        // Price only this new step. A wild row can later adopt a different
        // fruit, which must not change the price of earlier boosted hits.
        let bonus = match fixed_bonus {
            Some(base) if self.boost_chain_bonus => {
                let step = u64::from(new_count.saturating_sub(2))
                    .saturating_mul(u64::from(points))
                    .saturating_mul(CAT_BOOST_MULTIPLIER);
                base.saturating_add(step)
            }
            Some(base) => base,
            None => new_value.saturating_sub(old_value),
        };
        self.chains[index].as_mut().unwrap().earned_bonus =
            Some(earned_bonus.saturating_add(bonus));
        self.score = self.score.saturating_add(bonus);
        self.last_hit_gains[index] = self.score - before;
        let new_triples = new_count / 3;
        self.triples = self
            .triples
            .saturating_add(new_triples.saturating_sub(old_count / 3));
        // Preserve the payout for cut feedback even after clearing this slot.
        self.last_chain_total = self.chain_total_points(index);
        if self.chain_limit.is_some_and(|limit| new_count >= limit) {
            self.bank_chain(index);
        }
    }
    pub fn chain_bonus_points(&self, index: usize) -> u64 {
        self.chains
            .get(index)
            .and_then(Option::as_ref)
            .map_or(0, |chain| chain.value())
    }
    pub fn chain_total_points(&self, index: usize) -> u64 {
        self.chains
            .get(index)
            .and_then(Option::as_ref)
            .map_or(0, |chain| {
                u64::from(chain.count)
                    .saturating_mul(CHAIN_HIT_POINTS)
                    .saturating_add(self.chain_bonus_points(index))
            })
    }
    pub fn last_chain_total_points(&self) -> u64 {
        self.last_chain_total
    }
    pub fn bank_chain(&mut self, index: usize) -> Option<u64> {
        self.chains.get(index)?.as_ref()?;
        let bonus = self.chain_bonus_points(index);
        self.chains[index] = None;
        self.chain_wild[index] = false;
        self.chain_age[index] = 0;
        Some(bonus)
    }
    pub fn pending_bonus(&self) -> u64 {
        (0..self.chains.len()).fold(0_u64, |sum, index| {
            sum.saturating_add(self.chain_bonus_points(index))
        })
    }
    pub fn bank_all(&mut self) -> u64 {
        (0..self.chains.len()).fold(0_u64, |total, index| {
            total.saturating_add(self.bank_chain(index).unwrap_or(0))
        })
    }
    /// Kind and number of matching icons to highlight in the combo display.
    /// The completed triple remains visible until the next registered hit.
    pub fn display_progress(&self) -> (&str, u32) {
        (&self.display_kind, self.display_count)
    }
    pub fn hit(&mut self, id: u32) {
        self.hit_event(id);
    }
    pub fn hit_event(&mut self, id: u32) -> Option<ComboEvent> {
        let (kind, points, wild) = self.targets.remove(&id)?;
        let previous = (self.display_kind.clone(), self.streak);
        let mismatch = !wild && !self.kind.is_empty() && self.kind != kind;
        if self.streak == 0 {
            self.display_kind = kind.clone();
            self.display_count = 0;
        }
        if !wild {
            if !self.kind.is_empty() && self.kind != kind {
                self.streak = 0;
            }
            self.kind = kind;
            self.display_kind = self.kind.clone();
            self.streak_points = points;
        } else if self.kind.is_empty() {
            // Until ordinary fruit fixes the kind, an all-wild triple uses
            // the wildcard target's configured reward.
            self.streak_points = points;
        }
        self.streak += 1;
        self.display_count = self.streak;
        let completed = self.streak == 3;
        let award = self
            .streak_points
            .saturating_mul(self.xp_multiplier() as u32);
        if completed {
            self.score = self.score.saturating_add(u64::from(award));
            self.triples = self.triples.saturating_add(1);
            self.display_count = 3;
            if !self.kind.is_empty() {
                self.display_kind = self.kind.clone();
            }
            self.streak = 0;
            self.kind.clear();
            self.streak_points = 0;
        }
        Some(ComboEvent {
            failed: mismatch.then_some(previous),
            kind: self.display_kind.clone(),
            count: self.display_count,
            success: completed,
            points: if completed { award } else { 0 },
        })
    }
}
#[derive(Debug)]
pub struct ComboEvent {
    pub failed: Option<(String, u32)>,
    pub kind: String,
    pub count: u32,
    pub success: bool,
    pub points: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cat_wild_credits_equal_new_values_without_repricing_old_chains() {
        let mut score = ComboScore::default();
        for id in 0..5 {
            chain_hit(&mut score, id, "A", 10, false);
        }
        chain_hit(&mut score, 10, "B", 100, false);
        // An ordinary WILD earned before drinking stays at its original value.
        chain_hit(&mut score, 11, "GIFT", 25, true);
        let before = [score.chain_total_points(0), score.chain_total_points(1)];
        let score_before = score.score;
        score.activate_cat_wild();
        chain_hit(&mut score, 12, "C", 35, false);
        assert_eq!(score.score, score_before + 180);
        for (index, earlier_points) in before.into_iter().enumerate() {
            assert_eq!(score.chain_total_points(index), earlier_points + 90);
        }
        assert_eq!(score.chains[0].as_ref().unwrap().kind, "A");
        assert_eq!(score.chains[1].as_ref().unwrap().kind, "B");
        assert_eq!(score.hit_chain(12), None);
        let before_bonus = score.chains[0].as_ref().unwrap().value();
        score.advance_cat_wild(20.0);
        chain_hit(&mut score, 13, "A", 10, false);
        assert_eq!(score.chains[0].as_ref().unwrap().value(), before_bonus + 50);
        let before_bank = score.score;
        let pending = score.pending_bonus();
        assert_eq!(score.bank_all(), pending);
        assert_eq!(score.bank_all(), 0);
        assert_eq!(score.score, before_bank);
    }
    #[test]
    fn cat_wild_empty_slots_banking_expiry_and_birds_are_independent() {
        let mut score = ComboScore::default();
        score.activate_cat_wild();
        chain_hit(&mut score, 1, "A", 30, false);
        assert_eq!(score.score, 160);
        for chain in score.chains.iter().flatten() {
            assert_eq!(
                (
                    &*chain.kind,
                    chain.count,
                    chain.value(),
                    chain.total_points()
                ),
                ("ZOLIK", 1, 70, 80)
            );
        }
        assert_eq!(score.bank_chain(0), Some(70));
        chain_hit(&mut score, 2, "B", 50, true);
        assert_eq!(score.chain_total_points(0), 120);
        assert_eq!(score.chain_total_points(1), 200);
        let before = score.score;
        assert_eq!(score.award_round_bonus(RoundClock::new(60.0), 77), 154);
        assert_eq!(score.score, before + 154);
        score.advance_cat_wild(19.0);
        score.activate_cat_wild();
        assert_eq!(score.cat_wild_remaining(), 1.0);
        for dt in [f32::NAN, f32::INFINITY, -1.0, 0.0] {
            score.advance_cat_wild(dt);
        }
        assert_eq!(score.cat_wild_remaining(), 1.0);
        score.advance_cat_wild(2.0);
        assert_eq!(score.cat_wild_remaining(), 0.0);
        assert_eq!(
            score.award_round_bonus(RoundClock::new(60.0), 77),
            77,
            "ordinary bird scoring returns after boost expires"
        );
        chain_hit(&mut score, 3, "C", 70, false);
        assert_eq!(score.chains[0].as_ref().unwrap().kind, "C");
        assert_eq!(score.chain_total_points(0), 130);
        assert_eq!(score.chain_total_points(1), 200);
        score.activate_cat_wild();
        score.reset();
        assert_eq!(score.cat_wild_remaining(), 0.0);
        assert_eq!(score.score, 0);
        assert_eq!(score.pending_bonus(), 0);
    }
    #[test]
    fn cat_wild_rewards_saturate_without_overflow() {
        let mut score = ComboScore::default();
        score.activate_cat_wild();
        chain_hit(&mut score, 1, "A", 10, false);
        score.score = u64::MAX - 1;
        score.chains[0].as_mut().unwrap().earned_bonus = Some(u64::MAX - 1);
        chain_hit(&mut score, 2, "A", 10, false);
        assert_eq!(score.score, u64::MAX);
        assert_eq!(score.chains[0].as_ref().unwrap().value(), u64::MAX);
        assert_eq!(score.pending_bonus(), u64::MAX);
        assert_eq!(score.bank_all(), u64::MAX);
    }
    #[test]
    fn independent_bonus_requires_live_round_and_preserves_fruit_chains() {
        let mut score = ComboScore::default();
        score.set_chain_mode(true);
        chain_hit(&mut score, 7, "APPLE", 20, false);
        let before = score.score;
        let live = RoundClock::new(60.).unwrap();
        assert_eq!(score.award_round_bonus(None, 1000), 0);
        let mut finished = live;
        finished.advance(60.);
        assert_eq!(score.award_round_bonus(Some(finished), 1000), 0);
        assert_eq!(score.score, before);
        assert_eq!(score.award_round_bonus(Some(live), 1000), 1000);
        assert_eq!(score.score, before + 1000);
        assert_eq!(score.chains[0].as_ref().unwrap().count, 1);
        assert_eq!(score.chains[0].as_ref().unwrap().kind, "APPLE");
        assert_eq!(score.triples, 0);
        assert!(score.targets.is_empty());
        score.score = u64::MAX - 5;
        assert_eq!(score.award_round_bonus(Some(live), 1000), 5);
        assert_eq!(score.score, u64::MAX);
        score.reset();
        assert_eq!(score.score, 0);
    }
    fn chain_hit(score: &mut ComboScore, id: u32, kind: &str, points: u32, wild: bool) -> bool {
        assert!(score.register(id, kind, points, wild));
        score.hit_chain(id).unwrap()
    }
    #[test]
    fn growing_chains_are_independent_and_credit_bonus_growth_immediately() {
        let mut score = ComboScore::default();
        score.set_chain_mode(true);
        for id in 0..5 {
            assert!(chain_hit(&mut score, id, "CHERRY", 10, false));
            if id < 4 {
                assert!(chain_hit(&mut score, id + 10, "MELON", 100, false));
            }
        }
        assert_eq!(score.score, 450);
        assert_eq!(score.triples, 2);
        assert_eq!(score.chains[0].as_ref().unwrap().count, 5);
        assert_eq!(score.chains[1].as_ref().unwrap().count, 4);
        assert_eq!(score.bank_chain(0), Some(60));
        assert_eq!(score.bank_chain(1), Some(300));
        assert_eq!((score.score, score.triples), (450, 2));
        assert_eq!(score.bank_all(), 0);
        assert_eq!(score.bank_chain(2), None);
        assert_eq!(score.hit_chain(0), None);
        assert_eq!(score.hit_chain(999), None);
    }
    #[test]
    fn chain_bonus_is_credited_on_each_hit_and_banking_never_repeats_it() {
        let mut score = ComboScore::default();
        score.set_chain_mode(true);
        for (id, expected_score, expected_triples) in
            [(1, 10, 0), (2, 20, 0), (3, 40, 1), (4, 70, 1), (5, 110, 1)]
        {
            chain_hit(&mut score, id, "A", 10, false);
            assert_eq!(
                (score.score, score.triples),
                (expected_score, expected_triples)
            );
            assert_eq!(score.last_chain_total_points(), expected_score);
        }
        assert_eq!(score.bank_chain(0), Some(60));
        assert_eq!((score.score, score.triples), (110, 1));
        assert_eq!(score.bank_all(), 0);
        assert_eq!((score.score, score.triples), (110, 1));
    }
    #[test]
    fn third_kind_replaces_oldest_creation_without_refreshing_on_matches() {
        let mut score = ComboScore::default();
        chain_hit(&mut score, 1, "A", 10, false);
        chain_hit(&mut score, 2, "B", 20, false);
        chain_hit(&mut score, 3, "A", 10, false);
        assert!(chain_hit(&mut score, 4, "C", 30, false));
        assert_eq!(score.rejected, 0);
        assert_eq!(score.hit_chain(4), None);
        assert_eq!(score.chains[0].as_ref().unwrap().kind, "C");
        assert_eq!(score.chains[0].as_ref().unwrap().count, 1);
        assert_eq!(score.chains[1].as_ref().unwrap().count, 1);
        chain_hit(&mut score, 5, "B", 20, false);
        assert!(chain_hit(&mut score, 6, "D", 40, false));
        assert_eq!(score.chains[0].as_ref().unwrap().kind, "C");
        assert_eq!(score.chains[1].as_ref().unwrap().kind, "D");
        assert_eq!(score.chains[1].as_ref().unwrap().count, 1);
    }
    #[test]
    fn replacement_preserves_earned_rewards_and_banking_refill_has_new_creation_age() {
        let mut score = ComboScore::default();
        for id in 0..3 {
            chain_hit(&mut score, id, "A", 10, false);
        }
        chain_hit(&mut score, 3, "B", 20, false);
        assert_eq!(score.chains[0].as_ref().unwrap().value(), 10);
        chain_hit(&mut score, 4, "C", 30, false);
        assert_eq!((score.score, score.triples), (60, 1));
        assert_eq!(score.last_chain_total_points(), 10);
        assert_eq!(score.bank_chain(0), Some(0));
        assert_eq!(score.chain_age[0], 0);
        chain_hit(&mut score, 5, "D", 40, false);
        chain_hit(&mut score, 6, "E", 50, false);
        assert_eq!(score.chains[0].as_ref().unwrap().kind, "D");
        assert_eq!(score.chains[1].as_ref().unwrap().kind, "E");
        assert_eq!(score.bank_all(), 0);
        assert_eq!(score.chain_age, [0, 0]);
        // Refilling slot 1 while slot 0 remains makes slot 0 the oldest.
        chain_hit(&mut score, 7, "A", 10, false);
        chain_hit(&mut score, 8, "B", 20, false);
        score.bank_chain(1);
        chain_hit(&mut score, 9, "C", 30, false);
        chain_hit(&mut score, 10, "D", 40, false);
        assert_eq!(score.chains[0].as_ref().unwrap().kind, "D");
        assert_eq!(score.chains[1].as_ref().unwrap().kind, "C");
    }
    #[test]
    fn wildcard_adoption_and_same_mode_keep_creation_age_until_reset() {
        let mut score = ComboScore::default();
        score.set_chain_mode(true);
        chain_hit(&mut score, 1, "WILD", 120, true);
        chain_hit(&mut score, 2, "A", 10, false);
        chain_hit(&mut score, 3, "B", 20, false);
        chain_hit(&mut score, 4, "WILD", 120, true);
        score.set_chain_mode(true);
        assert_eq!(score.chains[0].as_ref().unwrap().count, 2);
        assert_eq!(score.chains[1].as_ref().unwrap().count, 2);
        chain_hit(&mut score, 5, "C", 30, false);
        assert_eq!(score.chains[0].as_ref().unwrap().kind, "C");
        assert_eq!(score.chains[1].as_ref().unwrap().kind, "B");
        score.reset();
        assert_eq!(score.chain_age, [0, 0]);
        chain_hit(&mut score, 6, "D", 40, false);
        chain_hit(&mut score, 7, "E", 50, false);
        chain_hit(&mut score, 8, "F", 60, false);
        assert_eq!(score.chains[0].as_ref().unwrap().kind, "F");
        assert_eq!(score.chains[1].as_ref().unwrap().kind, "E");
    }
    #[test]
    fn chain_wildcards_choose_shortest_then_adopt_ordinary_kind() {
        let mut score = ComboScore::default();
        chain_hit(&mut score, 1, "WILD", 120, true);
        chain_hit(&mut score, 2, "WILD", 120, true);
        assert_eq!(score.chains[0].as_ref().unwrap().kind, "ZOLIK");
        chain_hit(&mut score, 3, "A", 10, false);
        assert_eq!(score.chains[0].as_ref().unwrap().kind, "A");
        assert_eq!(score.chains[0].as_ref().unwrap().value(), 10);
        chain_hit(&mut score, 4, "B", 20, false);
        chain_hit(&mut score, 5, "WILD", 120, true);
        chain_hit(&mut score, 6, "WILD", 120, true);
        // At a tie, slot zero wins deterministically.
        chain_hit(&mut score, 7, "WILD", 120, true);
        assert_eq!(score.chains[0].as_ref().unwrap().count, 4);
        assert_eq!(score.chains[1].as_ref().unwrap().count, 3);
        assert_eq!(score.bank_all(), 50);
        chain_hit(&mut score, 8, "WILD", 120, true);
        chain_hit(&mut score, 9, "WILD", 120, true);
        chain_hit(&mut score, 10, "WILD", 120, true);
        assert_eq!(score.bank_all(), 120);
    }
    #[test]
    fn chain_reset_mode_and_end_banking_are_idempotent_and_saturating() {
        let mut score = ComboScore::default();
        score.set_chain_mode(true);
        assert!(score.register(50, "A", 10, false));
        for id in 0..3 {
            chain_hit(&mut score, id, "A", 10, false);
        }
        assert_eq!(score.bank_all(), 10);
        assert_eq!(score.bank_all(), 0);
        assert_eq!(score.score, 40);
        score.reset();
        assert!(score.chain_mode && score.enabled && score.targets.contains_key(&50));
        assert!(score.chains.iter().all(Option::is_none));
        assert_eq!((score.score, score.triples, score.rejected), (0, 0, 0));
        let maximal = FruitChain {
            earned_bonus: None,
            kind: "A".into(),
            count: u32::MAX,
            points: u32::MAX,
        };
        assert_eq!(maximal.value(), u64::MAX);
        score.chains = [Some(maximal.clone()), Some(maximal)];
        assert_eq!(score.pending_bonus(), u64::MAX);
        score.score = 1;
        score.triples = u32::MAX;
        assert_eq!(score.bank_all(), u64::MAX);
        assert_eq!((score.score, score.triples), (1, u32::MAX));
        assert_eq!(score.pending_bonus(), 0);
        score.set_chain_mode(false);
        assert!(!score.chain_mode);
        assert_eq!(score.score, 0);
        assert!(score.targets.contains_key(&50));
    }
    #[test]
    fn guaranteed_hits_survive_short_banks_eviction_and_duplicate_fragments() {
        let mut score = ComboScore::default();
        score.set_chain_mode(true);
        chain_hit(&mut score, 1, "A", 120, false);
        assert_eq!(score.score, 10);
        assert_eq!(score.bank_chain(0), Some(0));
        assert_eq!(score.score, 10);
        for id in 2..=6 {
            chain_hit(&mut score, id, "A", 120, false);
        }
        chain_hit(&mut score, 7, "B", 20, false);
        chain_hit(&mut score, 8, "C", 30, false);
        assert_eq!(score.last_lost_bonus, 0);
        assert_eq!(score.score, 800);
        assert_eq!(score.hit_chain(8), None);
        assert_eq!(score.hit_chain(99), None);
        assert_eq!(score.score, 800);
        assert_eq!(score.bank_all(), 0);
        chain_hit(&mut score, 9, "WILD", 120, true);
        assert_eq!(score.last_lost_bonus, 0);
        assert_eq!(score.score, 810);
        score.score = u64::MAX - 5;
        chain_hit(&mut score, 10, "WILD", 120, true);
        assert_eq!(score.score, u64::MAX);
    }
    #[test]
    fn saving_a_long_chain_beats_two_safe_triples_but_every_player_gets_hits() {
        let mut long = ComboScore::default();
        let mut safe = ComboScore::default();
        let mut beginner = ComboScore::default();
        for id in 0..6 {
            chain_hit(&mut long, id, "A", 10, false);
            chain_hit(&mut safe, id, "A", 10, false);
            if id % 3 == 2 {
                safe.bank_chain(0);
            }
            chain_hit(&mut beginner, id, &format!("K{id}"), 10, false);
        }
        long.bank_all();
        beginner.bank_all();
        assert_eq!((long.score, safe.score, beginner.score), (160, 80, 60));
    }
    #[test]
    fn five_symbol_rollover_preserves_every_hit_and_the_other_chain() {
        let mut score = ComboScore::default();
        score.set_chain_limit(5);
        score.reset();
        chain_hit(&mut score, 0, "B", 20, false);
        for id in 1..=7 {
            chain_hit(&mut score, id, "A", 10, false);
            if id == 5 {
                assert!(score.chains[1].is_none());
                assert_eq!(score.last_chain_total_points(), 110);
            }
        }
        assert_eq!(score.chains[0].as_ref().unwrap().count, 1);
        assert_eq!(score.chains[1].as_ref().unwrap().count, 2);
        assert_eq!(score.score, 140);
        assert_eq!(score.bank_all(), 0);
    }
    #[test]
    fn boosted_line_steps_are_paid_once_per_row_and_restart_at_five() {
        let mut score = ComboScore::default();
        score.set_chain_limit(5);
        score.set_boost_chain_bonus(true);
        score.reset();
        score.activate_cat_wild();
        for (i, (kind, tier, gain)) in [
            ("A", 1, 120),
            ("B", 2, 120),
            ("C", 3, 200),
            ("D", 4, 280),
            ("W", 5, 360),
            ("F", 1, 120),
            ("G", 2, 120),
        ]
        .into_iter()
        .enumerate()
        {
            let before = score.score;
            chain_hit(&mut score, i as u32, kind, 20, kind == "W");
            assert_eq!(score.score - before, gain);
            assert_eq!(score.last_hit_tier(), tier);
            assert_eq!(score.last_hit_gains(), [gain / 2; 2]);
            for row in &score.chains {
                assert_eq!(row.as_ref().map_or(0, |c| c.count), tier % 5);
            }
            assert_eq!(score.hit_chain(i as u32), None);
            assert_eq!(score.score - before, gain);
        }
    }

    #[test]
    fn boosted_hit_banks_only_full_row_and_never_reprices_old_hits() {
        let mut score = ComboScore::default();
        score.set_chain_limit(5);
        score.set_boost_chain_bonus(true);
        for id in 0..4 {
            chain_hit(&mut score, id, "A", 10, false);
        }
        chain_hit(&mut score, 4, "B", 40, false);
        let before = score.score;
        score.activate_cat_wild();
        chain_hit(&mut score, 5, "C", 20, false);
        assert_eq!(score.score - before, 180 + 60);
        assert_eq!(score.last_hit_gains(), [180, 60]);
        assert!(score.chains[0].is_none());
        assert_eq!(score.chain_total_points(1), 70);
        score.advance_cat_wild(20.);
        let at_expiry = score.score;
        chain_hit(&mut score, 6, "B", 40, false);
        assert_eq!(score.score - at_expiry, 50);
        assert_eq!(score.chain_total_points(1), 120);
    }

    #[test]
    fn boost_follows_launch_across_both_time_boundaries() {
        let mut score = ComboScore::default();
        score.set_boost_rows([("MELOUN", 120), ("HROZNY", 100)]);
        assert!(score.register(1, "TRESEN", 10, false));
        score.activate_cat_wild();
        assert!(score.register(2, "TRESEN", 10, false));
        assert!(score.register(3, "TRESEN", 10, false));
        assert!(!score.target_boosted(1));
        assert_eq!(score.hit_chain(1), Some(true));
        assert_eq!(score.last_hit_gains(), [10, 0]);
        assert_eq!(score.hit_chain(2), Some(true));
        assert_eq!(score.last_hit_gains(), [260, 220]);
        score.advance_cat_wild(CAT_BOOST_SECONDS);
        assert!(score.target_boosted(3));
        assert_eq!(score.hit_chain(3), Some(true));
        assert_eq!(score.last_hit_gains(), [500, 220]);
        assert!(!score.target_boosted(3));
        assert!(score.register(4, "HROZNY", 100, false));
        assert_eq!(score.hit_chain(4), Some(true));
        assert_eq!(score.last_hit_gains(), [0, 110]);
        score.activate_cat_wild();
        assert!(score.register(5, "TRESEN", 10, false));
        score.retain_targets(|_| false);
        assert!(score.boosted_targets.is_empty());
    }

    #[test]
    fn configured_boost_rows_price_every_cut_and_roll_over_at_five() {
        let mut score = ComboScore::default();
        score.set_chain_limit(5);
        score.set_boost_rows([("MELOUN", 120), ("HROZNY", 100)]);
        score.reset();
        score.activate_cat_wild();

        for (id, (kind, tier, gains)) in [
            ("JABLKO", 1, [260, 220]),
            ("SVESTKA", 2, [260, 220]),
            ("JABLKO", 3, [500, 420]),
            ("SVESTKA", 4, [740, 620]),
            ("ZOLIK", 5, [980, 820]),
            ("JABLKO", 1, [260, 220]),
        ]
        .into_iter()
        .enumerate()
        {
            let before = score.score;
            chain_hit(&mut score, id as u32, kind, 50, kind == "ZOLIK");
            assert_eq!(score.last_hit_gains(), gains);
            assert_eq!(score.last_hit_tier(), tier);
            assert_eq!(score.score - before, gains[0] + gains[1]);
            if tier == 5 {
                assert!(score.chains.iter().all(Option::is_none));
            } else {
                for (row, (kind, points)) in
                    score.chains.iter().zip([("MELOUN", 120), ("HROZNY", 100)])
                {
                    let row = row.as_ref().unwrap();
                    assert_eq!(
                        (row.kind.as_str(), row.count, row.points),
                        (kind, tier, points)
                    );
                }
            }
            assert_eq!(score.hit_chain(id as u32), None);
            assert_eq!(score.score - before, gains[0] + gains[1]);
        }
    }

    #[test]
    fn configured_natural_wild_shows_its_fruit_and_still_adopts_an_ordinary_kind() {
        let mut score = ComboScore::default();
        score.set_boost_rows([("MELOUN", 120), ("HROZNY", 100)]);
        chain_hit(&mut score, 1, "MELOUN", 120, true);
        let row = score.chains[0].as_ref().unwrap();
        assert_eq!(
            (row.kind.as_str(), row.count, row.points),
            ("MELOUN", 1, 120)
        );
        assert_eq!(score.score, 10);

        chain_hit(&mut score, 2, "HRUSKA", 60, false);
        let row = score.chains[0].as_ref().unwrap();
        assert_eq!(
            (row.kind.as_str(), row.count, row.points),
            ("HRUSKA", 2, 60)
        );
        assert!(!score.chain_wild[0]);
        assert!(score.chains[1].is_none());
        assert_eq!(score.score, 20);
    }

    #[test]
    fn configured_boost_rows_preserve_old_progress_and_use_real_kinds_after_expiry() {
        let mut score = ComboScore::default();
        score.set_chain_limit(5);
        score.set_boost_rows([("MELOUN", 120), ("HROZNY", 100)]);
        for id in 0..3 {
            chain_hit(&mut score, id, "JABLKO", 50, false);
        }
        chain_hit(&mut score, 3, "SVESTKA", 30, false);
        assert_eq!(
            [score.chain_total_points(0), score.chain_total_points(1)],
            [80, 10]
        );

        score.activate_cat_wild();
        assert_eq!(score.chains[0].as_ref().unwrap().kind, "JABLKO");
        assert_eq!(score.chains[1].as_ref().unwrap().kind, "SVESTKA");
        chain_hit(&mut score, 4, "ZOLIK", 1, true);
        assert_eq!(score.last_hit_gains(), [740, 220]);
        assert_eq!(
            [score.chain_total_points(0), score.chain_total_points(1)],
            [820, 230]
        );

        score.advance_cat_wild(CAT_BOOST_SECONDS);
        chain_hit(&mut score, 5, "MELOUN", 120, false);
        assert_eq!(score.last_hit_gains(), [370, 0]);
        assert!(score.chains[0].is_none());
        assert_eq!(score.last_chain_total_points(), 1190);
        assert_eq!(score.chain_total_points(1), 230);
        chain_hit(&mut score, 6, "HROZNY", 100, false);
        assert_eq!(score.last_hit_gains(), [0, 110]);
        assert_eq!(score.chain_total_points(1), 340);
        assert_eq!(score.score, 1530);
    }

    #[test]
    fn fifth_wild_and_boost_close_without_duplicate_rewards() {
        let mut score = ComboScore::default();
        score.set_chain_limit(5);
        for id in 0..4 {
            chain_hit(&mut score, id, "A", 10, false);
        }
        chain_hit(&mut score, 4, "WILD", 120, true);
        assert_eq!(score.score, 110);
        assert!(score.chains.iter().all(Option::is_none));
        score.activate_cat_wild();
        for id in 5..12 {
            chain_hit(&mut score, id, "B", 20, false);
        }
        assert_eq!(score.score, 110 + 7 * 2 * 60);
        assert!(score.chains.iter().all(|c| c.as_ref().unwrap().count == 2));
        assert_eq!(score.hit_chain(11), None);
    }
    #[test]
    fn combo_triples_require_consecutive_original_targets() {
        let mut score = ComboScore::default();
        for id in 1..=9 {
            assert!(score.register(id, "CHERRY", 10, false));
        }
        assert!(score.register(10, "MELON", 100, false));
        score.hit(1);
        score.hit(2);
        assert_eq!((score.score, score.streak), (0, 2));
        score.hit(10); // Wrong fruit starts its own streak.
        score.hit(3);
        score.hit(4);
        assert_eq!((score.score, score.streak), (0, 2));
        score.hit(5);
        assert_eq!((score.score, score.streak, score.triples), (10, 0, 1));
        score.hit(5);
        score.hit(999); // Repeated source / untagged fragments.
        assert_eq!((score.score, score.streak), (10, 0));
        score.hit(6);
        score.hit(7);
        score.hit(8);
        assert_eq!((score.score, score.triples), (20, 2));
        score.reset();
        assert!(score.enabled && score.targets.contains_key(&9));
        assert_eq!((score.score, score.streak, score.triples), (0, 0, 0));
        score.hit(9); // A live target's metadata survives the round restart.
        assert_eq!((score.score, score.streak), (0, 1));
    }
    #[test]
    fn combo_validates_tags() {
        let mut score = ComboScore::default();
        assert!(!score.register(1, "", 10, false));
        assert!(!score.register(1, "A", 0, false));
        assert!(!score.register(1, "A\n", 10, false));
        assert!(score.register(1, "A", 10, false));
        assert!(!score.register(2, "A", 20, false));
    }
    #[test]
    fn combo_wildcard_permutations_use_the_ordinary_fruit_reward() {
        for wild_mask in 0..7 {
            let mut score = ComboScore::default();
            for id in 0..3 {
                let wild = wild_mask & (1 << id) != 0;
                assert!(score.register(
                    id,
                    if wild { "WILD" } else { "CHERRY" },
                    if wild { 120 } else { 10 },
                    wild,
                ));
                score.hit(id);
                if id < 2 && wild_mask & ((1 << (id + 1)) - 1) == (1 << (id + 1)) - 1 {
                    assert!(score.kind.is_empty());
                }
            }
            assert_eq!((score.score, score.triples, score.streak), (10, 1, 0));
            assert!(score.kind.is_empty());
        }
    }
    #[test]
    fn combo_three_wildcards_pay_and_start_a_fresh_triple() {
        let mut score = ComboScore::default();
        for id in 0..3 {
            assert!(score.register(id, "WILD", 120, true));
            score.hit(id);
        }
        assert_eq!((score.score, score.triples, score.streak), (120, 1, 0));
        assert!(score.kind.is_empty());
        for (id, kind, points, wild) in [
            (3, "CHERRY", 10, false),
            (4, "WILD", 120, true),
            (5, "WILD", 120, true),
            (6, "WILD", 120, true),
            (7, "WILD", 120, true),
            (8, "MELON", 100, false),
        ] {
            assert!(score.register(id, kind, points, wild));
            score.hit(id);
        }
        assert_eq!((score.score, score.triples, score.streak), (230, 3, 0));
        assert!(score.kind.is_empty());
    }
    #[test]
    fn combo_wrong_fruit_breaks_a_wildcard_streak() {
        let mut score = ComboScore::default();
        for (id, kind, points, wild) in [
            (1, "CHERRY", 10, false),
            (2, "WILD", 120, true),
            (3, "MELON", 100, false),
            (4, "WILD", 120, true),
            (5, "MELON", 100, false),
        ] {
            assert!(score.register(id, kind, points, wild));
        }
        for id in 1..=3 {
            score.hit(id);
        }
        assert_eq!(
            (score.score, score.streak, score.kind.as_str()),
            (0, 1, "MELON")
        );
        score.hit(4);
        score.hit(5);
        assert_eq!((score.score, score.triples), (100, 1));
    }
    #[test]
    fn combo_reset_keeps_live_wildcards_and_ignores_duplicate_hits() {
        let mut score = ComboScore::default();
        for id in 0..5 {
            assert!(score.register(id, "WILD", 120, true));
        }
        for id in 0..3 {
            score.hit(id);
        }
        score.hit(3);
        score.hit(3);
        assert_eq!((score.score, score.triples, score.streak), (120, 1, 1));
        score.reset();
        assert_eq!((score.score, score.triples, score.streak), (0, 0, 0));
        assert!(score.enabled && score.kind.is_empty());
        assert_eq!(score.targets.len(), 1);
        assert_eq!(score.targets.get(&4), Some(&("WILD".into(), 120, true)));
        score.hit(3);
        score.hit(4);
        score.hit(4);
        assert_eq!((score.score, score.triples, score.streak), (0, 0, 1));
    }
    #[test]
    fn combo_display_tracks_wildcards_payout_and_reset() {
        let mut score = ComboScore::default();
        for (id, kind, wild) in [
            (1, "ZOLIK", true),
            (2, "TRESEN", false),
            (3, "ZOLIK", true),
            (4, "MELOUN", false),
            (5, "ZOLIK", true),
            (6, "ZOLIK", true),
            (7, "ZOLIK", true),
            (8, "ZOLIK", true),
            (9, "ZOLIK", true),
            (10, "ZOLIK", true),
        ] {
            assert!(score.register(id, kind, 10, wild));
        }
        assert_eq!(score.display_progress(), ("", 0));
        score.hit(1);
        assert_eq!(score.display_progress(), ("ZOLIK", 1));
        score.hit(2);
        assert_eq!(score.display_progress(), ("TRESEN", 2));
        score.hit(3);
        assert_eq!(score.display_progress(), ("TRESEN", 3));
        // Payout remains visible through unregistered and duplicate hits.
        score.hit(999);
        score.hit(3);
        assert_eq!(score.display_progress(), ("TRESEN", 3));
        score.hit(4);
        assert_eq!(score.display_progress(), ("MELOUN", 1));
        score.hit(5);
        assert_eq!(score.display_progress(), ("MELOUN", 2));
        score.hit(6);
        assert_eq!(score.display_progress(), ("MELOUN", 3));
        score.hit(7);
        assert_eq!(score.display_progress(), ("ZOLIK", 1));
        let mut all_wild = ComboScore::default();
        for id in 20..23 {
            assert!(all_wild.register(id, "ZOLIK", 10, true));
            all_wild.hit(id);
        }
        assert_eq!(all_wild.display_progress(), ("ZOLIK", 3));
        score.reset();
        assert_eq!(score.display_progress(), ("", 0));
    }
    #[test]
    fn validates_duration() {
        for seconds in [f32::NAN, f32::INFINITY, -1.0, 0.0, 0.99, 3600.1] {
            assert!(RoundClock::new(seconds).is_none());
        }
        for seconds in [1.0, 30.0, 3600.0] {
            let round = RoundClock::new(seconds).unwrap();
            assert_eq!(round.remaining, seconds);
            assert!(!round.finished());
        }
    }
    #[test]
    fn counts_frames_clamps_finish_and_restarts() {
        let mut round = RoundClock::new(30.0).unwrap();
        round.advance(0.25);
        assert_eq!(round.remaining, 29.75);
        for dt in [-1.0, f32::NAN, f32::INFINITY] {
            round.advance(dt);
        }
        assert_eq!(round.remaining, 29.75);
        round.advance(29.75);
        assert!(round.finished());
        round.advance(10.0);
        assert_eq!(round.remaining, 0.0);
        let restarted = RoundClock::new(30.0).unwrap();
        assert_eq!(restarted.duration, 30.0);
        assert_eq!(restarted.remaining, 30.0);
        assert!(!restarted.finished());
    }
}
