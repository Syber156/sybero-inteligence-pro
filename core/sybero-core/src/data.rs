//! Data Engine: dataset versionado, rulesets, cálculo de atributos e legalidade.
//! Desenvolvido por Marcelo de Oliveira Lima

use crate::model::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatasetMeta {
    pub schema_version: u32,
    pub dataset_id: String,
    pub source: String,
    pub source_license: String,
    pub source_version: String,
    pub generated_at: String,
    pub regulation: String,
    /// "verified" | "reference_unverified" | "fixture"
    pub validation: String,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Species {
    pub id: String,
    pub name: String,
    pub base_species: String,
    pub forme: Option<String>,
    pub types: Vec<String>,
    pub base: Stats,
    pub abilities: Vec<String>,
    pub weight_kg: f32,
    #[serde(default)]
    pub tier: String,
    pub doubles_tier: Option<String>,
    #[serde(default)]
    pub is_mega: bool,
    pub required_item: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

impl Species {
    pub fn type_list(&self) -> Vec<Type> {
        self.types.iter().filter_map(|t| Type::parse(t)).collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SecondaryEffect {
    pub chance: u8,
    pub status: Option<String>,
    pub volatile: Option<String>,
    pub boosts: Option<HashMap<String, i8>>,
    pub self_boosts: Option<HashMap<String, i8>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Move {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub move_type: String,
    pub category: Category,
    pub bp: u16,
    /// None = nunca erra.
    pub acc: Option<u8>,
    pub priority: i8,
    pub pp: u8,
    pub target: String,
    #[serde(default)]
    pub flags: Vec<String>,
    #[serde(default = "one")]
    pub crit_ratio: u8,
    #[serde(default)]
    pub will_crit: bool,
    pub multihit: Option<[u8; 2]>,
    pub drain: Option<[u16; 2]>,
    pub recoil: Option<[u16; 2]>,
    pub heal: Option<[u16; 2]>,
    pub status: Option<String>,
    pub volatile: Option<String>,
    pub boosts: Option<HashMap<String, i8>>,
    pub self_boosts: Option<HashMap<String, i8>>,
    #[serde(default)]
    pub secondary: Vec<SecondaryEffect>,
    pub weather: Option<String>,
    pub terrain: Option<String>,
    pub side_condition: Option<String>,
    pub pseudo_weather: Option<String>,
    #[serde(default)]
    pub ohko: bool,
    #[serde(default)]
    pub force_switch: bool,
    #[serde(default)]
    pub self_switch: bool,
    #[serde(default)]
    pub breaks_protect: bool,
    #[serde(default)]
    pub stalling: bool,
    #[serde(default)]
    pub ignore_immunity: bool,
    pub override_offensive_stat: Option<String>,
    pub override_defensive_stat: Option<String>,
    /// Poder calculado dinamicamente (callback no simulador de referência).
    #[serde(default)]
    pub has_custom_bp: bool,
    #[serde(default)]
    pub short_desc: String,
}
fn one() -> u8 {
    1
}

impl Move {
    pub fn ty(&self) -> Type {
        Type::parse(&self.move_type).unwrap_or(Type::Normal)
    }
    pub fn has_flag(&self, f: &str) -> bool {
        self.flags.iter().any(|x| x == f)
    }
    pub fn is_spread(&self) -> bool {
        matches!(self.target.as_str(), "allAdjacentFoes" | "allAdjacent")
    }
    pub fn is_damaging(&self) -> bool {
        self.category != Category::Status
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Ability {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub short_desc: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub name: String,
    /// Espécie-base -> forma Mega.
    pub mega_stone: Option<HashMap<String, String>>,
    #[serde(default)]
    pub short_desc: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Nature {
    pub id: String,
    pub name: String,
    pub plus: Option<String>,
    pub minus: Option<String>,
}

impl Nature {
    /// Multiplicador em décimos (9, 10, 11).
    pub fn tenths(&self, s: Stat) -> u32 {
        let k = stat_key(s);
        if self.plus.as_deref() == Some(k) && self.minus.as_deref() != Some(k) {
            11
        } else if self.minus.as_deref() == Some(k) && self.plus.as_deref() != Some(k) {
            9
        } else {
            10
        }
    }
}

pub fn stat_key(s: Stat) -> &'static str {
    match s {
        Stat::Hp => "hp",
        Stat::Atk => "atk",
        Stat::Def => "def",
        Stat::Spa => "spa",
        Stat::Spd => "spd",
        Stat::Spe => "spe",
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RawDataset {
    meta: DatasetMeta,
    species: Vec<Species>,
    moves: Vec<Move>,
    abilities: Vec<Ability>,
    items: Vec<Item>,
    natures: Vec<Nature>,
    types: Vec<String>,
    typechart: HashMap<String, HashMap<String, f32>>,
    learnsets: HashMap<String, Vec<String>>,
}

/// Dataset imutável e indexado.
#[derive(Debug, Clone)]
pub struct Dataset {
    pub meta: DatasetMeta,
    pub sha256: String,
    pub species: Vec<Species>,
    pub moves: Vec<Move>,
    pub abilities: Vec<Ability>,
    pub items: Vec<Item>,
    pub natures: Vec<Nature>,
    chart: [[f32; TYPE_COUNT]; TYPE_COUNT],
    learnsets: HashMap<String, Vec<String>>,
    sp_idx: HashMap<String, usize>,
    mv_idx: HashMap<String, usize>,
    it_idx: HashMap<String, usize>,
    ab_idx: HashMap<String, usize>,
    na_idx: HashMap<String, usize>,
}

#[derive(Debug)]
pub enum DataError {
    Parse(String),
    Integrity { expected: String, actual: String },
    Invalid(String),
}

impl std::fmt::Display for DataError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DataError::Parse(e) => write!(f, "dataset inválido: {e}"),
            DataError::Integrity { expected, actual } => write!(f, "integridade falhou: esperado {expected}, obtido {actual}"),
            DataError::Invalid(e) => write!(f, "dataset inconsistente: {e}"),
        }
    }
}
impl std::error::Error for DataError {}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

pub fn to_id(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_lowercase()).collect()
}

impl Dataset {
    /// Carrega e valida; se `expected_sha256` for informado, verifica integridade do arquivo.
    pub fn from_bytes(bytes: &[u8], expected_sha256: Option<&str>) -> Result<Dataset, DataError> {
        let sha = sha256_hex(bytes);
        if let Some(exp) = expected_sha256 {
            if !exp.eq_ignore_ascii_case(&sha) {
                return Err(DataError::Integrity { expected: exp.into(), actual: sha });
            }
        }
        let raw: RawDataset = serde_json::from_slice(bytes).map_err(|e| DataError::Parse(e.to_string()))?;
        let mut chart = [[1.0f32; TYPE_COUNT]; TYPE_COUNT];
        for (atk, row) in &raw.typechart {
            // Tipos fora das 18 tipagens padrão (ex.: Stellar) são ignorados.
            let Some(a) = Type::parse(atk) else { continue };
            for (def, m) in row {
                let Some(d) = Type::parse(def) else { continue };
                chart[a.idx()][d.idx()] = *m;
            }
        }
        let idx = |v: Vec<&String>| v.into_iter().enumerate().map(|(i, s)| (s.clone(), i)).collect::<HashMap<_, _>>();
        let ds = Dataset {
            sp_idx: idx(raw.species.iter().map(|s| &s.id).collect()),
            mv_idx: idx(raw.moves.iter().map(|s| &s.id).collect()),
            it_idx: idx(raw.items.iter().map(|s| &s.id).collect()),
            ab_idx: idx(raw.abilities.iter().map(|s| &s.id).collect()),
            na_idx: idx(raw.natures.iter().map(|s| &s.id).collect()),
            meta: raw.meta,
            sha256: sha,
            species: raw.species,
            moves: raw.moves,
            abilities: raw.abilities,
            items: raw.items,
            natures: raw.natures,
            chart,
            learnsets: raw.learnsets,
        };
        ds.check_consistency()?;
        Ok(ds)
    }

    fn check_consistency(&self) -> Result<(), DataError> {
        for s in &self.species {
            if s.type_list().is_empty() {
                return Err(DataError::Invalid(format!("{} sem tipo", s.id)));
            }
        }
        for m in &self.moves {
            if Type::parse(&m.move_type).is_none() {
                return Err(DataError::Invalid(format!("{} tipo inválido", m.id)));
            }
        }
        Ok(())
    }

    pub fn species(&self, id: &str) -> Option<&Species> {
        self.sp_idx.get(&to_id(id)).map(|i| &self.species[*i])
    }
    pub fn move_(&self, id: &str) -> Option<&Move> {
        self.mv_idx.get(&to_id(id)).map(|i| &self.moves[*i])
    }
    pub fn item(&self, id: &str) -> Option<&Item> {
        self.it_idx.get(&to_id(id)).map(|i| &self.items[*i])
    }
    pub fn ability(&self, id: &str) -> Option<&Ability> {
        self.ab_idx.get(&to_id(id)).map(|i| &self.abilities[*i])
    }
    pub fn nature(&self, id: &str) -> Option<&Nature> {
        self.na_idx.get(&to_id(id)).map(|i| &self.natures[*i])
    }
    pub fn learnset(&self, species: &str) -> &[String] {
        self.learnsets.get(&to_id(species)).map(|v| v.as_slice()).unwrap_or(&[])
    }
    pub fn can_learn(&self, species: &str, mv: &str) -> bool {
        let m = to_id(mv);
        self.learnset(species).contains(&m)
    }
    pub fn effectiveness(&self, atk: Type, def: Type) -> f32 {
        self.chart[atk.idx()][def.idx()]
    }
    pub fn effectiveness_vs(&self, atk: Type, defs: &[Type]) -> f32 {
        defs.iter().map(|d| self.effectiveness(atk, *d)).product()
    }

    /// Forma Mega resultante de espécie + item, se houver.
    pub fn mega_for(&self, species: &str, item: &str) -> Option<&Species> {
        let it = self.item(item)?;
        let sp = self.species(species)?;
        let map = it.mega_stone.as_ref()?;
        let target = map.get(&sp.id).or_else(|| map.get(&sp.base_species))?;
        self.species(target)
    }
}

/// Regulamento/ruleset extensível (JSON em shared/rulesets).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Ruleset {
    pub id: String,
    pub name: String,
    pub format: Format,
    pub bring: usize,
    pub pick: usize,
    pub level: u8,
    /// "champions_sp" | "mainline_ev"
    pub stat_system: String,
    pub sp_max_total: u16,
    pub sp_max_stat: u16,
    pub item_clause: bool,
    pub species_clause: bool,
    pub max_megas_per_battle: u8,
    #[serde(default)]
    pub banned_tags: Vec<String>,
    #[serde(default)]
    pub banned_species: Vec<String>,
    #[serde(default)]
    pub banned_items: Vec<String>,
    #[serde(default)]
    pub banned_moves: Vec<String>,
    pub dataset: String,
    pub source: String,
    pub validation: String,
}

impl Ruleset {
    pub fn from_json(s: &str) -> Result<Ruleset, DataError> {
        serde_json::from_str(s).map_err(|e| DataError::Parse(e.to_string()))
    }
    pub fn builtin_singles() -> Ruleset {
        Self::from_json(include_str!("../../../shared/rulesets/champions_singles.json")).expect("ruleset embutido")
    }
    pub fn builtin_doubles() -> Ruleset {
        Self::from_json(include_str!("../../../shared/rulesets/champions_doubles.json")).expect("ruleset embutido")
    }
    pub fn builtin(format: Format) -> Ruleset {
        match format {
            Format::Singles => Self::builtin_singles(),
            Format::Doubles => Self::builtin_doubles(),
        }
    }
}

/// Cálculo de atributo final conforme o sistema do ruleset.
/// champions_sp (nível 50, conforme mod de referência): HP = base + SP + 75; demais = floor((base + SP + 20) * natureza).
/// mainline_ev: fórmula tradicional com IV 31 e `points` como EVs.
pub fn calc_stat(rs: &Ruleset, base: u16, points: u16, stat: Stat, nature: Option<&Nature>) -> u16 {
    let lvl = rs.level as u32;
    let (b, p) = (base as u32, points as u32);
    let raw = match rs.stat_system.as_str() {
        "mainline_ev" => {
            let core = (2 * b + 31 + p / 4) * lvl / 100;
            if stat == Stat::Hp {
                return (core + lvl + 10) as u16;
            }
            core + 5
        }
        _ => {
            if stat == Stat::Hp {
                return (b + p + 75) as u16;
            }
            b + p + 20
        }
    };
    let t = nature.map(|n| n.tenths(stat)).unwrap_or(10);
    (raw * t / 10) as u16
}

pub fn calc_stats(rs: &Ruleset, base: &Stats, points: &Stats, nature: Option<&Nature>) -> Stats {
    let mut out = Stats::default();
    for s in Stat::ALL {
        out.set(s, calc_stat(rs, base.get(s), points.get(s), s, nature));
    }
    out
}

/// Faixa possível de um atributo quando os pontos e a natureza são desconhecidos.
pub fn stat_range(rs: &Ruleset, base: u16, stat: Stat) -> (u16, u16) {
    let minus = Nature { id: "x".into(), name: "x".into(), plus: Some("hp".into()), minus: Some(stat_key(stat).into()) };
    let plus = Nature { id: "y".into(), name: "y".into(), plus: Some(stat_key(stat).into()), minus: Some("hp".into()) };
    let lo = calc_stat(rs, base, 0, stat, if stat == Stat::Hp { None } else { Some(&minus) });
    let hi = calc_stat(rs, base, rs.sp_max_stat, stat, if stat == Stat::Hp { None } else { Some(&plus) });
    (lo, hi)
}

#[cfg(test)]
pub mod fixtures {
    use super::*;
    use std::sync::OnceLock;
    /// Dataset real de referência do repositório (data/champions/dataset.json).
    pub fn dataset() -> &'static Dataset {
        static DS: OnceLock<Dataset> = OnceLock::new();
        DS.get_or_init(|| {
            let p = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/champions/dataset.json");
            Dataset::from_bytes(&std::fs::read(p).expect("dataset"), None).expect("parse")
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fixtures::dataset;

    #[test]
    fn loads_reference_dataset() {
        let ds = dataset();
        assert!(ds.species.len() > 100);
        assert_eq!(ds.meta.validation, "reference_unverified");
        assert!(ds.species("Incineroar").is_some());
        assert_eq!(ds.effectiveness(Type::Ground, Type::Flying), 0.0);
        assert_eq!(ds.effectiveness(Type::Fire, Type::Grass), 2.0);
        assert_eq!(ds.effectiveness_vs(Type::Ice, &[Type::Dragon, Type::Ground]), 4.0);
    }

    #[test]
    fn integrity_check_rejects_tampered() {
        let p = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/champions/dataset.json");
        let bytes = std::fs::read(p).unwrap();
        assert!(matches!(Dataset::from_bytes(&bytes, Some("00")), Err(DataError::Integrity { .. })));
        let sha = sha256_hex(&bytes);
        assert!(Dataset::from_bytes(&bytes, Some(&sha)).is_ok());
    }

    #[test]
    fn champions_stat_formula() {
        let rs = Ruleset::builtin_singles();
        let ds = dataset();
        let adamant = ds.nature("adamant").unwrap();
        // HP = base + SP + 75 ; Atk = floor((base + SP + 20) * 1.1)
        assert_eq!(calc_stat(&rs, 95, 32, Stat::Hp, Some(adamant)), 202);
        assert_eq!(calc_stat(&rs, 115, 32, Stat::Atk, Some(adamant)), 183);
        assert_eq!(calc_stat(&rs, 80, 0, Stat::Spa, Some(adamant)), 90);
        assert_eq!(calc_stat(&rs, 60, 0, Stat::Spe, None), 80);
        assert_eq!(stat_range(&rs, 60, Stat::Spe), (72, 123));
    }

    #[test]
    fn mainline_formula() {
        let mut rs = Ruleset::builtin_singles();
        rs.stat_system = "mainline_ev".into();
        // Garchomp Lv50 252 Spe Jolly = 169
        let jolly = dataset().nature("jolly").unwrap();
        assert_eq!(calc_stat(&rs, 102, 252, Stat::Spe, Some(jolly)), 169);
        assert_eq!(calc_stat(&rs, 108, 4, Stat::Hp, None), 184);
    }

    #[test]
    fn mega_lookup() {
        let ds = dataset();
        let m = ds.mega_for("charizard", "charizarditey").map(|s| s.id.clone());
        assert_eq!(m.as_deref(), Some("charizardmegay"));
    }
}
