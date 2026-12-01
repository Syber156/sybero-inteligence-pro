//! Modelagem de informação oculta: hipóteses de builds adversárias e determinização do estado observado.
//! Hipóteses NUNCA são tratadas como confirmadas; cada uma carrega certeza < 1.
//! Desenvolvido por Marcelo de Oliveira Lima

use crate::battle::{BattleState, PokemonSet, Slot};
use crate::data::{to_id, Dataset, Ruleset};
use crate::meta::MetaDataset;
use crate::model::*;
use crate::session::{OpponentMon, Session};
use rand::seq::SliceRandom;
use rand::Rng;

/// Pontua um golpe para hipótese padrão (sem dados de meta): poder × precisão × STAB.
fn move_value(ds: &Dataset, sp_types: &[Type], mv_id: &str, physical: bool) -> f64 {
    let Some(mv) = ds.move_(mv_id) else { return 0.0 };
    if mv.has_custom_bp || mv.ohko || mv.multihit.is_some() && mv.bp < 20 {
        return 0.0;
    }
    if mv.category == Category::Status {
        return 0.0;
    }
    let fit = if (mv.category == Category::Physical) == physical { 1.0 } else { 0.35 };
    let stab = if sp_types.contains(&mv.ty()) { 1.5 } else { 1.0 };
    let acc = mv.acc.map(|a| a as f64 / 100.0).unwrap_or(1.0);
    let hits = mv.multihit.map(|h| (h[0] as f64 + h[1] as f64) / 2.0).unwrap_or(1.0);
    let drawback = if mv.self_boosts.as_ref().map(|b| b.values().any(|v| *v < 0)).unwrap_or(false) { 0.85 } else { 1.0 };
    mv.bp as f64 * hits * acc * stab * fit * drawback
}

/// Hipótese padrão quando não há meta: golpes revelados + melhores golpes do learnset; investimento no atributo ofensivo e velocidade.
pub fn default_hypothesis(ds: &Dataset, rs: &Ruleset, obs: &OpponentMon) -> Option<(PokemonSet, f32)> {
    let sp = ds.species(&obs.species)?;
    let physical = sp.base.atk >= sp.base.spa;
    let types = sp.type_list();
    let mut moves: Vec<String> = obs.revealed_moves.iter().map(|m| to_id(m)).filter(|m| ds.move_(m).is_some()).collect();
    let mut cand: Vec<(f64, String, Type)> = ds
        .learnset(&sp.id)
        .iter()
        .filter(|m| !moves.contains(m))
        .map(|m| (move_value(ds, &types, m, physical), m.clone(), ds.move_(m).map(|x| x.ty()).unwrap_or(Type::Normal)))
        .filter(|(v, ..)| *v > 0.0)
        .collect();
    cand.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    if rs.format == Format::Doubles && moves.len() < 4 && ds.can_learn(&sp.id, "protect") && !moves.contains(&"protect".to_string()) {
        moves.push("protect".into());
    }
    // Cobertura: evita tipos repetidos
    let mut used: Vec<Type> = moves.iter().filter_map(|m| ds.move_(m)).map(|m| m.ty()).collect();
    for (_, m, t) in &cand {
        if moves.len() >= 4 {
            break;
        }
        if !used.contains(t) {
            moves.push(m.clone());
            used.push(*t);
        }
    }
    for (_, m, _) in &cand {
        if moves.len() >= 4 {
            break;
        }
        if !moves.contains(m) {
            moves.push(m.clone());
        }
    }
    let max = rs.sp_max_stat;
    let rest = rs.sp_max_total.saturating_sub(2 * max);
    let sps =
        if physical { Stats { atk: max, spe: max, hp: rest, ..Default::default() } } else { Stats { spa: max, spe: max, hp: rest, ..Default::default() } };
    let nature = if physical { "adamant" } else { "modest" };
    let ability = obs.ability.clone().unwrap_or_else(|| sp.abilities.first().cloned().unwrap_or_default());
    let known = obs.revealed_moves.len() as f32 / 4.0 * 0.5 + obs.item.is_some() as u8 as f32 * 0.25 + obs.ability.is_some() as u8 as f32 * 0.25;
    Some((PokemonSet { species: sp.id.clone(), ability, item: obs.item.clone(), nature: nature.into(), sp: sps, moves }, known.min(1.0)))
}

