//! VND cost breakdown: filament price catalog, EVN electricity tariff, and a learned
//! estimate-vs-actual calibration persisted under `%APPDATA%\Invora`.
use crate::preset::{CostEstimate, Material};
use crate::slicer::SlicerMetrics;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const EVN_TARIFF_EFFECTIVE: &str = "2026-11-01 (Decision 2892/QD-BCT)";
const EMA_ALPHA: f64 = 0.35;

pub struct FilamentSpec {
    pub material: Material,
    pub name: &'static str,
    pub min_vnd_per_kg: f64,
    pub default_vnd_per_kg: f64,
    pub max_vnd_per_kg: f64,
}

const fn spec(material: Material, name: &'static str, lo: f64, def: f64, hi: f64) -> FilamentSpec {
    FilamentSpec { material, name, min_vnd_per_kg: lo, default_vnd_per_kg: def, max_vnd_per_kg: hi }
}

static CATALOG: [FilamentSpec; 13] = [
    spec(Material::Petg, "PETG basic", 110_000.0, 120_000.0, 130_000.0),
    spec(Material::PetgSilk, "PETG silk", 110_000.0, 120_000.0, 130_000.0),
    spec(Material::PetgMatte, "PETG matte", 110_000.0, 120_000.0, 130_000.0),
    spec(Material::Pla, "PLA (budget)", 140_000.0, 145_000.0, 150_000.0),
    spec(Material::PlaPlus, "PLA+", 160_000.0, 165_000.0, 170_000.0),
    spec(Material::EnderPla, "Ender-PLA", 150_000.0, 165_000.0, 190_000.0),
    spec(Material::PlaMatte, "PLA Matte", 170_000.0, 195_000.0, 230_000.0),
    spec(Material::PlaSilk, "PLA Silk", 200_000.0, 235_000.0, 290_000.0),
    spec(Material::HyperPla, "Hyper PLA", 230_000.0, 280_000.0, 340_000.0),
    spec(Material::Tpu, "TPU 95A", 320_000.0, 380_000.0, 550_000.0),
    spec(Material::Abs, "ABS", 180_000.0, 210_000.0, 290_000.0),
    spec(Material::Asa, "ASA", 250_000.0, 310_000.0, 420_000.0),
    spec(Material::PetgCf, "PETG-CF", 300_000.0, 390_000.0, 450_000.0),
];

pub fn filament_catalog() -> &'static [FilamentSpec] {
    &CATALOG
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum EvnTariff {
    Tier1,
    Tier2,
    Tier3,
    Tier4,
    Tier5,
    Commercial,
    Custom(f64),
}

