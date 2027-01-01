//! Deterministic preset catalog projecting all 48 built-in `mahjong-rules-presets` rulesets.

use std::collections::BTreeSet;

use mahjong_rules_core::{expand_inventory, resolve_ruleset};
use mahjong_rules_presets::{
    all_presets, asian_variants, hubei_hunan, mcr_hk_tw, preset_by_id, regional_china, riichi,
    sichuan,
};
use mahjong_types::{
    ContinuationMode, EditionStatus, ExchangeDirection, ResolvedRuleset, RuleChange, Ruleset,
    TileInventorySpec,
};
use serde::{Deserialize, Serialize};

use crate::error::BindingError;

/// Default preset ID used when starting a new Sichuan practice table.
pub const DEFAULT_PRESET_ID: &str = "sichuan-xuezhan";

/// Family classification for grouping presets in the selector UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PresetFamily {
    Sichuan,
    McrHkTw,
    Riichi,
    GuangdongDazhong,
    HubeiHunan,
    RegionalChina,
    AsianVariants,
}

/// Compact summary of enabled gameplay capabilities in a preset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RulesCapabilitySummary {
    pub exchange_direction: Option<ExchangeDirection>,
    pub missing_suit: bool,
    pub wildcards: bool,
    pub flowers: bool,
    pub supported_calls: Vec<String>,
}

/// Concise summary of a resolved preset's key table rules.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresetRulesSummary {
    pub seat_count: u8,
    pub starting_hand_size: u8,
    pub total_tiles: usize,
    pub tile_inventory: TileInventorySpec,
    pub capabilities: RulesCapabilitySummary,
    pub continuation: ContinuationMode,
    pub min_score_points: i128,
    pub max_fan: Option<u32>,
    pub base_points: i128,
}

/// One built-in preset entry in the catalog returned to web/desktop clients.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresetCatalogEntry {
    pub id: String,
    pub version: String,
    pub name: String,
    pub family: PresetFamily,
    pub seat_count: u8,
    pub is_default: bool,
    pub edition_status: EditionStatus,
    pub edition_note: String,
    pub rules_summary: PresetRulesSummary,
}

/// Return all 48 built-in presets in deterministic order with Sichuan (`sichuan-xuezhan`) as default.
pub fn list_presets() -> Result<Vec<PresetCatalogEntry>, BindingError> {
    let families = FamilyIndex::build();
    let presets = all_presets();
    let mut entries = Vec::with_capacity(presets.len());
    for preset in presets {
        let family = families.classify(preset.id.as_str());
        entries.push(build_entry(&preset, family)?);
    }
    Ok(entries)
}

/// Look up a single built-in preset summary by its exact ID.
pub fn preset_summary(preset_id: &str) -> Result<PresetCatalogEntry, BindingError> {
    let preset =
        preset_by_id(preset_id).ok_or_else(|| BindingError::UnknownPreset(preset_id.to_owned()))?;
    let families = FamilyIndex::build();
    let family = families.classify(preset.id.as_str());
    build_entry(&preset, family)
}

/// Resolve a built-in preset by ID with optional bounded [`RuleChange`] overrides.
pub(crate) fn resolve_preset(
    preset_id: &str,
    changes: &[RuleChange],
) -> Result<(Ruleset, ResolvedRuleset), BindingError> {
    let preset =
        preset_by_id(preset_id).ok_or_else(|| BindingError::UnknownPreset(preset_id.to_owned()))?;
    let resolved = resolve_ruleset(&preset, changes)?;
    Ok((preset, resolved))
}

fn build_entry(preset: &Ruleset, family: PresetFamily) -> Result<PresetCatalogEntry, BindingError> {
    let resolved = resolve_ruleset(preset, &[])?;
    let features = resolved.features();
    let total_tiles = expand_inventory(&resolved.setup.tile_inventory).len();

    let mut supported_calls = Vec::new();
    if features.allows_chi {
        supported_calls.push("chi".to_owned());
    }
    if features.allows_pong {
        supported_calls.push("pong".to_owned());
    }
    if features.allows_kong {
        supported_calls.push("kong".to_owned());
    }
    if features.allows_riichi {
        supported_calls.push("riichi".to_owned());
    }
    if features.north_extraction {
        supported_calls.push("north_extraction".to_owned());
    }

    let rules_summary = PresetRulesSummary {
        seat_count: features.seat_count.as_u8(),
        starting_hand_size: features.starting_hand_size,
        total_tiles,
        tile_inventory: resolved.setup.tile_inventory.clone(),
        capabilities: RulesCapabilitySummary {
            exchange_direction: resolved.setup.exchange.map(|spec| spec.direction_rule),
            missing_suit: features.has_missing_suit,
            wildcards: features.has_wildcards,
            flowers: features.allows_flowers,
            supported_calls,
        },
        continuation: features.continuation,
        min_score_points: features.min_score_points,
        max_fan: features.max_fan,
        base_points: resolved.scoring.base_points,
    };

    Ok(PresetCatalogEntry {
        id: preset.id.0.clone(),
        version: preset.version.0.clone(),
        name: preset.name.clone(),
        family,
        seat_count: features.seat_count.as_u8(),
        is_default: preset.id.as_str() == DEFAULT_PRESET_ID,
        edition_status: preset.edition_status,
        edition_note: resolved.edition_note,
        rules_summary,
    })
}

struct FamilyIndex {
    sichuan: BTreeSet<String>,
    mcr_hk_tw: BTreeSet<String>,
    riichi: BTreeSet<String>,
    hubei_hunan: BTreeSet<String>,
    regional_china: BTreeSet<String>,
    asian_variants: BTreeSet<String>,
}

impl FamilyIndex {
    fn build() -> Self {
        Self {
            sichuan: collect_ids(sichuan::presets()),
            mcr_hk_tw: collect_ids(mcr_hk_tw::presets()),
            riichi: collect_ids(riichi::presets()),
            hubei_hunan: collect_ids(hubei_hunan::hubei_hunan_presets()),
            regional_china: collect_ids(regional_china::regional_china_presets()),
            asian_variants: collect_ids(asian_variants::asian_variant_presets()),
        }
    }

    fn classify(&self, id: &str) -> PresetFamily {
        if self.sichuan.contains(id) {
            PresetFamily::Sichuan
        } else if self.mcr_hk_tw.contains(id) {
            PresetFamily::McrHkTw
        } else if self.riichi.contains(id) {
            PresetFamily::Riichi
        } else if self.hubei_hunan.contains(id) {
            PresetFamily::HubeiHunan
        } else if self.regional_china.contains(id) {
            PresetFamily::RegionalChina
        } else if self.asian_variants.contains(id) {
            PresetFamily::AsianVariants
        } else {
            PresetFamily::GuangdongDazhong
        }
    }
}

fn collect_ids(presets: Vec<Ruleset>) -> BTreeSet<String> {
    presets.into_iter().map(|preset| preset.id.0).collect()
}
