//! Built-in regional and competition ruleset presets.

pub use mahjong_rules_core;
pub use mahjong_types;

pub mod asian_variants;
pub mod guangdong_dazhong;
pub mod hubei_hunan;
pub mod mcr_hk_tw;
pub mod regional_china;
pub mod riichi;
pub mod sichuan;

pub use mcr_hk_tw::{hong_kong_qingzhang, mcr_144, mcr_botzone_136, taiwan_16};
pub use riichi::{riichi_red_five, riichi_wrc_2025, sanma_kita, sanma_nuki};
pub use sichuan::{sichuan_hongzhong, sichuan_with_cancel_gang, sichuan_xueliu, sichuan_xuezhan};

use mahjong_rules_core::resolve_ruleset;
use mahjong_types::{ResolvedRuleset, RuleError, Ruleset};

/// Returns all 48 built-in versioned practice presets in deterministic order.
pub fn all_presets() -> Vec<Ruleset> {
    let mut presets = Vec::with_capacity(48);
    presets.extend(sichuan::presets());
    presets.extend(mcr_hk_tw::presets());
    presets.extend(riichi::presets());
    presets.extend(guangdong_dazhong::guangdong_presets());
    presets.extend(hubei_hunan::hubei_hunan_presets());
    presets.extend(regional_china::regional_china_presets());
    presets.extend(asian_variants::asian_variant_presets());
    presets
}

/// Looks up a built-in preset by its exact `id`.
pub fn preset_by_id(id: &str) -> Option<Ruleset> {
    all_presets().into_iter().find(|p| p.id.0 == id)
}

/// Resolves every built-in preset against an empty change list.
pub fn resolve_all_presets() -> Result<Vec<ResolvedRuleset>, RuleError> {
    all_presets()
        .iter()
        .map(|preset| resolve_ruleset(preset, &[]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mahjong_types::{ContinuationMode, ExactRatio, RuleFeatures, RuleId, SeatCount};
    use std::collections::HashSet;

    #[test]
    fn all_48_presets_have_unique_ids_and_resolve_cleanly() {
        let presets = all_presets();
        assert_eq!(presets.len(), 48, "expected 48 built-in presets");

        let mut seen_ids = HashSet::with_capacity(presets.len());
        for preset in &presets {
            assert!(
                seen_ids.insert(preset.id.0.clone()),
                "duplicate preset id: {}",
                preset.id.0
            );
            assert!(
                preset_by_id(&preset.id.0).is_some(),
                "preset_by_id failed for {}",
                preset.id.0
            );
        }

        let resolved = resolve_all_presets().expect("all 48 presets must resolve cleanly");
        assert_eq!(resolved.len(), 48);

        let zero = ExactRatio::from_int(0);
        for res in &resolved {
            assert!(
                res.reference_rate > zero,
                "preset {} has non-positive reference_rate: {:?}",
                res.id.0,
                res.reference_rate
            );
            let features = res.features();
            assert_eq!(
                features.schema_version,
                RuleFeatures::CURRENT_SCHEMA_VERSION
            );
            let expected_seats = match res.id.as_str() {
                "sanma-nuki" | "sanma-kita" | "malaysia-3p" | "hubei-kawuxing"
                | "kawuxing-xiaogan" | "kawuxing-suizhou" | "kawuxing-shiyan"
                | "kawuxing-yicheng" => SeatCount::Three,
                _ => SeatCount::Four,
            };
            assert_eq!(features.seat_count, expected_seats, "{}", res.id);
            assert!(
                features.starting_hand_size >= 13,
                "preset {} has unexpected starting_hand_size: {}",
                res.id.0,
                features.starting_hand_size
            );
            assert!(!features.canonical_hash.is_empty());
        }
    }

    #[test]
    fn sichuan_xuezhan_swaps_cleanly_to_xueliu_and_cancel_gang() {
        let base = sichuan_xuezhan();

        let as_xueliu = resolve_ruleset(&base, &sichuan::xueliu_continuation_changes())
            .expect("xuezhan -> xueliu via RuleChange must resolve");
        assert!(matches!(
            as_xueliu.features().continuation,
            ContinuationMode::XueLiuChengHe { .. }
        ));
        assert!(as_xueliu
            .rules
            .iter()
            .any(|r| r.id == RuleId::new("xue_liu_cheng_he")));
        assert!(!as_xueliu
            .rules
            .iter()
            .any(|r| r.id == RuleId::new("xue_zhan_dao_di")));

        let with_cancel_gang = resolve_ruleset(&base, &sichuan::cancel_gang_changes())
            .expect("xuezhan -> cancel_gang via RuleChange must resolve");
        assert!(with_cancel_gang
            .rules
            .iter()
            .any(|r| r.id == RuleId::new("cancel_gang")));
        assert!(!with_cancel_gang
            .rules
            .iter()
            .any(|r| r.id == RuleId::new("hu_jiao_zhuan_yi")));
    }
}