impl EvnTariff {
    /// VND per kWh, excluding VAT.
    pub fn vnd_per_kwh(self) -> f64 {
        match self {
            EvnTariff::Tier1 => 1901.0,
            EvnTariff::Tier2 => 2289.0,
            EvnTariff::Tier3 => 2894.0,
            EvnTariff::Tier4 => 3456.0,
            EvnTariff::Tier5 => 3844.0,
            EvnTariff::Commercial => 3117.0,
            EvnTariff::Custom(r) => r,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PowerSettings {
    pub printer_watts: f64,
    pub tariff: EvnTariff,
    pub vat_pct: f64,
}

impl Default for PowerSettings {
    fn default() -> Self {
        Self { printer_watts: 150.0, tariff: EvnTariff::Tier3, vat_pct: 8.0 }
    }
}

fn appdata_file(name: &str) -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Invora").join(name))
}

/// Temp file + rename so a crash mid-write never leaves a truncated store.
fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Missing or corrupt file -> defaults (a bad store must never block costing).
fn load_or_default<T: Default + for<'de> Deserialize<'de>>(path: &Path) -> T {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_json<T: Serialize>(v: &T, path: &Path) -> std::io::Result<()> {
    write_atomic(path, &serde_json::to_vec_pretty(v).map_err(std::io::Error::other)?)
}

/// User price overrides in VND/kg, keyed by `Material` variant name (e.g. "PlaPlus").
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PriceStore {
    pub prices: BTreeMap<String, f64>,
}

impl PriceStore {
    pub fn load_at(path: &Path) -> Self {
        load_or_default(path)
    }
    pub fn load() -> Self {
        appdata_file("prices.json").map_or_else(Self::default, |p| Self::load_at(&p))
    }
    pub fn save_at(&self, path: &Path) -> std::io::Result<()> {
        save_json(self, path)
    }
    pub fn save(&self) -> std::io::Result<()> {
        let p = appdata_file("prices.json").ok_or_else(|| std::io::Error::other("APPDATA not set"))?;
        self.save_at(&p)
    }
    pub fn set(&mut self, m: Material, vnd_per_kg: f64) {
        self.prices.insert(format!("{m:?}"), vnd_per_kg);
    }
    pub fn price_per_kg(&self, m: Material) -> f64 {
        self.prices
            .get(&format!("{m:?}"))
            .copied()
            .filter(|p| *p > 0.0)
            .unwrap_or_else(|| m.default_price_per_kg_vnd())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CalFactor {
    pub grams: f64,
    pub hours: f64,
}

impl Default for CalFactor {
    fn default() -> Self {
        Self { grams: 1.0, hours: 1.0 }
    }
}

/// Learned actual/estimate multipliers per material class + layer height.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CalibrationStore {
    pub factors: BTreeMap<String, CalFactor>,
}

fn cal_key(mat_class: &str, lh: f64) -> String {
    format!("{mat_class}@{lh:.2}")
}

fn ema(old: f64, est: f64, actual: f64) -> f64 {
    if est > 0.0 && actual > 0.0 {
        ((1.0 - EMA_ALPHA) * old + EMA_ALPHA * actual / est).clamp(0.5, 2.0)
    } else {
        old
    }
}

impl CalibrationStore {
    pub fn load_at(path: &Path) -> Self {
        load_or_default(path)
    }
    pub fn load() -> Self {
        appdata_file("calibration.json").map_or_else(Self::default, |p| Self::load_at(&p))
    }
    pub fn save_at(&self, path: &Path) -> std::io::Result<()> {
        save_json(self, path)
    }
    pub fn save(&self) -> std::io::Result<()> {
        let p = appdata_file("calibration.json").ok_or_else(|| std::io::Error::other("APPDATA not set"))?;
        self.save_at(&p)
    }
    pub fn factor(&self, mat_class: &str, lh: f64) -> CalFactor {
        self.factors.get(&cal_key(mat_class, lh)).copied().unwrap_or_default()
    }
    /// `est_*` must be the raw (uncalibrated) estimate, else the ratio compounds.
    pub fn record_actual(&mut self, mat_class: &str, lh: f64, est_g: f64, actual_g: f64, est_h: f64, actual_h: f64) {
        let f = self.factors.entry(cal_key(mat_class, lh)).or_default();
        f.grams = ema(f.grams, est_g, actual_g);
        f.hours = ema(f.hours, est_h, actual_h);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CostSource {
    Slicer,
    SlicerMetadata3mf,
    Calibrated,
    Estimate,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CostBreakdown {
    pub filament_g: f64,
    pub filament_vnd: f64,
    pub kwh: f64,
    pub power_vnd: f64,
    pub total_vnd: f64,
    pub per_unit_vnd: f64,
    pub print_hours: f64,
    pub vat_pct: f64,
    pub watts: f64,
    pub rate_vnd_per_kwh: f64,
    pub source: CostSource,
    pub source_detail: String,
}

fn r2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// Metrics labelled `LIVE_SLICE_LABEL` (from `slice_with_cli`) are reported as `Slicer`;
/// anything else (embedded 3MF data) as `SlicerMetadata3mf`.
pub fn compute_cost_breakdown(
    est: &CostEstimate,
    material: Material,
    price_override_vnd: Option<f64>,
    prices: &PriceStore,
    cal: &CalibrationStore,
    slicer: Option<&SlicerMetrics>,
    power: &PowerSettings,
) -> CostBreakdown {
    let (grams, hours, source, source_detail) = match slicer {
        Some(m) => (
            m.filament_g,
            if m.print_hours > 0.0 { m.print_hours } else { est.total_print_hours },
            if m.source_label == crate::slicer::LIVE_SLICE_LABEL { CostSource::Slicer } else { CostSource::SlicerMetadata3mf },
            m.source_label.clone(),
        ),
        None => {
            let f = cal.factor(material.process_class(), est.layer_height_mm);
            if f == CalFactor::default() {
                (est.total_g, est.total_print_hours, CostSource::Estimate, "heuristic estimate".to_string())
            } else {
                (
                    est.total_g * f.grams,
                    est.total_print_hours * f.hours,
                    CostSource::Calibrated,
                    format!("calibrated x{:.3} g, x{:.3} h", f.grams, f.hours),
                )
            }
        }
    };
    let price = price_override_vnd.filter(|p| *p > 0.0).unwrap_or_else(|| prices.price_per_kg(material));
    let rate = power.tariff.vnd_per_kwh();
    let kwh = power.printer_watts / 1000.0 * hours;
    let filament_vnd = grams / 1000.0 * price;
    let power_vnd = kwh * rate * (1.0 + power.vat_pct / 100.0);
    let total = filament_vnd + power_vnd;
    CostBreakdown {
        filament_g: r2(grams),
        filament_vnd: r2(filament_vnd),
        kwh: r2(kwh),
        power_vnd: r2(power_vnd),
        total_vnd: r2(total),
        per_unit_vnd: r2(total / est.batch_qty.max(1) as f64),
        print_hours: r2(hours),
        vat_pct: power.vat_pct,
        watts: power.printer_watts,
        rate_vnd_per_kwh: rate,
        source,
        source_detail,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn est(g: f64, h: f64) -> CostEstimate {
        CostEstimate {
            material: "PLA+".into(),
            layer_height_mm: 0.16,
            batch_qty: 1,
            part_g: g,
            support_g: 0.0,
            purge_g: 0.0,
            total_g: g,
            per_unit_g: g,
            waste_pct: 0.0,
            extrusion_minutes: h * 60.0,
            cfs_swap_minutes: 0.0,
            total_print_minutes: h * 60.0,
            total_print_hours: h,
            total_cost_vnd: 0.0,
            cost_per_unit_vnd: 0.0,
            warnings: vec![],
        }
    }

    fn tmp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("invora-costing-{}-{name}", std::process::id())).join("x.json")
    }

    #[test]
    fn filament_and_power_math() {
        let p = PowerSettings { printer_watts: 150.0, tariff: EvnTariff::Tier4, vat_pct: 8.0 };
        let b = compute_cost_breakdown(
            &est(100.0, 10.0), Material::PlaPlus, Some(165_000.0),
            &PriceStore::default(), &CalibrationStore::default(), None, &p,
        );
        assert_eq!(b.filament_vnd, 16_500.0);
        assert_eq!(b.kwh, 1.5);
        assert_eq!(b.power_vnd, 5598.72);
        assert_eq!(b.total_vnd, 22_098.72);
        assert_eq!(b.source, CostSource::Estimate);
    }

    #[test]
    fn catalog_covers_materials_and_matches_defaults() {
        assert_eq!(filament_catalog().len(), 13);
        for s in filament_catalog() {
            assert_eq!(s.default_vnd_per_kg, s.material.default_price_per_kg_vnd(), "{}", s.name);
            assert!(s.min_vnd_per_kg <= s.default_vnd_per_kg && s.default_vnd_per_kg <= s.max_vnd_per_kg);
        }
    }

    #[test]
    fn calibration_ema_and_guards() {
        let mut c = CalibrationStore::default();
        c.record_actual("PLA", 0.16, 100.0, 110.0, 0.0, 5.0);
        let f = c.factor("PLA", 0.16);
        assert!((f.grams - 1.035).abs() < 1e-12); // 0.65*1 + 0.35*1.1
        assert_eq!(f.hours, 1.0); // est_h == 0 ignored
        for (e, a) in [(0.0, 50.0), (100.0, 0.0), (-1.0, 50.0), (100.0, -5.0)] {
            c.record_actual("PLA", 0.16, e, a, e, a);
        }
        assert_eq!(c.factor("PLA", 0.16).grams, f.grams);
        for _ in 0..50 {
            c.record_actual("PLA", 0.16, 1.0, 100.0, 1.0, 0.001);
        }
        let f = c.factor("PLA", 0.16);
        assert!((f.grams - 2.0).abs() < 1e-9 && (f.hours - 0.5).abs() < 1e-9);

        // calibrated factor is applied when no slicer data exists
        let b = compute_cost_breakdown(
            &est(100.0, 10.0), Material::Pla, None,
            &PriceStore::default(), &c, None, &PowerSettings::default(),
        );
        assert_eq!((b.source, b.filament_g, b.print_hours), (CostSource::Calibrated, 200.0, 5.0));
    }

    #[test]
    fn slicer_metrics_win_and_zero_time_falls_back() {
        let m = SlicerMetrics { filament_g: 50.0, filament_mm: None, print_hours: 0.0, source_label: "slice_info.config".into() };
        let b = compute_cost_breakdown(
            &est(100.0, 4.0), Material::Pla, None,
            &PriceStore::default(), &CalibrationStore::default(), Some(&m), &PowerSettings::default(),
        );
        assert_eq!((b.source, b.filament_g, b.print_hours), (CostSource::SlicerMetadata3mf, 50.0, 4.0));
    }

    #[test]
    fn atomic_save_reload_and_corrupt_fallback() {
        let path = tmp("cal");
        let mut c = CalibrationStore::default();
        c.record_actual("PETG", 0.2, 100.0, 120.0, 2.0, 3.0);
        c.save_at(&path).unwrap();
        assert_eq!(CalibrationStore::load_at(&path), c);
        assert!(!path.with_extension("json.tmp").exists());

        let mut p = PriceStore::default();
        p.set(Material::Tpu, 333_000.0);
        let ppath = path.with_file_name("prices.json");
        p.save_at(&ppath).unwrap();
        assert_eq!(PriceStore::load_at(&ppath).price_per_kg(Material::Tpu), 333_000.0);

        std::fs::write(&path, "{ not json").unwrap();
        assert_eq!(CalibrationStore::load_at(&path), CalibrationStore::default());
        assert_eq!(CalibrationStore::load_at(&path.with_file_name("missing.json")), CalibrationStore::default());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