/// Hipótese amostrada do meta (se disponível para a espécie), respeitando informações reveladas.
pub fn sample_hypothesis<R: Rng>(ds: &Dataset, rs: &Ruleset, obs: &OpponentMon, meta: Option<&MetaDataset>, rng: &mut R) -> Option<(PokemonSet, f32)> {
    let (mut set, cert) = default_hypothesis(ds, rs, obs)?;
    let Some(entry) = meta.and_then(|m| m.entry(&obs.species)) else { return Some((set, cert)) };
    if obs.item.is_none() {
        if let Some(i) = weighted(&entry.items, rng) {
            set.item = Some(i);
        }
    }
    if obs.ability.is_none() {
        if let Some(a) = weighted(&entry.abilities, rng) {
            set.ability = a;
        }
    }
    if let Some(n) = weighted(&entry.natures, rng) {
        set.nature = n;
    }
    if let Some((s, _)) = pick_weighted(&entry.spreads, rng) {
        set.sp = s;
    }
    let mut moves: Vec<String> = obs.revealed_moves.iter().map(|m| to_id(m)).collect();
    let mut pool = entry.moves.clone();
    while moves.len() < 4 && !pool.is_empty() {
        let Some(m) = weighted(&pool, rng) else { break };
        pool.retain(|(x, _)| *x != m);
        if !moves.contains(&m) && ds.can_learn(&set.species, &m) {
            moves.push(m);
        }
    }
    if moves.len() >= set.moves.len().min(4) {
        set.moves = moves;
    }
    Some((set, cert.max(0.4)))
}

fn weighted<R: Rng>(v: &[(String, f32)], rng: &mut R) -> Option<String> {
    pick_weighted(v, rng).map(|(s, _)| s)
}
fn pick_weighted<T: Clone, R: Rng>(v: &[(T, f32)], rng: &mut R) -> Option<(T, f32)> {
    let total: f32 = v.iter().map(|x| x.1.max(0.0)).sum();
    if total <= 0.0 {
        return None;
    }
    let mut r = rng.gen::<f32>() * total;
    for (x, w) in v {
        r -= w.max(0.0);
        if r <= 0.0 {
            return Some((x.clone(), *w));
        }
    }
    v.last().cloned()
}

/// Resultado da determinização com métricas de incerteza.
pub struct Determinized {
    pub state: BattleState,
    pub certainty: f32,
    pub unknowns: Vec<String>,
}

