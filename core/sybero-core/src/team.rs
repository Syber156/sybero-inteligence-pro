//! Team Engine: legalidade, análise de tipos, avaliação 0–100 por critérios mensuráveis,
//! matriz de matchups, Team Builder (busca em feixe + busca local) e Team Optimizer.
//! Desenvolvido por Marcelo de Oliveira Lima

use crate::battle::PokemonSet;
use crate::damage::{self, Combatant, FieldCtx};
use crate::data::{calc_stats, to_id, Dataset, Ruleset};
use crate::meta::MetaDataset;
use crate::model::*;
use crate::session::OpponentMon;
use rand::{rngs::SmallRng, seq::SliceRandom, SeedableRng};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Issue {
    pub member: Option<usize>,
    pub code: String,
    pub message: String,
}

fn issue(m: Option<usize>, code: &str, msg: String) -> Issue {
    Issue { member: m, code: code.into(), message: msg }
}

/// Validação de legalidade completa conforme ruleset e dataset.
pub fn validate(ds: &Dataset, rs: &Ruleset, team: &[PokemonSet]) -> Vec<Issue> {
    let mut out = Vec::new();
    if team.is_empty() {
        out.push(issue(None, "empty", "Time vazio".into()));
    }
    if team.len() > rs.bring {
        out.push(issue(None, "size", format!("Máximo de {} Pokémon", rs.bring)));
    }
    let mut bases = HashSet::new();
    let mut items = HashSet::new();
    for (i, s) in team.iter().enumerate() {
        let Some(sp) = ds.species(&s.species) else {
            out.push(issue(Some(i), "species", format!("Espécie inexistente no dataset: {}", s.species)));
            continue;
        };
        if sp.is_mega {
            out.push(issue(Some(i), "mega-form", format!("{}: registre a forma base com a Mega Stone", sp.name)));
        }
        if sp.tags.iter().any(|t| rs.banned_tags.contains(t)) || rs.banned_species.iter().any(|b| to_id(b) == sp.id) {
            out.push(issue(Some(i), "banned-species", format!("{} proibido no regulamento", sp.name)));
        }
        if rs.species_clause && !bases.insert(sp.base_species.clone()) {
            out.push(issue(Some(i), "species-clause", format!("Espécie repetida: {}", sp.name)));
        }
        let ab = to_id(&s.ability);
        if !sp.abilities.contains(&ab) {
            out.push(issue(Some(i), "ability", format!("{}: habilidade inválida '{}'", sp.name, s.ability)));
        }
        if let Some(it) = &s.item {
            let id = to_id(it);
            match ds.item(&id) {
                None => out.push(issue(Some(i), "item", format!("Item indisponível: {it}"))),
                Some(_) if rs.banned_items.iter().any(|b| to_id(b) == id) => out.push(issue(Some(i), "banned-item", format!("Item proibido: {it}"))),
                _ => {}
            }
            if rs.item_clause && !items.insert(id) {
                out.push(issue(Some(i), "item-clause", format!("Item repetido: {it}")));
            }
        }
        if s.moves.is_empty() || s.moves.len() > 4 {
            out.push(issue(Some(i), "moves-count", format!("{}: 1 a 4 golpes", sp.name)));
        }
        let mut seen = HashSet::new();
        for m in &s.moves {
            let id = to_id(m);
            if !seen.insert(id.clone()) {
                out.push(issue(Some(i), "move-dup", format!("{}: golpe repetido {m}", sp.name)));
            }
            if ds.move_(&id).is_none() {
                out.push(issue(Some(i), "move", format!("Golpe indisponível: {m}")));
            } else if !ds.can_learn(&sp.id, &id) {
                out.push(issue(Some(i), "learnset", format!("{} não aprende {m}", sp.name)));
            }
            if rs.banned_moves.iter().any(|b| to_id(b) == id) {
                out.push(issue(Some(i), "banned-move", format!("Golpe proibido: {m}")));
            }
        }
        if ds.nature(&s.nature).is_none() {
            out.push(issue(Some(i), "nature", format!("Natureza inválida: {}", s.nature)));
        }
        for st in Stat::ALL {
            if s.sp.get(st) > rs.sp_max_stat {
                out.push(issue(Some(i), "sp-stat", format!("{}: máximo {} pontos por atributo", sp.name, rs.sp_max_stat)));
                break;
            }
        }
        if s.sp.total() > rs.sp_max_total as u32 {
            out.push(issue(Some(i), "sp-total", format!("{}: total {} > {}", sp.name, s.sp.total(), rs.sp_max_total)));
        }
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypeRow {
    pub attacking: Type,
    pub weak: u8,
    pub resist: u8,
    pub immune: u8,
    pub multipliers: Vec<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypeAnalysis {
    pub defensive: Vec<TypeRow>,
    pub shared_weaknesses: Vec<Type>,
    pub offensive: Vec<(Type, f32)>,
    pub uncovered: Vec<Type>,
}

fn member_types(ds: &Dataset, s: &PokemonSet) -> Vec<Type> {
    ds.species(&s.species).map(|x| x.type_list()).unwrap_or_default()
}

fn defensive_mult(ds: &Dataset, s: &PokemonSet, atk: Type) -> f32 {
    let mut m = ds.effectiveness_vs(atk, &member_types(ds, s));
    let ab = to_id(&s.ability);
    let imm = matches!(
        (ab.as_str(), atk),
        ("levitate", Type::Ground)
            | ("flashfire", Type::Fire)
            | ("waterabsorb", Type::Water)
            | ("stormdrain", Type::Water)
            | ("voltabsorb", Type::Electric)
            | ("lightningrod", Type::Electric)
            | ("motordrive", Type::Electric)
            | ("sapsipper", Type::Grass)
            | ("eartheater", Type::Ground)
            | ("wellbakedbody", Type::Fire)
            | ("dryskin", Type::Water)
    );
    if imm {
        m = 0.0;
    }
    if ab == "thickfat" && matches!(atk, Type::Fire | Type::Ice) {
        m *= 0.5;
    }
    m
}

pub fn type_analysis(ds: &Dataset, team: &[PokemonSet]) -> TypeAnalysis {
    let mut defensive = Vec::new();
    let mut shared = Vec::new();
    for t in Type::ALL {
        let mults: Vec<f32> = team.iter().map(|s| defensive_mult(ds, s, t)).collect();
        let (w, r, i) = (
            mults.iter().filter(|m| **m > 1.0).count() as u8,
            mults.iter().filter(|m| **m > 0.0 && **m < 1.0).count() as u8,
            mults.iter().filter(|m| **m == 0.0).count() as u8,
        );
        if w >= 3 || (w >= 2 && r + i == 0) {
            shared.push(t);
        }
        defensive.push(TypeRow { attacking: t, weak: w, resist: r, immune: i, multipliers: mults });
    }
    let mut offensive = Vec::new();
    let mut uncovered = Vec::new();
    for def in Type::ALL {
        let best = team
            .iter()
            .flat_map(|s| s.moves.iter())
            .filter_map(|m| ds.move_(m))
            .filter(|m| m.is_damaging() && m.bp > 0)
            .map(|m| ds.effectiveness(m.ty(), def))
            .fold(0.0f32, f32::max);
        if best < 2.0 {
            uncovered.push(def);
        }
        offensive.push((def, best));
    }
    TypeAnalysis { defensive, shared_weaknesses: shared, offensive, uncovered }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Dimension {
    pub id: String,
    pub name: String,
    pub score: f32,
    pub weight: f32,
    pub rationale: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeamScore {
    pub total: u8,
    pub grade: String,
    pub dimensions: Vec<Dimension>,
    pub confidence: f32,
    pub limitations: Vec<String>,
}

pub fn grade(total: u8) -> &'static str {
    match total {
        95..=100 => "S+",
        90..=94 => "S",
        80..=89 => "A",
        70..=79 => "B",
        60..=69 => "C",
        _ => "D",
    }
}

const SPEED_CONTROL: [&str; 9] = ["tailwind", "trickroom", "icywind", "electroweb", "thunderwave", "scaryface", "bulldoze", "rocktomb", "stringshot"];
const PIVOT: [&str; 5] = ["uturn", "voltswitch", "flipturn", "partingshot", "teleport"];
const RECOVERY_ITEMS: [&str; 4] = ["leftovers", "sitrusberry", "blacksludge", "shellbell"];

/// Avaliação 0–100 (metodologia em SPEC.md §Avaliação). Mesma entrada => mesma nota.
pub fn evaluate(ds: &Dataset, rs: &Ruleset, team: &[PokemonSet], meta: Option<&MetaDataset>) -> TeamScore {
    let ta = type_analysis(ds, team);
    let n = team.len().max(1) as f32;
    let stats: Vec<Stats> = team.iter().filter_map(|s| ds.species(&s.species).map(|sp| calc_stats(rs, &sp.base, &s.sp, ds.nature(&s.nature)))).collect();
    let moves: Vec<&crate::data::Move> = team.iter().flat_map(|s| s.moves.iter()).filter_map(|m| ds.move_(m)).collect();
    let has = |ids: &[&str]| team.iter().flat_map(|s| s.moves.iter()).filter(|m| ids.contains(&to_id(m).as_str())).count();
    let mut dims = Vec::new();
    let mut lim = Vec::new();

    // Ofensiva: cobertura SE (60) + força ofensiva média (40)
    let covered = 18 - ta.uncovered.len();
    let off_stat = stats.iter().map(|s| s.atk.max(s.spa) as f32).sum::<f32>() / n;
    let off = (covered as f32 / 18.0) * 60.0 + (off_stat / 200.0).min(1.0) * 40.0;
    dims.push(Dimension {
        id: "offense".into(),
        name: "Ofensiva".into(),
        score: off,
        weight: 0.18,
        rationale: format!("{covered}/18 tipos atingidos com superefetividade; ataque médio {off_stat:.0}"),
    });

    // Defensiva: saldo resistências/imunidades vs fraquezas por tipo atacante; penalidade por fraquezas compartilhadas
    let per: f32 = ta.defensive.iter().map(|r| (50.0 + 15.0 * (r.resist as f32 + 1.5 * r.immune as f32 - r.weak as f32)).clamp(0.0, 100.0)).sum::<f32>() / 18.0;
    let defs = (per - 8.0 * ta.shared_weaknesses.len() as f32).clamp(0.0, 100.0);
    dims.push(Dimension {
        id: "defense".into(),
        name: "Defensiva".into(),
        score: defs,
        weight: 0.16,
        rationale: format!(
            "{} fraqueza(s) compartilhada(s): {}",
            ta.shared_weaknesses.len(),
            ta.shared_weaknesses.iter().map(|t| t.name()).collect::<Vec<_>>().join(", ")
        ),
    });

    // Velocidade: fração com Speed >= 120 (efetiva no nível do ruleset), controle de velocidade e prioridade
    let fast = stats.iter().filter(|s| s.spe >= 120).count() as f32 / n;
    let ctrl = has(&SPEED_CONTROL).min(2) as f32 * 15.0;
    let prio = moves.iter().filter(|m| m.priority > 0 && m.is_damaging()).count().min(2) as f32 * 10.0;
    let spd = (fast * 50.0 + ctrl + prio).min(100.0);
    dims.push(Dimension {
        id: "speed".into(),
        name: "Velocidade".into(),
        score: spd,
        weight: 0.12,
        rationale: format!(
            "{:.0}% rápidos (≥120), {} golpe(s) de controle, {} prioridade(s)",
            fast * 100.0,
            has(&SPEED_CONTROL),
            moves.iter().filter(|m| m.priority > 0 && m.is_damaging()).count()
        ),
    });

    // Sinergia: fraquezas de cada membro cobertas por resistência/imunidade de outro
    let mut cov = 0.0;
    let mut tot = 0.0;
    for (i, s) in team.iter().enumerate() {
        for t in Type::ALL {
            if defensive_mult(ds, s, t) > 1.0 {
                tot += 1.0;
                if team.iter().enumerate().any(|(j, o)| j != i && defensive_mult(ds, o, t) < 1.0) {
                    cov += 1.0;
                }
            }
        }
    }
    let syn = if tot > 0.0 { cov / tot * 100.0 } else { 100.0 };
    dims.push(Dimension {
        id: "synergy".into(),
        name: "Sinergia".into(),
        score: syn,
        weight: 0.14,
        rationale: format!("{cov:.0}/{tot:.0} fraquezas cobertas por parceiros"),
    });

    // Flexibilidade: equilíbrio físico/especial, pivôs, Protect (doubles), diversidade de categorias de golpes
    let phys = moves.iter().filter(|m| m.category == Category::Physical).count() as f32;
    let spec = moves.iter().filter(|m| m.category == Category::Special).count() as f32;
    let balance = if phys + spec > 0.0 { phys.min(spec) / phys.max(spec).max(1.0) } else { 0.0 };
    let protect = team.iter().filter(|s| s.moves.iter().any(|m| to_id(m) == "protect")).count() as f32 / n;
    let status_moves = moves.iter().filter(|m| m.category == Category::Status).count().min(6) as f32 / 6.0;
    let flex = balance * 40.0
        + (has(&PIVOT).min(2) as f32) * 10.0
        + if rs.format == Format::Doubles { protect * 25.0 } else { 25.0 * (has(&["protect", "substitute"]) > 0) as u8 as f32 }
        + status_moves * 15.0;
    dims.push(Dimension {
        id: "flexibility".into(),
        name: "Flexibilidade".into(),
        score: flex.min(100.0),
        weight: 0.10,
        rationale: format!("Físico {phys:.0} / Especial {spec:.0}; {} pivô(s)", has(&PIVOT)),
    });

    // Consistência: precisão média ponderada dos golpes ofensivos
    let dmg: Vec<&&crate::data::Move> = moves.iter().filter(|m| m.is_damaging()).collect();
    let acc = if dmg.is_empty() { 0.0 } else { dmg.iter().map(|m| m.acc.map(|a| a as f32).unwrap_or(100.0)).sum::<f32>() / dmg.len() as f32 };
    let cons = ((acc - 70.0) / 30.0 * 100.0).clamp(0.0, 100.0);
    dims.push(Dimension {
        id: "consistency".into(), name: "Consistência".into(), score: cons, weight: 0.10, rationale: format!("Precisão média {acc:.1}%")
    });

    // Resistência ao meta
    let (meta_score, meta_note) = match meta {
        Some(m) if !m.pokemon.is_empty() => {
            let threats = m.top(12);
            let mut ok = 0.0;
            for (sp, _) in &threats {
                let Some(t) = ds.species(sp) else { continue };
                let stab = t.type_list();
                let resists = team.iter().any(|s| stab.iter().all(|ty| defensive_mult(ds, s, *ty) < 1.0));
                let hits = team
                    .iter()
                    .flat_map(|s| s.moves.iter())
                    .filter_map(|mv| ds.move_(mv))
                    .any(|mv| mv.is_damaging() && ds.effectiveness_vs(mv.ty(), &stab) >= 2.0);
                ok += (resists as u8 as f32) * 0.5 + (hits as u8 as f32) * 0.5;
            }
            (ok / threats.len().max(1) as f32 * 100.0, format!("{} ameaças do meta ({})", threats.len(), m.meta.source))
        }
        _ => {
            lim.push("Sem dados de meta importados: dimensão 'Resistência ao meta' neutra (50) e confiança reduzida".into());
            (50.0, "sem dados de meta".into())
        }
    };
    dims.push(Dimension { id: "meta".into(), name: "Resistência ao meta".into(), score: meta_score, weight: 0.12, rationale: meta_note });

    // Recuperação
    let heal_moves = moves.iter().filter(|m| m.heal.is_some() || m.drain.is_some()).count() as f32;
    let items_r = team.iter().filter(|s| s.item.as_deref().map(|i| RECOVERY_ITEMS.contains(&to_id(i).as_str())).unwrap_or(false)).count() as f32;
    let regen = team.iter().filter(|s| to_id(&s.ability) == "regenerator").count() as f32;
    let rec = (heal_moves * 20.0 + items_r * 15.0 + regen * 20.0).min(100.0);
    dims.push(Dimension {
        id: "recovery".into(),
        name: "Recuperação".into(),
        score: rec,
        weight: 0.08,
        rationale: format!("{heal_moves:.0} golpe(s) de cura/dreno, {items_r:.0} item(ns), {regen:.0} Regenerator"),
    });

    let total = dims.iter().map(|d| d.score * d.weight).sum::<f32>() / dims.iter().map(|d| d.weight).sum::<f32>();
    if team.len() < rs.bring {
        lim.push(format!("Time incompleto ({}/{})", team.len(), rs.bring));
    }
    lim.push("Nota heurística por critérios estáticos; não é taxa de vitória observada".into());
    let data_q = if ds.meta.validation == "verified" { 1.0 } else { 0.7 };
    let confidence = data_q * if meta.is_some() { 1.0 } else { 0.8 };
    let t = total.round().clamp(0.0, 100.0) as u8;
    TeamScore { total: t, grade: grade(t).into(), dimensions: dims, confidence, limitations: lim }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchupCell {
    pub member: String,
    pub opponent: String,
    pub best_out_pct: f64,
    pub best_in_pct: f64,
    pub faster: Option<bool>,
}

/// Matriz de matchups: melhor dano causado/recebido contra cada adversário (hipótese padrão para o oponente).
pub fn matchup_matrix(ds: &Dataset, rs: &Ruleset, team: &[PokemonSet], opponents: &[String]) -> Vec<MatchupCell> {
    let mk = |s: &PokemonSet| -> Option<Combatant> {
        let sp = ds.species(&s.species)?;
        let st = calc_stats(rs, &sp.base, &s.sp, ds.nature(&s.nature));
        Some(Combatant {
            species: sp.id.clone(),
            types: sp.type_list(),
            level: rs.level,
            stats: st,
            boosts: Boosts::default(),
            ability: to_id(&s.ability),
            item: s.item.as_ref().map(|i| to_id(i)),
            status: None,
            hp: st.hp,
            max_hp: st.hp,
        })
    };
    let f = FieldCtx { doubles: rs.format == Format::Doubles, ..Default::default() };
    let mut out = Vec::new();
    for o in opponents {
        let Some((oset, _)) = crate::belief::default_hypothesis(ds, rs, &OpponentMon { species: o.clone(), ..Default::default() }) else { continue };
        let Some(oc) = mk(&oset) else { continue };
        for s in team {
            let Some(mc) = mk(s) else { continue };
            let best = |a: &Combatant, d: &Combatant, mv: &[String]| {
                mv.iter().filter_map(|m| ds.move_(m)).map(|m| damage::calculate(ds, a, d, m, &f).max_pct).fold(0.0, f64::max)
            };
            out.push(MatchupCell {
                member: mc.species.clone(),
                opponent: oc.species.clone(),
                best_out_pct: best(&mc, &oc, &s.moves),
                best_in_pct: best(&oc, &mc, &oset.moves),
                faster: if mc.stats.spe == oc.stats.spe { None } else { Some(mc.stats.spe > oc.stats.spe) },
            });
        }
    }
    out
}

// ---------------- Builder ----------------

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BuildMode {
    Meta,
    Inventory,
    Required,
    Optimize,
    Acquire,
    AntiArchetype,
    Balanced,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Archetype {
    Balance,
    HyperOffense,
    BulkyOffense,
    Stall,
    Rain,
    Sun,
    Sand,
    TrickRoom,
    AntiMeta,
    Hybrid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildRequest {
    pub mode: BuildMode,
    #[serde(default)]
    pub archetype: Option<Archetype>,
    #[serde(default)]
    pub required: Vec<String>,
    #[serde(default)]
    pub banned: Vec<String>,
    /// Sets do inventário (modo Inventory) ou time base (modo Optimize).
    #[serde(default)]
    pub pool: Vec<PokemonSet>,
    #[serde(default)]
    pub allowed_items: Option<Vec<String>>,
    #[serde(default = "three")]
    pub results: usize,
    #[serde(default = "beam")]
    pub beam_width: usize,
    #[serde(default)]
    pub seed: u64,
}
fn three() -> usize {
    3
}
fn beam() -> usize {
    6
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuiltTeam {
    pub members: Vec<PokemonSet>,
    pub roles: Vec<String>,
    pub score: TeamScore,
    pub leads: Vec<String>,
    pub acquisitions: Vec<String>,
    pub issues: Vec<Issue>,
    pub threats: Vec<String>,
}

const ITEM_PREF: [&str; 12] = [
    "sitrusberry",
    "leftovers",
    "lifeorb",
    "focussash",
    "choicescarf",
    "choiceband",
    "choicespecs",
    "assaultvest",
    "rockyhelmet",
    "lumberry",
    "mentalherb",
    "expertbelt",
];

/// Gera um set coerente e legal para a espécie (heurístico, para construção de times).
pub fn generate_set(ds: &Dataset, rs: &Ruleset, species: &str, arch: Option<Archetype>) -> Option<PokemonSet> {
    let sp = ds.species(species)?;
    let tr = arch == Some(Archetype::TrickRoom);
    let physical = sp.base.atk >= sp.base.spa;
    let (mut set, _) = crate::belief::default_hypothesis(ds, rs, &OpponentMon { species: sp.id.clone(), ..Default::default() })?;
    let mut moves: Vec<String> = set.moves.iter().filter(|m| ds.move_(m).map(|x| x.is_damaging()).unwrap_or(false)).take(3).cloned().collect();
    let support: &[&str] = match (rs.format, arch) {
        (_, Some(Archetype::TrickRoom)) => &["trickroom", "protect"],
        (Format::Doubles, _) => &["fakeout", "tailwind", "followme", "ragepowder", "protect"],
        (Format::Singles, Some(Archetype::Stall)) => &["recover", "roost", "slackoff", "toxic", "protect"],
        (Format::Singles, _) => &["swordsdance", "nastyplot", "stealthrock", "uturn", "voltswitch"],
    };
    for s in support {
        if moves.len() < 4 && ds.can_learn(&sp.id, s) && !moves.iter().any(|m| m == s) {
            moves.push(s.to_string());
        }
    }
    for m in &set.moves {
        if moves.len() < 4 && !moves.contains(m) {
            moves.push(m.clone());
        }
    }
    set.moves = moves;
    let max = rs.sp_max_stat;
    let rest = rs.sp_max_total.saturating_sub(2 * max);
    set.sp = if tr {
        if physical {
            Stats { hp: max, atk: max, def: rest, ..Default::default() }
        } else {
            Stats { hp: max, spa: max, spd: rest, ..Default::default() }
        }
    } else if arch == Some(Archetype::Stall) {
        Stats { hp: max, def: max / 2 + rest / 2, spd: max - max / 2 + rest - rest / 2, ..Default::default() }
    } else {
        set.sp
    };
    set.nature = match (tr, physical, arch) {
        (true, true, _) => "brave",
        (true, false, _) => "quiet",
        (_, _, Some(Archetype::Stall)) => "calm",
        (_, true, _) => "jolly",
        (_, false, _) => "timid",
    }
    .into();
    if set.sp.spe == 0 && !tr {
        set.nature = if physical { "adamant".into() } else { "modest".into() };
    }
    set.item = None;
    Some(set)
}

fn archetype_bonus(ds: &Dataset, team: &[PokemonSet], arch: Option<Archetype>) -> f32 {
    let Some(a) = arch else { return 0.0 };
    let abil = |ids: &[&str]| team.iter().filter(|s| ids.contains(&to_id(&s.ability).as_str())).count() as f32;
    let mvs = |ids: &[&str]| team.iter().flat_map(|s| s.moves.iter()).filter(|m| ids.contains(&to_id(m).as_str())).count() as f32;
    let typ = |t: Type| team.iter().filter(|s| member_types(ds, s).contains(&t)).count() as f32;
    let bases: Vec<Stats> = team.iter().filter_map(|s| ds.species(&s.species).map(|x| x.base)).collect();
    let avg = |f: fn(&Stats) -> u16| if bases.is_empty() { 0.0 } else { bases.iter().map(|b| f(b) as f32).sum::<f32>() / bases.len() as f32 };
    match a {
        Archetype::Rain => abil(&["drizzle"]).min(1.0) * 8.0 + abil(&["swiftswim"]) * 2.0 + typ(Type::Water) * 1.0,
        Archetype::Sun => abil(&["drought", "megasol"]).min(1.0) * 8.0 + abil(&["chlorophyll", "solarpower", "protosynthesis"]) * 2.0 + typ(Type::Fire),
        Archetype::Sand => {
            abil(&["sandstream"]).min(1.0) * 8.0 + abil(&["sandrush", "sandforce"]) * 2.0 + (typ(Type::Rock) + typ(Type::Ground) + typ(Type::Steel)) * 0.5
        }
        Archetype::TrickRoom => mvs(&["trickroom"]).min(2.0) * 5.0 + (100.0 - avg(|b| b.spe)).max(0.0) / 10.0,
        Archetype::HyperOffense => (avg(|b| b.atk.max(b.spa)) - 90.0).max(0.0) / 5.0 + (avg(|b| b.spe) - 80.0).max(0.0) / 6.0,
        Archetype::Stall => {
            mvs(&["recover", "roost", "slackoff", "softboiled", "moonlight", "wish", "protect"]) * 1.5
                + (avg(|b| b.hp + b.def / 2 + b.spd / 2) - 150.0).max(0.0) / 10.0
        }
        Archetype::BulkyOffense => (avg(|b| b.hp + b.def / 2 + b.spd / 2) - 150.0).max(0.0) / 15.0 + (avg(|b| b.atk.max(b.spa)) - 90.0).max(0.0) / 8.0,
        Archetype::Balance | Archetype::AntiMeta | Archetype::Hybrid => 0.0,
    }
}

/// Atribui itens distintos (Item Clause) e Mega Stone quando disponível e permitida.
fn assign_items(ds: &Dataset, rs: &Ruleset, team: &mut [PokemonSet], allowed: Option<&[String]>) {
    let ok = |id: &str| {
        ds.item(id).is_some() && allowed.map(|a| a.iter().any(|x| to_id(x) == id)).unwrap_or(true) && !rs.banned_items.iter().any(|b| to_id(b) == id)
    };
    let mut used: HashSet<String> = team.iter().filter_map(|s| s.item.as_ref().map(|i| to_id(i))).collect();
    let mut megas = team.iter().filter(|s| s.item.as_deref().map(|i| ds.item(i).and_then(|x| x.mega_stone.as_ref()).is_some()).unwrap_or(false)).count();
    for s in team.iter_mut() {
        if s.item.is_some() {
            continue;
        }
        if megas < 1 {
            if let Some(stone) = ds
                .items
                .iter()
                .find(|it| it.mega_stone.as_ref().map(|m| m.contains_key(&to_id(&s.species))).unwrap_or(false) && ok(&it.id) && !used.contains(&it.id))
            {
                s.item = Some(stone.id.clone());
                used.insert(stone.id.clone());
                megas += 1;
                continue;
            }
        }
        let choice_ok = !s.moves.iter().any(|m| ds.move_(m).map(|x| x.category == Category::Status).unwrap_or(false));
        let physical = s.moves.iter().filter_map(|m| ds.move_(m)).filter(|m| m.category == Category::Physical).count()
            >= s.moves.iter().filter_map(|m| ds.move_(m)).filter(|m| m.category == Category::Special).count();
        for it in ITEM_PREF {
            if used.contains(it) || !ok(it) {
                continue;
            }
            if it.starts_with("choice") && !choice_ok {
                continue;
            }
            if (it == "choiceband" && !physical) || (it == "choicespecs" && physical) || (it == "assaultvest" && !choice_ok) {
                continue;
            }
            s.item = Some(it.to_string());
            used.insert(it.to_string());
            break;
        }
    }
}

fn roles(ds: &Dataset, rs: &Ruleset, s: &PokemonSet) -> Vec<String> {
    let mut r = Vec::new();
    let Some(sp) = ds.species(&s.species) else { return r };
    let st = calc_stats(rs, &sp.base, &s.sp, ds.nature(&s.nature));
    let ids: Vec<String> = s.moves.iter().map(|m| to_id(m)).collect();
    let any = |xs: &[&str]| ids.iter().any(|m| xs.contains(&m.as_str()));
    if st.atk >= st.spa && st.atk >= 120 {
        r.push("Atacante físico".into());
    }
    if st.spa > st.atk && st.spa >= 120 {
        r.push("Atacante especial".into());
    }
    if any(&SPEED_CONTROL) {
        r.push("Controle de velocidade".into());
    }
    if any(&["followme", "ragepowder", "fakeout", "helpinghand"]) {
        r.push("Suporte".into());
    }
    if matches!(to_id(&s.ability).as_str(), "drizzle" | "drought" | "sandstream" | "snowwarning" | "megasol") {
        r.push("Clima".into());
    }
    if any(&PIVOT) || to_id(&s.ability) == "intimidate" {
        r.push("Pivô".into());
    }
    if st.hp as u32 + st.def as u32 + st.spd as u32 >= 400 {
        r.push("Defensivo".into());
    }
    if r.is_empty() {
        r.push("Utilitário".into());
    }
    r
}

fn leads(ds: &Dataset, rs: &Ruleset, team: &[PokemonSet]) -> Vec<String> {
    let mut v: Vec<(i32, String)> = team
        .iter()
        .map(|s| {
            let ids: Vec<String> = s.moves.iter().map(|m| to_id(m)).collect();
            let mut p = 0;
            if ids.contains(&"fakeout".to_string()) {
                p += 3;
            }
            if ids.iter().any(|m| m == "tailwind" || m == "trickroom") {
                p += 3;
            }
            if matches!(to_id(&s.ability).as_str(), "intimidate" | "drizzle" | "drought" | "sandstream" | "snowwarning") {
                p += 2;
            }
            if ids.iter().any(|m| m == "stealthrock") {
                p += 2;
            }
            let spe = ds.species(&s.species).map(|x| x.base.spe as i32).unwrap_or(0);
            (p * 100 + spe, ds.species(&s.species).map(|x| x.name.clone()).unwrap_or(s.species.clone()))
        })
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.into_iter().take(rs.format.active_slots()).map(|x| x.1).collect()
}

fn team_value(ds: &Dataset, rs: &Ruleset, team: &[PokemonSet], meta: Option<&MetaDataset>, arch: Option<Archetype>) -> f32 {
    evaluate(ds, rs, team, meta).dimensions.iter().map(|d| d.score * d.weight).sum::<f32>() + archetype_bonus(ds, team, arch)
}

/// Pool de candidatos legais do dataset (formas base; Megas via Stone).
fn dataset_pool(ds: &Dataset, rs: &Ruleset, arch: Option<Archetype>, banned: &[String]) -> Vec<PokemonSet> {
    ds.species
        .iter()
        .filter(|s| {
            !s.is_mega
                && s.required_item.is_none()
                && !s.tags.iter().any(|t| rs.banned_tags.contains(t))
                && !banned.iter().any(|b| to_id(b) == s.id)
                && s.base.total() >= 400
        })
        .filter_map(|s| generate_set(ds, rs, &s.id, arch))
        .filter(|s| s.moves.len() >= 2)
        .collect()
}

/// Team Builder: busca em feixe sobre composição + busca local. Determinístico para a mesma semente.
pub fn build(ds: &Dataset, rs: &Ruleset, req: &BuildRequest, meta: Option<&MetaDataset>) -> Vec<BuiltTeam> {
    let arch = req.archetype;
    let mut rng = SmallRng::seed_from_u64(req.seed);
    let inv_mode = matches!(req.mode, BuildMode::Inventory);
    let mut pool: Vec<PokemonSet> = if inv_mode { req.pool.clone() } else { dataset_pool(ds, rs, arch, &req.banned) };
    pool.retain(|s| !req.banned.iter().any(|b| to_id(b) == to_id(&s.species)));
    if matches!(req.mode, BuildMode::Meta | BuildMode::AntiArchetype) {
        if let Some(m) = meta {
            pool.sort_by(|a, b| m.entry(&b.species).map(|e| e.usage).unwrap_or(0.0).partial_cmp(&m.entry(&a.species).map(|e| e.usage).unwrap_or(0.0)).unwrap());
        }
    }
    // Pré-filtra candidatos por valor individual (limita custo combinatório)
    let mut indiv: Vec<(f32, PokemonSet)> = pool.into_iter().map(|s| (team_value(ds, rs, std::slice::from_ref(&s), meta, arch), s)).collect();
    indiv.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    let cap = if inv_mode { indiv.len() } else { 60 };
    let mut cands: Vec<PokemonSet> = indiv.into_iter().take(cap).map(|x| x.1).collect();
    cands.shuffle(&mut rng);
    let mut start: Vec<PokemonSet> = Vec::new();
    for r in &req.required {
        let id = to_id(r);
        let s = req.pool.iter().find(|p| to_id(&p.species) == id).cloned().or_else(|| generate_set(ds, rs, &id, arch));
        if let Some(s) = s {
            start.push(s);
        }
    }
    if matches!(req.mode, BuildMode::Optimize) && start.is_empty() {
        start = req.pool.clone();
    }
    let size = rs.bring;
    let bases = |t: &[PokemonSet]| t.iter().filter_map(|s| ds.species(&s.species).map(|x| x.base_species.clone())).collect::<HashSet<_>>();
    let mut beam: Vec<Vec<PokemonSet>> = vec![start.into_iter().take(size).collect()];
    while beam[0].len() < size {
        let mut next: Vec<(f32, Vec<PokemonSet>)> = Vec::new();
        for t in &beam {
            let used = bases(t);
            for c in &cands {
                let b = ds.species(&c.species).map(|x| x.base_species.clone()).unwrap_or_default();
                if used.contains(&b) {
                    continue;
                }
                let mut nt = t.clone();
                nt.push(c.clone());
                next.push((team_value(ds, rs, &nt, meta, arch), nt));
            }
        }
        if next.is_empty() {
            break;
        }
        next.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
        let mut seen = HashSet::new();
        beam = next
            .into_iter()
            .filter(|(_, t)| {
                let mut k: Vec<String> = t.iter().map(|s| s.species.clone()).collect();
                k.sort();
                seen.insert(k)
            })
            .take(req.beam_width.max(1))
            .map(|x| x.1)
            .collect();
    }
    // Busca local: troca de integrantes não obrigatórios
    let locked: HashSet<String> = req.required.iter().map(|r| to_id(r)).collect();
    for t in beam.iter_mut() {
        let mut best = team_value(ds, rs, t, meta, arch);
        for _ in 0..2 {
            let mut improved = false;
            for i in 0..t.len() {
                if locked.contains(&to_id(&t[i].species)) {
                    continue;
                }
                for c in &cands {
                    let b = ds.species(&c.species).map(|x| x.base_species.clone()).unwrap_or_default();
                    if t.iter().enumerate().any(|(j, s)| j != i && ds.species(&s.species).map(|x| x.base_species == b).unwrap_or(false)) {
                        continue;
                    }
                    let old = std::mem::replace(&mut t[i], c.clone());
                    let v = team_value(ds, rs, t, meta, arch);
                    if v > best + 1e-4 {
                        best = v;
                        improved = true;
                    } else {
                        t[i] = old;
                    }
                }
            }
            if !improved {
                break;
            }
        }
    }
    let threats: Vec<String> = meta.map(|m| m.top(6).into_iter().map(|x| x.0).collect()).unwrap_or_default();
    let mut out: Vec<BuiltTeam> = beam
        .into_iter()
        .take(req.results.max(1))
        .map(|mut t| {
            if !inv_mode {
                assign_items(ds, rs, &mut t, req.allowed_items.as_deref());
            }
            let score = evaluate(ds, rs, &t, meta);
            let acquisitions = if matches!(req.mode, BuildMode::Acquire) {
                t.iter().filter(|s| !req.pool.iter().any(|p| to_id(&p.species) == to_id(&s.species))).map(|s| s.species.clone()).collect()
            } else {
                vec![]
            };
            BuiltTeam {
                roles: t.iter().map(|s| roles(ds, rs, s).join(", ")).collect(),
                leads: leads(ds, rs, &t),
                issues: validate(ds, rs, &t),
                score,
                acquisitions,
                threats: threats.clone(),
                members: t,
            }
        })
        .collect();
    out.sort_by(|a, b| b.score.total.cmp(&a.score.total));
    out
}

// ---------------- Optimizer ----------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Locks {
    #[serde(default)]
    pub species: bool,
    #[serde(default)]
    pub moves: Vec<bool>,
    #[serde(default)]
    pub item: bool,
    #[serde(default)]
    pub ability: bool,
    #[serde(default)]
    pub sp: bool,
    #[serde(default)]
    pub role: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Replacement {
    pub set: PokemonSet,
    pub roles: Vec<String>,
    pub keeps_role: bool,
    pub score_after: TeamScore,
    pub delta: i32,
    pub issues: Vec<Issue>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplaceProposal {
    pub original_roles: Vec<String>,
    pub before: TeamScore,
    pub candidates: Vec<Replacement>,
}

/// Propõe substitutos para o integrante `index` (não altera o time; requer confirmação do usuário).
pub fn propose_replacement(
    ds: &Dataset,
    rs: &Ruleset,
    team: &[PokemonSet],
    index: usize,
    locks: &Locks,
    pool: &[PokemonSet],
    meta: Option<&MetaDataset>,
    limit: usize,
) -> Result<ReplaceProposal, String> {
    let orig = team.get(index).ok_or("índice inválido")?;
    if locks.species {
        return Err("Pokémon bloqueado pelo usuário".into());
    }
    let before = evaluate(ds, rs, team, meta);
    let original_roles = roles(ds, rs, orig);
    let others: HashSet<String> =
        team.iter().enumerate().filter(|(i, _)| *i != index).filter_map(|(_, s)| ds.species(&s.species).map(|x| x.base_species.clone())).collect();
    let candidates_src: Vec<PokemonSet> = if pool.is_empty() { dataset_pool(ds, rs, None, &[]) } else { pool.to_vec() };
    let mut cands: Vec<Replacement> = candidates_src
        .into_iter()
        .filter(|c| ds.species(&c.species).map(|x| !others.contains(&x.base_species)).unwrap_or(false) && to_id(&c.species) != to_id(&orig.species))
        .map(|mut c| {
            if locks.item {
                c.item = orig.item.clone();
            }
            if locks.sp {
                c.sp = orig.sp;
            }
            for (k, l) in locks.moves.iter().enumerate() {
                if *l {
                    if let Some(m) = orig.moves.get(k) {
                        if ds.can_learn(&c.species, m) && !c.moves.contains(m) {
                            if k < c.moves.len() {
                                c.moves[k] = m.clone();
                            } else {
                                c.moves.push(m.clone());
                            }
                        }
                    }
                }
            }
            let mut t = team.to_vec();
            t[index] = c.clone();
            if c.item.is_none() {
                assign_items(ds, rs, &mut t, None);
            }
            let after = evaluate(ds, rs, &t, meta);
            let r = roles(ds, rs, &t[index]);
            let keeps = original_roles.iter().any(|o| r.contains(o));
            Replacement {
                delta: after.total as i32 - before.total as i32,
                issues: validate(ds, rs, &t),
                set: t[index].clone(),
                roles: r,
                keeps_role: keeps,
                score_after: after,
            }
        })
        .filter(|r| !locks.role || r.keeps_role)
        .collect();
    cands.sort_by(|a, b| (b.delta + b.keeps_role as i32 * 3).cmp(&(a.delta + a.keeps_role as i32 * 3)));
    cands.truncate(limit);
    Ok(ReplaceProposal { original_roles, before, candidates: cands })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::battle::tests::set;
    use crate::data::fixtures::dataset;

    fn sample_team() -> Vec<PokemonSet> {
        vec![
            set(
                "incineroar",
                "intimidate",
                Some("sitrusberry"),
                "careful",
                Stats { hp: 32, spd: 32, def: 2, ..Default::default() },
                &["fakeout", "darkestlariat", "flareblitz", "partingshot"],
            ),
            set(
                "garchomp",
                "roughskin",
                Some("lifeorb"),
                "jolly",
                Stats { atk: 32, spe: 32, hp: 2, ..Default::default() },
                &["earthquake", "dragonclaw", "rockslide", "protect"],
            ),
            set(
                "whimsicott",
                "prankster",
                Some("focussash"),
                "timid",
                Stats { spe: 32, hp: 32, spd: 2, ..Default::default() },
                &["tailwind", "moonblast", "encore", "protect"],
            ),
        ]
    }

    #[test]
    fn legality_rules() {
        let ds = dataset();
        let rs = Ruleset::builtin_doubles();
        assert!(validate(ds, &rs, &sample_team()).is_empty(), "{:?}", validate(ds, &rs, &sample_team()));
        let mut bad = sample_team();
        bad[1].moves[0] = "spore".into();
        bad[1].sp.atk = 40;
        bad[2].item = Some("sitrusberry".into());
        bad.push(bad[0].clone());
        let codes: Vec<String> = validate(ds, &rs, &bad).into_iter().map(|i| i.code).collect();
        for c in ["learnset", "sp-stat", "item-clause", "species-clause"] {
            assert!(codes.contains(&c.to_string()), "faltou {c}: {codes:?}");
        }
    }

    #[test]
    fn evaluation_is_deterministic_and_documented() {
        let ds = dataset();
        let rs = Ruleset::builtin_doubles();
        let a = evaluate(ds, &rs, &sample_team(), None);
        let b = evaluate(ds, &rs, &sample_team(), None);
        assert_eq!(a.total, b.total);
        assert_eq!(a.dimensions.len(), 8);
        assert!(a.dimensions.iter().all(|d| (0.0..=100.0).contains(&d.score)));
        assert_eq!(grade(96), "S+");
        assert_eq!(grade(59), "D");
        assert!(a.limitations.iter().any(|l| l.contains("meta")));
        let ta = type_analysis(ds, &sample_team());
        assert_eq!(ta.defensive.len(), 18);
    }

    #[test]
    fn builder_produces_legal_teams_with_required() {
        let ds = dataset();
        let rs = Ruleset::builtin_doubles();
        let req = BuildRequest {
            mode: BuildMode::Required,
            archetype: Some(Archetype::Balance),
            required: vec!["incineroar".into()],
            banned: vec!["garchomp".into()],
            pool: vec![],
            allowed_items: None,
            results: 2,
            beam_width: 3,
            seed: 1,
        };
        let teams = build(ds, &rs, &req, None);
        assert!(!teams.is_empty());
        for t in &teams {
            assert_eq!(t.members.len(), 6);
            assert!(t.members.iter().any(|m| m.species == "incineroar"));
            assert!(!t.members.iter().any(|m| m.species == "garchomp"));
            assert!(t.issues.is_empty(), "{:?}", t.issues);
            assert_eq!(t.leads.len(), 2);
        }
    }

    #[test]
    fn inventory_mode_uses_only_inventory_and_optimizer_respects_locks() {
        let ds = dataset();
        let rs = Ruleset::builtin_singles();
        let inv = sample_team();
        let req = BuildRequest {
            mode: BuildMode::Inventory,
            archetype: None,
            required: vec![],
            banned: vec![],
            pool: inv.clone(),
            allowed_items: None,
            results: 1,
            beam_width: 2,
            seed: 2,
        };
        let t = &build(ds, &rs, &req, None)[0];
        assert!(t.members.iter().all(|m| inv.iter().any(|i| i.species == m.species)));
        let locks = Locks { species: true, ..Default::default() };
        assert!(propose_replacement(ds, &rs, &inv, 0, &locks, &[], None, 3).is_err());
        let p = propose_replacement(ds, &rs, &inv, 1, &Locks { role: true, ..Default::default() }, &[], None, 3).unwrap();
        assert!(p.candidates.iter().all(|c| c.keeps_role));
        assert!(!p.candidates.iter().any(|c| c.set.species == "incineroar"));
        let mm = matchup_matrix(ds, &rs, &inv, &["kingambit".into()]);
        assert_eq!(mm.len(), 3);
    }
}
