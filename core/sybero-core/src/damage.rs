//! Damage Engine: fórmula de dano (Gen 9 / mod Champions de referência), distribuição e chance de KO.
//! Desenvolvido por Marcelo de Oliveira Lima

use crate::data::{Dataset, Move};
use crate::model::*;
use serde::{Deserialize, Serialize};

/// Visão de um Pokémon para fins de cálculo (independente do estado de batalha).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Combatant {
    pub species: String,
    pub types: Vec<Type>,
    pub level: u8,
    pub stats: Stats,
    #[serde(default)]
    pub boosts: Boosts,
    #[serde(default)]
    pub ability: String,
    #[serde(default)]
    pub item: Option<String>,
    #[serde(default)]
    pub status: Option<Status>,
    pub hp: u16,
    pub max_hp: u16,
}

impl Combatant {
    pub fn has_ability(&self, id: &str) -> bool {
        self.ability == id
    }
    pub fn has_item(&self, id: &str) -> bool {
        self.item.as_deref() == Some(id)
    }
    pub fn grounded(&self) -> bool {
        !self.types.contains(&Type::Flying) && !self.has_ability("levitate") && !self.has_item("airballoon")
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct FieldCtx {
    pub weather: Option<Weather>,
    pub terrain: Option<Terrain>,
    #[serde(default)]
    pub doubles: bool,
    /// Golpe atinge mais de um alvo neste uso (aplica 0,75).
    #[serde(default)]
    pub spread: bool,
    #[serde(default)]
    pub reflect: bool,
    #[serde(default)]
    pub light_screen: bool,
    #[serde(default)]
    pub aurora_veil: bool,
    #[serde(default)]
    pub helping_hand: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct KoChance {
    /// Probabilidade de nocautear em exatamente <= n usos (índice 0 = 1 uso). Inclui precisão e críticos.
    pub by_hits: Vec<f64>,
    /// Menor n com probabilidade > 0 (None se não nocauteia em 4 usos).
    pub min_hits: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DamageResult {
    pub move_id: String,
    pub supported: bool,
    pub effectiveness: f32,
    pub rolls: Vec<u32>,
    pub crit_rolls: Vec<u32>,
    pub min: u32,
    pub max: u32,
    pub min_pct: f64,
    pub max_pct: f64,
    pub expected: f64,
    pub accuracy: f64,
    pub crit_chance: f64,
    pub hits: [u8; 2],
    pub ko: KoChance,
    pub notes: Vec<String>,
}

/// pokeRound: arredonda .5 para baixo.
pub fn modify(value: u32, modifier4096: u32) -> u32 {
    ((value as u64 * modifier4096 as u64 + 2047) / 4096) as u32
}

fn chain(mods: &[u32]) -> u32 {
    mods.iter().fold(4096u32, |acc, m| ((acc as u64 * *m as u64 + 2048) >> 12) as u32)
}

pub fn crit_chance(stage: u8) -> f64 {
    match stage {
        0 | 1 => 1.0 / 24.0,
        2 => 1.0 / 8.0,
        3 => 0.5,
        _ => 1.0,
    }
}

const TYPE_CHANGERS: [(&str, Type); 5] =
    [("pixilate", Type::Fairy), ("aerilate", Type::Flying), ("refrigerate", Type::Ice), ("galvanize", Type::Electric), ("dragonize", Type::Dragon)];

fn ignores_abilities(a: &Combatant) -> bool {
    matches!(a.ability.as_str(), "moldbreaker" | "teravolt" | "turboblaze")
}

/// Tipo efetivo do golpe e se houve conversão (bônus 1.2).
pub fn effective_move_type(atk: &Combatant, mv: &Move) -> (Type, bool) {
    let t = mv.ty();
    if t == Type::Normal && mv.is_damaging() {
        if let Some((_, nt)) = TYPE_CHANGERS.iter().find(|(a, _)| atk.has_ability(a)) {
            return (*nt, true);
        }
    }
    if atk.has_ability("normalize") && mv.is_damaging() {
        return (Type::Normal, true);
    }
    (t, false)
}

/// Imunidade por habilidade do defensor (retorna nome da habilidade).
pub fn ability_immunity(def: &Combatant, atk: &Combatant, mt: Type, mv: &Move) -> Option<&'static str> {
    if ignores_abilities(atk) {
        return None;
    }
    let a = def.ability.as_str();
    let r = match (a, mt) {
        ("levitate", Type::Ground) => "Levitate",
        ("earth eater", Type::Ground) | ("eartheater", Type::Ground) => "Earth Eater",
        ("flashfire", Type::Fire) => "Flash Fire",
        ("wellbakedbody", Type::Fire) => "Well-Baked Body",
        ("waterabsorb", Type::Water) | ("stormdrain", Type::Water) | ("dryskin", Type::Water) => "Water immunity",
        ("voltabsorb", Type::Electric) | ("lightningrod", Type::Electric) | ("motordrive", Type::Electric) => "Electric immunity",
        ("sapsipper", Type::Grass) => "Sap Sipper",
        _ => {
            if a == "soundproof" && mv.has_flag("sound") {
                return Some("Soundproof");
            }
            if a == "bulletproof" && mv.has_flag("bullet") {
                return Some("Bulletproof");
            }
            if a == "windrider" && mv.has_flag("wind") {
                return Some("Wind Rider");
            }
            return None;
        }
    };
    Some(r)
}

/// Efetividade de tipo considerando Scrappy/Mind's Eye, Freeze-Dry e imunidade de Ground por item/habilidade.
pub fn type_effectiveness(ds: &Dataset, atk: &Combatant, def: &Combatant, mt: Type, mv: &Move) -> f32 {
    let mut e = 1.0f32;
    for d in &def.types {
        let mut m = ds.effectiveness(mt, *d);
        if m == 0.0 && *d == Type::Ghost && matches!(mt, Type::Normal | Type::Fighting) && (atk.has_ability("scrappy") || atk.has_ability("mindseye")) {
            m = 1.0;
        }
        if mv.id == "freezedry" && *d == Type::Water {
            m = 2.0;
        }
        if m == 0.0 && *d == Type::Flying && mt == Type::Ground && def.has_item("ironball") {
            m = 1.0;
        }
        e *= m;
    }
    if mt == Type::Ground && def.has_item("airballoon") && mv.id != "thousandarrows" {
        return 0.0;
    }
    e
}

/// Distribuição discreta de dano (valor -> probabilidade), saturada em `cap`.
fn dist_from(rolls: &[u32], cap: u32) -> Vec<(u32, f64)> {
    let p = 1.0 / rolls.len() as f64;
    let mut v: Vec<(u32, f64)> = Vec::new();
    for r in rolls {
        let d = (*r).min(cap);
        match v.iter_mut().find(|(x, _)| *x == d) {
            Some(e) => e.1 += p,
            None => v.push((d, p)),
        }
    }
    v
}

fn convolve(a: &[(u32, f64)], b: &[(u32, f64)], cap: u32) -> Vec<(u32, f64)> {
    let mut out: Vec<(u32, f64)> = Vec::new();
    for (x, px) in a {
        for (y, py) in b {
            let s = (x + y).min(cap);
            let p = px * py;
            match out.iter_mut().find(|(v, _)| *v == s) {
                Some(e) => e.1 += p,
                None => out.push((s, p)),
            }
        }
    }
    out
}

/// Distribuição de número de acertos para golpes multi-hit (referência Gen 5+: 2-5 = 35/35/15/15).
fn hit_count_dist(range: [u8; 2], skill_link: bool, loaded_dice: bool) -> Vec<(u8, f64)> {
    let [lo, hi] = range;
    if lo == hi {
        return vec![(lo, 1.0)];
    }
    if skill_link {
        return vec![(hi, 1.0)];
    }
    if lo == 2 && hi == 5 {
        if loaded_dice {
            return vec![(4, 0.5), (5, 0.5)];
        }
        return vec![(2, 0.35), (3, 0.35), (4, 0.15), (5, 0.15)];
    }
    let n = (hi - lo + 1) as f64;
    (lo..=hi).map(|h| (h, 1.0 / n)).collect()
}

/// Calcula as 16 rolagens para um acerto (crítico ou não).
fn rolls_for(ds: &Dataset, atk: &Combatant, def: &Combatant, mv: &Move, f: &FieldCtx, crit: bool, notes: &mut Vec<String>) -> (Vec<u32>, f32) {
    let (mt, converted) = effective_move_type(atk, mv);
    if let Some(src) = ability_immunity(def, atk, mt, mv) {
        notes.push(format!("Imune: {src}"));
        return (vec![0; 16], 0.0);
    }
    let eff = type_effectiveness(ds, atk, def, mt, mv);
    if eff == 0.0 {
        return (vec![0; 16], 0.0);
    }
    if f.terrain == Some(Terrain::Psychic) && mv.priority > 0 && def.grounded() {
        notes.push("Psychic Terrain bloqueia prioridade".into());
        return (vec![0; 16], 0.0);
    }
    let physical = mv.category == Category::Physical;

    // --- Poder base ---
    let mut bp_mods: Vec<u32> = Vec::new();
    let bp = mv.bp as u32;
    if converted && mv.ty() == Type::Normal && !atk.has_ability("normalize") {
        bp_mods.push(4915);
    }
    if atk.has_ability("technician") && bp <= 60 {
        bp_mods.push(6144);
    }
    if atk.has_ability("toughclaws") && mv.has_flag("contact") {
        bp_mods.push(5325);
    }
    if atk.has_ability("ironfist") && mv.has_flag("punch") {
        bp_mods.push(4915);
    }
    if atk.has_ability("strongjaw") && mv.has_flag("bite") {
        bp_mods.push(6144);
    }
    if atk.has_ability("megalauncher") && mv.has_flag("pulse") {
        bp_mods.push(6144);
    }
    if atk.has_ability("sharpness") && mv.has_flag("slicing") {
        bp_mods.push(6144);
    }
    if atk.has_ability("sheerforce") && !mv.secondary.is_empty() {
        bp_mods.push(5325);
    }
    if atk.has_ability("reckless") && mv.recoil.is_some() {
        bp_mods.push(4915);
    }
    if atk.has_ability("punkrock") && mv.has_flag("sound") {
        bp_mods.push(5325);
    }
    if atk.has_ability("steelyspirit") && mt == Type::Steel {
        bp_mods.push(6144);
    }
    if atk.has_ability("sandforce") && f.weather == Some(Weather::Sand) && matches!(mt, Type::Rock | Type::Ground | Type::Steel) {
        bp_mods.push(5325);
    }
    let pinch = atk.hp * 3 <= atk.max_hp;
    if pinch && matches!((atk.ability.as_str(), mt), ("blaze", Type::Fire) | ("torrent", Type::Water) | ("overgrow", Type::Grass) | ("swarm", Type::Bug)) {
        bp_mods.push(6144);
    }
    if f.helping_hand {
        bp_mods.push(6144);
    }
    if let Some(t) = f.terrain {
        if atk.grounded() && matches!((t, mt), (Terrain::Electric, Type::Electric) | (Terrain::Grassy, Type::Grass) | (Terrain::Psychic, Type::Psychic)) {
            bp_mods.push(5325);
        }
        if def.grounded() && t == Terrain::Misty && mt == Type::Dragon {
            bp_mods.push(2048);
        }
        if def.grounded() && t == Terrain::Grassy && matches!(mv.id.as_str(), "earthquake" | "bulldoze") {
            bp_mods.push(2048);
        }
    }
    // Itens de tipo (Charcoal etc. = 1.2) e placas
    if let Some(it) = &atk.item {
        if type_boost_item(it) == Some(mt) {
            bp_mods.push(4915);
        }
        if it == "muscleband" && physical {
            bp_mods.push(4505);
        }
        if it == "wiseglasses" && !physical {
            bp_mods.push(4505);
        }
        if it == "punchingglove" && mv.has_flag("punch") {
            bp_mods.push(4506);
        }
    }
    if !ignores_abilities(atk) {
        if def.has_ability("heatproof") && mt == Type::Fire {
            bp_mods.push(2048);
        }
        if def.has_ability("dryskin") && mt == Type::Fire {
            bp_mods.push(5120);
        }
    }
    let bp_final = modify(bp, chain(&bp_mods)).max(1);

    // --- Ataque ---
    let (astat, abstage) = match mv.override_offensive_stat.as_deref() {
        Some("def") => (atk.stats.def, atk.boosts.def),
        _ if mv.id == "foulplay" => (def.stats.atk, def.boosts.atk),
        _ if physical => (atk.stats.atk, atk.boosts.atk),
        _ => (atk.stats.spa, atk.boosts.spa),
    };
    let abstage = if crit && abstage < 0 { 0 } else { abstage };
    let abstage = if def.has_ability("unaware") && !ignores_abilities(atk) { 0 } else { abstage };
    let mut a = apply_stage(astat as u32, abstage);
    let mut a_mods: Vec<u32> = Vec::new();
    if physical && (atk.has_ability("hugepower") || atk.has_ability("purepower")) {
        a_mods.push(8192);
    }
    if physical && atk.has_ability("hustle") {
        a = modify(a, 6144);
    }
    if physical && atk.has_ability("guts") && atk.status.is_some() {
        a_mods.push(6144);
    }
    if !physical && atk.has_ability("solarpower") && f.weather == Some(Weather::Sun) {
        a_mods.push(6144);
    }
    if atk.has_ability("transistor") && mt == Type::Electric {
        a_mods.push(5325);
    }
    if atk.has_ability("dragonsmaw") && mt == Type::Dragon {
        a_mods.push(6144);
    }
    if atk.has_ability("waterbubble") && mt == Type::Water {
        a_mods.push(8192);
    }
    if atk.has_ability("rockypayload") && mt == Type::Rock {
        a_mods.push(6144);
    }
    if physical && atk.has_item("choiceband") {
        a_mods.push(6144);
    }
    if !physical && atk.has_item("choicespecs") {
        a_mods.push(6144);
    }
    if !ignores_abilities(atk) {
        if def.has_ability("thickfat") && matches!(mt, Type::Fire | Type::Ice) {
            a_mods.push(2048);
        }
        if def.has_ability("waterbubble") && mt == Type::Fire {
            a_mods.push(2048);
        }
        if def.has_ability("purifyingsalt") && mt == Type::Ghost {
            a_mods.push(2048);
        }
    }
    let a = modify(a, chain(&a_mods)).max(1);

    // --- Defesa ---
    let use_def = match mv.override_defensive_stat.as_deref() {
        Some("def") => true,
        Some("spd") => false,
        _ => physical,
    };
    let (dstat, dbstage) = if use_def { (def.stats.def, def.boosts.def) } else { (def.stats.spd, def.boosts.spd) };
    let dbstage = if crit && dbstage > 0 { 0 } else { dbstage };
    let dbstage = if atk.has_ability("unaware") || mv.has_flag("ignoredefensive") { 0 } else { dbstage };
    let mut d = apply_stage(dstat as u32, dbstage);
    if f.weather == Some(Weather::Sand) && !use_def && def.types.contains(&Type::Rock) {
        d = modify(d, 6144);
    }
    if f.weather == Some(Weather::Snow) && use_def && def.types.contains(&Type::Ice) {
        d = modify(d, 6144);
    }
    let mut d_mods: Vec<u32> = Vec::new();
    if def.has_item("assaultvest") && !use_def {
        d_mods.push(6144);
    }
    if def.has_item("eviolite") {
        d_mods.push(6144);
    }
    if !ignores_abilities(atk) && def.has_ability("furcoat") && use_def {
        d_mods.push(8192);
    }
    if !ignores_abilities(atk) && def.has_ability("marvelscale") && use_def && def.status.is_some() {
        d_mods.push(6144);
    }
    let d = modify(d, chain(&d_mods)).max(1);

    // --- Dano base ---
    let lvl = atk.level as u32;
    let base = ((2 * lvl / 5 + 2) * bp_final * a / d) / 50 + 2;
    let mut base = base;
    if f.doubles && f.spread {
        base = modify(base, 3072);
    }
    match (f.weather, mt) {
        (Some(Weather::Sun), Type::Fire) | (Some(Weather::Rain), Type::Water) => base = modify(base, 6144),
        (Some(Weather::Sun), Type::Water) | (Some(Weather::Rain), Type::Fire) => base = modify(base, 2048),
        _ => {}
    }
    if crit {
        base = base * 3 / 2;
    }

    // Modificadores finais (encadeados)
    let mut fin: Vec<u32> = Vec::new();
    let screen = if physical { f.reflect || f.aurora_veil } else { f.light_screen || f.aurora_veil };
    if screen && !crit && !atk.has_ability("infiltrator") {
        fin.push(if f.doubles { 2732 } else { 2048 });
    }
    if !ignores_abilities(atk) {
        if def.hp == def.max_hp && (def.has_ability("multiscale") || def.has_ability("shadowshield")) {
            fin.push(2048);
        }
        if eff > 1.0 && (def.has_ability("filter") || def.has_ability("solidrock") || def.has_ability("prismarmor")) {
            fin.push(3072);
        }
        if def.has_ability("fluffy") && mv.has_flag("contact") && mt != Type::Fire {
            fin.push(2048);
        }
        if def.has_ability("fluffy") && mt == Type::Fire && !mv.has_flag("contact") {
            fin.push(8192);
        }
        if def.has_ability("icescales") && !physical {
            fin.push(2048);
        }
        if def.has_ability("punkrock") && mv.has_flag("sound") {
            fin.push(2048);
        }
    }
    if eff < 1.0 && atk.has_ability("tintedlens") {
        fin.push(8192);
    }
    if crit && atk.has_ability("sniper") {
        fin.push(6144);
    }
    if atk.has_item("lifeorb") {
        fin.push(5324);
    }
    if eff > 1.0 && atk.has_item("expertbelt") {
        fin.push(4915);
    }
    if let Some(it) = &def.item {
        if eff > 1.0 && resist_berry(it) == Some(mt) {
            fin.push(2048);
        }
    }
    let fin_mod = chain(&fin);

    let stab = if atk.types.contains(&mt) {
        if atk.has_ability("adaptability") {
            8192
        } else {
            6144
        }
    } else {
        4096
    };
    let burn = atk.status == Some(Status::Brn) && physical && !atk.has_ability("guts") && mv.id != "facade";

    let rolls = (0..16u32)
        .map(|r| {
            let mut x = base * (100 - (15 - r)) / 100; // r=0 -> 85%, r=15 -> 100%
            x = modify(x, stab);
            let mut e = eff;
            while e >= 2.0 {
                x *= 2;
                e /= 2.0;
            }
            while e <= 0.5 && e > 0.0 {
                x /= 2;
                e *= 2.0;
            }
            if burn {
                x = modify(x, 2048);
            }
            if x == 0 {
                x = 1;
            }
            modify(x, fin_mod)
        })
        .collect();
    (rolls, eff)
}

fn type_boost_item(it: &str) -> Option<Type> {
    Some(match it {
        "charcoal" | "flameplate" => Type::Fire,
        "mysticwater" | "splashplate" => Type::Water,
        "magnet" | "zapplate" => Type::Electric,
        "miracleseed" | "meadowplate" => Type::Grass,
        "nevermeltice" | "icicleplate" => Type::Ice,
        "blackbelt" | "fistplate" => Type::Fighting,
        "poisonbarb" | "toxicplate" => Type::Poison,
        "softsand" | "earthplate" => Type::Ground,
        "sharpbeak" | "skyplate" => Type::Flying,
        "twistedspoon" | "mindplate" => Type::Psychic,
        "silverpowder" | "insectplate" => Type::Bug,
        "hardstone" | "stoneplate" => Type::Rock,
        "spelltag" | "spookyplate" => Type::Ghost,
        "dragonfang" | "dracoplate" => Type::Dragon,
        "blackglasses" | "dreadplate" => Type::Dark,
        "metalcoat" | "ironplate" => Type::Steel,
        "fairyfeather" | "pixieplate" => Type::Fairy,
        "silkscarf" => Type::Normal,
        _ => return None,
    })
}

fn resist_berry(it: &str) -> Option<Type> {
    Some(match it {
        "occaberry" => Type::Fire,
        "passhoberry" => Type::Water,
        "wacanberry" => Type::Electric,
        "rindoberry" => Type::Grass,
        "yacheberry" => Type::Ice,
        "chopleberry" => Type::Fighting,
        "kebiaberry" => Type::Poison,
        "shucaberry" => Type::Ground,
        "cobaberry" => Type::Flying,
        "payapaberry" => Type::Psychic,
        "tangaberry" => Type::Bug,
        "chartiberry" => Type::Rock,
        "kasibberry" => Type::Ghost,
        "habanberry" => Type::Dragon,
        "colburberry" => Type::Dark,
        "babiriberry" => Type::Steel,
        "roseliberry" => Type::Fairy,
        "chilanberry" => Type::Normal,
        _ => return None,
    })
}

/// 16 rolagens de dano para um acerto (uso em simulação). Retorna (rolagens, efetividade).
pub fn rolls(ds: &Dataset, atk: &Combatant, def: &Combatant, mv: &Move, f: &FieldCtx, crit: bool) -> (Vec<u32>, f32) {
    rolls_for(ds, atk, def, mv, f, crit, &mut Vec::new())
}

/// Cálculo completo de dano com distribuição e probabilidade de KO.
pub fn calculate(ds: &Dataset, atk: &Combatant, def: &Combatant, mv: &Move, f: &FieldCtx) -> DamageResult {
    let mut notes = Vec::new();
    if !mv.is_damaging() {
        return empty_result(mv, true, vec!["Golpe de status".into()]);
    }
    if mv.has_custom_bp || mv.ohko || mv.bp == 0 {
        notes.push("Poder variável/fixo não modelado; resultado indisponível".into());
        return empty_result(mv, false, notes);
    }
    let crit_stage = if mv.will_crit {
        4
    } else {
        mv.crit_ratio + if atk.has_ability("superluck") { 1 } else { 0 } + if atk.has_item("scopelens") || atk.has_item("razorclaw") { 1 } else { 0 }
    };
    let crit_immune = !ignores_abilities(atk) && (def.has_ability("battlearmor") || def.has_ability("shellarmor"));
    let cc = if crit_immune { 0.0 } else { crit_chance(crit_stage) };
    let (rolls, eff) = rolls_for(ds, atk, def, mv, f, false, &mut notes);
    let (crit_rolls, _) = rolls_for(ds, atk, def, mv, f, true, &mut Vec::new());

    let accuracy = match mv.acc {
        None => 1.0,
        Some(a) => {
            if atk.has_ability("noguard") || def.has_ability("noguard") {
                1.0
            } else {
                let mut acc = a as f64 / 100.0;
                if atk.has_ability("compoundeyes") {
                    acc *= 1.3;
                }
                if atk.has_ability("hustle") && mv.category == Category::Physical {
                    acc *= 0.8;
                }
                if atk.has_item("widelens") {
                    acc *= 1.1;
                }
                let stage = (atk.boosts.accuracy - def.boosts.evasion).clamp(-6, 6);
                let (n, d) = if stage >= 0 { (3 + stage as i32, 3) } else { (3, 3 - stage as i32) };
                (acc * n as f64 / d as f64).min(1.0)
            }
        }
    };
    let hits = mv.multihit.unwrap_or([1, 1]);
    let hit_dist = hit_count_dist(hits, atk.has_ability("skilllink"), atk.has_item("loadeddice"));

    let cap = def.hp.max(1) as u32;
    // Distribuição de um acerto (mistura crítico / não crítico)
    let mut one_hit = dist_from(&rolls, cap).into_iter().map(|(d, p)| (d, p * (1.0 - cc))).collect::<Vec<_>>();
    for (d, p) in dist_from(&crit_rolls, cap) {
        let p = p * cc;
        if p == 0.0 {
            continue;
        }
        match one_hit.iter_mut().find(|(x, _)| *x == d) {
            Some(e) => e.1 += p,
            None => one_hit.push((d, p)),
        }
    }
    // Distribuição de um uso (multi-hit + precisão)
    let mut one_use: Vec<(u32, f64)> = vec![(0, 1.0 - accuracy)];
    for (n, pn) in &hit_dist {
        let mut acc_d = vec![(0u32, 1.0)];
        for _ in 0..*n {
            acc_d = convolve(&acc_d, &one_hit, cap);
        }
        for (d, p) in acc_d {
            let p = p * pn * accuracy;
            match one_use.iter_mut().find(|(x, _)| *x == d) {
                Some(e) => e.1 += p,
                None => one_use.push((d, p)),
            }
        }
    }
    let sturdy = def.hp == def.max_hp && (def.has_ability("sturdy") && !ignores_abilities(atk) || def.has_item("focussash")) && hits == [1, 1];
    let mut by_hits = Vec::new();
    let mut cum = vec![(0u32, 1.0)];
    for n in 0..4 {
        cum = convolve(&cum, &one_use, cap);
        let mut p: f64 = cum.iter().filter(|(d, _)| *d >= cap).map(|(_, p)| p).sum();
        if n == 0 && sturdy {
            p = 0.0;
            notes.push("Sturdy/Focus Sash impede OHKO com HP cheio".into());
        }
        by_hits.push((p * 1e6).round() / 1e6);
    }
    let min_hits = by_hits.iter().position(|p| *p > 0.0).map(|i| i as u8 + 1);
    let lo_hits = hits[0] as u32;
    let hi_hits = hits[1] as u32;
    let min = rolls.iter().min().copied().unwrap_or(0) * lo_hits;
    let max = rolls.iter().max().copied().unwrap_or(0) * hi_hits;
    let mean_roll = rolls.iter().sum::<u32>() as f64 / 16.0 * (1.0 - cc) + crit_rolls.iter().sum::<u32>() as f64 / 16.0 * cc;
    let mean_hits: f64 = hit_dist.iter().map(|(n, p)| *n as f64 * p).sum();
    let mhp = def.max_hp.max(1) as f64;
    DamageResult {
        move_id: mv.id.clone(),
        supported: true,
        effectiveness: eff,
        min,
        max,
        min_pct: (min as f64 / mhp * 1000.0).round() / 10.0,
        max_pct: (max as f64 / mhp * 1000.0).round() / 10.0,
        expected: mean_roll * mean_hits * accuracy,
        rolls,
        crit_rolls,
        accuracy,
        crit_chance: cc,
        hits,
        ko: KoChance { by_hits, min_hits },
        notes,
    }
}

fn empty_result(mv: &Move, _supported: bool, notes: Vec<String>) -> DamageResult {
    DamageResult {
        move_id: mv.id.clone(),
        supported: _supported,
        effectiveness: 1.0,
        rolls: vec![],
        crit_rolls: vec![],
        min: 0,
        max: 0,
        min_pct: 0.0,
        max_pct: 0.0,
        expected: 0.0,
        accuracy: 1.0,
        crit_chance: 0.0,
        hits: [0, 0],
        ko: KoChance { by_hits: vec![0.0; 4], min_hits: None },
        notes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{calc_stats, fixtures::dataset, Ruleset};

    pub fn mon(species: &str, nature: &str, sp: Stats, ability: &str, item: Option<&str>) -> Combatant {
        let ds = dataset();
        let rs = Ruleset::builtin_singles();
        let s = ds.species(species).unwrap();
        let stats = calc_stats(&rs, &s.base, &sp, ds.nature(nature));
        Combatant {
            species: s.id.clone(),
            types: s.type_list(),
            level: 50,
            stats,
            boosts: Boosts::default(),
            ability: ability.into(),
            item: item.map(|x| x.into()),
            status: None,
            hp: stats.hp,
            max_hp: stats.hp,
        }
    }

    #[test]
    fn modify_rounds_half_down() {
        assert_eq!(modify(10, 6144), 15);
        assert_eq!(modify(3, 6144), 4); // 4.5 -> 4
        assert_eq!(modify(5, 6144), 7); // 7.5 -> 7
        assert_eq!(modify(100, 3072), 75);
    }

    #[test]
    fn hand_verified_reference_case() {
        // Caso conferido manualmente pela fórmula: Garchomp Adamant 32 Atk, Earthquake vs Incineroar 0 SP neutro.
        let ds = dataset();
        let a = mon("garchomp", "adamant", Stats { atk: 32, ..Default::default() }, "roughskin", None);
        let d = mon("incineroar", "serious", Stats::default(), "blaze", None);
        // Atk = floor((130+32+20)*1.1) = 200 ; Def = 90+20 = 110 ; HP = 95+75 = 170
        assert_eq!(a.stats.atk, 200);
        let r = calculate(ds, &a, &d, ds.move_("earthquake").unwrap(), &FieldCtx::default());
        assert_eq!(r.effectiveness, 2.0);
        // base = floor(floor(22*100*200/110)/50)+2 = 82 ; min: floor(82*0.85)=69 -> STAB 103 -> x2 = 206 ; max: 82 -> 123 -> 246
        assert_eq!((r.min, r.max), (206, 246));
        assert_eq!(r.ko.by_hits[0], 1.0);
        assert_eq!(r.rolls.len(), 16);
    }

    #[test]
    fn properties_monotonic_and_bounded() {
        let ds = dataset();
        let d = mon("incineroar", "serious", Stats::default(), "blaze", None);
        let eq = ds.move_("earthquake").unwrap();
        let mut prev = 0;
        for sp in [0u16, 8, 16, 32] {
            let a = mon("garchomp", "adamant", Stats { atk: sp, ..Default::default() }, "roughskin", None);
            let r = calculate(ds, &a, &d, eq, &FieldCtx::default());
            assert!(r.rolls.windows(2).all(|w| w[0] <= w[1]), "rolagens crescentes");
            assert!(r.max >= prev);
            prev = r.max;
            assert!((r.max as f64) <= (r.min as f64 + 4.0) / 0.85, "amplitude das rolagens ~15%");
        }
    }

    #[test]
    fn immunities_and_spread() {
        let ds = dataset();
        let a = mon("garchomp", "adamant", Stats::default(), "roughskin", None);
        let flyer = mon("corviknight", "serious", Stats::default(), "pressure", None);
        let eq = ds.move_("earthquake").unwrap();
        let r = calculate(ds, &a, &flyer, eq, &FieldCtx::default());
        assert_eq!(r.max, 0);
        assert_eq!(r.ko.min_hits, None);
        let d = mon("incineroar", "serious", Stats::default(), "blaze", None);
        let single = calculate(ds, &a, &d, eq, &FieldCtx { doubles: true, ..Default::default() });
        let spread = calculate(ds, &a, &d, eq, &FieldCtx { doubles: true, spread: true, ..Default::default() });
        assert!(spread.max < single.max);
        assert!((spread.max as f64 / single.max as f64 - 0.75).abs() < 0.03);
    }

    #[test]
    fn weather_terrain_screens_items() {
        let ds = dataset();
        let a = mon("charizard", "modest", Stats { spa: 32, ..Default::default() }, "blaze", None);
        let d = mon("garchomp", "serious", Stats::default(), "roughskin", None);
        let fl = ds.move_("flamethrower").unwrap();
        let base = calculate(ds, &a, &d, fl, &FieldCtx::default()).max;
        let sun = calculate(ds, &a, &d, fl, &FieldCtx { weather: Some(Weather::Sun), ..Default::default() }).max;
        let rain = calculate(ds, &a, &d, fl, &FieldCtx { weather: Some(Weather::Rain), ..Default::default() }).max;
        let ls = calculate(ds, &a, &d, fl, &FieldCtx { light_screen: true, ..Default::default() }).max;
        assert!(sun > base && rain < base && ls < base);
        let specs = mon("charizard", "modest", Stats { spa: 32, ..Default::default() }, "blaze", Some("choicespecs"));
        assert!(calculate(ds, &specs, &d, fl, &FieldCtx::default()).max > base);
    }

    #[test]
    fn ko_probability_consistent() {
        let ds = dataset();
        let a = mon("garchomp", "adamant", Stats { atk: 32, ..Default::default() }, "roughskin", None);
        let mut d = mon("incineroar", "serious", Stats::default(), "blaze", None);
        d.hp = 1;
        let r = calculate(ds, &a, &d, ds.move_("earthquake").unwrap(), &FieldCtx::default());
        assert!((r.ko.by_hits[0] - 1.0).abs() < 1e-9, "EQ tem 100% precisão");
        assert!(r.ko.by_hits.windows(2).all(|w| w[0] <= w[1] + 1e-12));
        let mut sash = d.clone();
        sash.hp = sash.max_hp;
        sash.item = Some("focussash".into());
        let weak = mon("garchomp", "adamant", Stats { atk: 32, ..Default::default() }, "roughskin", Some("choiceband"));
        let r2 = calculate(ds, &weak, &sash, ds.move_("earthquake").unwrap(), &FieldCtx::default());
        assert_eq!(r2.ko.by_hits[0], 0.0);
    }
}