/// Constrói um estado de batalha concreto a partir da sessão observada.
pub fn determinize<R: Rng>(ds: &Dataset, s: &Session, meta: Option<&MetaDataset>, rng: &mut R) -> Result<Determinized, String> {
    let rs = &s.ruleset;
    let n = rs.format.active_slots();
    let mut unknowns = Vec::new();
    // Lado próprio
    let mine: Vec<usize> = s.mine.iter().filter(|m| m.brought).map(|m| m.index).collect();
    let my_sets: Vec<PokemonSet> = mine.iter().filter_map(|i| s.team.sets.get(*i).cloned()).collect();
    if my_sets.is_empty() {
        return Err("nenhum Pokémon próprio em campo".into());
    }
    // Lado adversário: observados + espécies do preview não reveladas (amostradas até o limite de escolha)
    let mut opp_obs: Vec<OpponentMon> = s.opponent.clone();
    let seen: Vec<String> = opp_obs.iter().map(|o| to_id(&o.species)).collect();
    let mut unseen: Vec<String> = s.opponent_preview.iter().map(|p| to_id(p)).filter(|p| !seen.contains(p)).collect();
    unseen.shuffle(rng);
    let slots_left = rs.pick.saturating_sub(opp_obs.len());
    if slots_left > 0 && !unseen.is_empty() {
        unknowns.push(format!("{} Pokémon adversário(s) não revelado(s)", slots_left.min(unseen.len())));
    }
    for sp in unseen.into_iter().take(slots_left) {
        opp_obs.push(OpponentMon { species: sp, ..Default::default() });
    }
    if opp_obs.is_empty() {
        return Err("nenhum Pokémon adversário informado".into());
    }
    let mut opp_sets = Vec::new();
    let mut cert_sum = 0.0;
    for o in &opp_obs {
        let (set, c) = sample_hypothesis(ds, rs, o, meta, rng).ok_or_else(|| format!("espécie desconhecida no dataset: {}", o.species))?;
        if o.revealed_moves.len() < 4 {
            unknowns.push(format!("{}: {} golpe(s) desconhecido(s)", set.species, 4 - o.revealed_moves.len()));
        }
        if o.item.is_none() {
            unknowns.push(format!("{}: item desconhecido", set.species));
        }
        cert_sum += c;
        opp_sets.push(set);
    }
    let mut st = BattleState::new(ds, rs, [&my_sets, &opp_sets])?;
    // Aplica observações
    for (k, mi) in mine.iter().enumerate() {
        let ms = s.mine.iter().find(|m| m.index == *mi).unwrap();
        let m = &mut st.sides[0].team[k];
        m.hp = ((m.max_hp as f32 * ms.hp_pct / 100.0).round() as u16).min(m.max_hp);
        m.status = ms.status;
        m.boosts = ms.boosts;
    }
    for (k, o) in opp_obs.iter().enumerate() {
        let m = &mut st.sides[1].team[k];
        m.hp = ((m.max_hp as f32 * o.hp_pct / 100.0).round() as u16).min(m.max_hp);
        if o.hp_pct > 0.0 && m.hp == 0 {
            m.hp = 1;
        }
        m.status = o.status;
        m.boosts = o.boosts;
        m.certainty = if o.revealed_moves.len() >= 4 && o.item.is_some() { 1.0 } else { 0.5 };
    }
    let my_active: Vec<Option<usize>> = (0..n).map(|slot| s.mine.iter().filter(|m| m.brought).position(|m| m.active_slot == Some(slot))).collect();
    let opp_active: Vec<Option<usize>> = (0..n).map(|slot| opp_obs.iter().position(|o| o.active_slot == Some(slot))).collect();
    st.sides[0].active = fill_active(&my_active, &st.sides[0].team.iter().map(|m| m.hp > 0).collect::<Vec<_>>());
    st.sides[1].active = fill_active(&opp_active, &st.sides[1].team.iter().map(|m| m.hp > 0).collect::<Vec<_>>());
    // Mega já usada
    st.sides[0].mega_used = s.mine.iter().any(|m| m.mega);
    st.sides[1].mega_used = s.opponent.iter().any(|m| m.mega);
    // Campo observado
    let f = &s.field;
    st.field.weather = f.weather;
    st.field.weather_turns = if f.weather.is_some() { 3 } else { 0 };
    st.field.terrain = f.terrain;
    st.field.terrain_turns = if f.terrain.is_some() { 3 } else { 0 };
    st.field.trick_room = if f.trick_room { 3 } else { 0 };
    st.sides[0].tailwind = if f.my_tailwind { 2 } else { 0 };
    st.sides[1].tailwind = if f.opp_tailwind { 2 } else { 0 };
    st.sides[0].reflect = if f.my_reflect { 3 } else { 0 };
    st.sides[0].light_screen = if f.my_light_screen { 3 } else { 0 };
    st.sides[1].reflect = if f.opp_reflect { 3 } else { 0 };
    st.sides[1].light_screen = if f.opp_light_screen { 3 } else { 0 };
    if f.weather.is_some() || f.terrain.is_some() || f.trick_room {
        unknowns.push("Turnos restantes de efeitos de campo estimados".into());
    }
    st.field.turn = s.turn;
    for side in 0..2 {
        for slot in 0..n {
            if let Some(i) = st.sides[side].active[slot] {
                st.sides[side].team[i].turns_active = if s.turn == 0 { 0 } else { 1 };
            }
            let _ = Slot { side, slot };
        }
    }
    let certainty = (cert_sum / opp_sets.len() as f32).clamp(0.0, 1.0);
    Ok(Determinized { state: st, certainty, unknowns })
}

fn fill_active(pref: &[Option<usize>], alive: &[bool]) -> Vec<Option<usize>> {
    let mut out: Vec<Option<usize>> = pref.iter().map(|p| p.filter(|i| alive.get(*i).copied().unwrap_or(false))).collect();
    for slot in 0..out.len() {
        if out[slot].is_none() {
            out[slot] = (0..alive.len()).find(|i| alive[*i] && !out.contains(&Some(*i)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::fixtures::dataset;

    #[test]
    fn hypothesis_respects_revealed_and_learnset() {
        let ds = dataset();
        let rs = Ruleset::builtin_doubles();
        let obs = OpponentMon { species: "Incineroar".into(), revealed_moves: vec!["Fake Out".into()], ..Default::default() };
        let (set, cert) = default_hypothesis(ds, &rs, &obs).unwrap();
        assert_eq!(set.moves[0], "fakeout");
        assert_eq!(set.moves.len(), 4);
        assert!(set.moves.iter().all(|m| ds.can_learn("incineroar", m)));
        assert!(cert < 1.0);
        assert!(set.sp.total() as u16 <= rs.sp_max_total);
    }
}
