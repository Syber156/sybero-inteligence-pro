//! Replay Intelligence e Treinamento: revisão de partidas turno a turno usando apenas a informação
//! disponível em cada decisão, comparação ação realizada × alternativas, decisões críticas, leads,
//! trocas, condições de vitória e estatísticas pessoais (separadas do estado factual das partidas).
//! Desenvolvido por Marcelo de Oliveira Lima

use crate::ai::{self, Budget, Profile, SearchInput};
use crate::battle::{Action, BattleState, Slot};
use crate::belief;
use crate::data::{to_id, Dataset};
use crate::meta::MetaDataset;
use crate::session::{ChoiceSpec, Session, TurnSnapshot};
use crate::team;
use rand::{rngs::SmallRng, SeedableRng};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;

/// Diferença heurística a partir da qual uma decisão é marcada como crítica.
pub const CRITICAL_REGRET: f64 = 0.04;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TurnReview {
    pub turn: u32,
    pub kind: String,
    pub chosen: Option<String>,
    pub chosen_robust: Option<f64>,
    pub best: String,
    pub best_robust: f64,
    /// best - escolhida (escala heurística 0–1; não é probabilidade de vitória).
    pub regret: Option<f64>,
    pub rank: Option<usize>,
    pub candidates: usize,
    pub critical: bool,
    pub alternatives: Vec<(String, f64)>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LeadReview {
    pub chosen: Vec<String>,
    pub suggested: Vec<String>,
    pub chosen_score: f64,
    pub suggested_score: f64,
    pub basis: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReplayReview {
    pub session_id: String,
    pub result: Option<String>,
    pub turns: Vec<TurnReview>,
    pub critical_turns: Vec<u32>,
    pub avg_regret: Option<f64>,
    pub switch_decisions: usize,
    pub switch_avg_regret: Option<f64>,
    pub leads: Option<LeadReview>,
    pub win_conditions: Vec<String>,
    pub disclaimer: String,
}

/// Sessão restrita ao que era conhecido no snapshot (sem vazamento de informação futura).
pub fn session_at(s: &Session, snap: &TurnSnapshot) -> Session {
    let mut c = s.clone();
    c.mine = snap.mine.clone();
    c.opponent = snap.opponent.clone();
    c.opponent_preview = snap.opponent_preview.clone();
    c.field = snap.field.clone();
    c.turn = snap.turn.saturating_sub(1);
    c.history.clear();
    c.snapshots.clear();
    c.recommendations.clear();
    c.result = None;
    c
}

/// Converte escolhas estruturadas em ações do motor para o estado determinizado.
pub fn choices_to_actions(ds: &Dataset, st: &BattleState, choices: &[ChoiceSpec]) -> Option<Vec<(Slot, Action)>> {
    let mut out = Vec::new();
    for c in choices {
        let s = Slot { side: 0, slot: c.slot };
        let m = st.mon(s)?;
        let a = match c.kind.as_str() {
            "switch" => {
                let sp = to_id(c.switch_species.as_deref()?);
                let to = st.sides[0].bench().into_iter().find(|i| st.sides[0].team[*i].species == sp || st.sides[0].team[*i].base_species == sp)?;
                Action::Switch { to }
            }
            _ => {
                let mid = to_id(c.move_id.as_deref()?);
                let idx = m.moves.iter().position(|x| *x == mid)?;
                let mv = ds.move_(&mid)?;
                let target = match (c.target, mv.target.as_str()) {
                    (Some((side, slot)), "normal" | "any" | "adjacentFoe" | "adjacentAlly") => Some(Slot { side, slot }),
                    (None, "normal" | "any" | "adjacentFoe") => st.foes(0).first().copied(),
                    (None, "adjacentAlly") => st.ally(s),
                    _ => None,
                };
                Action::Move { idx, target, mega: c.mega && m.mega_target.is_some() && !st.sides[0].mega_used }
            }
        };
        out.push((s, a));
    }
    Some(out)
}

fn kind_of(choices: &[ChoiceSpec]) -> String {
    if choices.is_empty() {
        return "sem_registro".into();
    }
    if choices.iter().any(|c| c.kind == "switch") {
        "troca".into()
    } else if choices.iter().any(|c| c.mega) {
        "mega".into()
    } else {
        "ataque_suporte".into()
    }
}

/// Avalia uma decisão de um snapshot: posição da escolha no ranking e arrependimento heurístico.
pub fn review_turn(
    ds: &Dataset,
    s: &Session,
    snap: &TurnSnapshot,
    choices: &[ChoiceSpec],
    meta: Option<&MetaDataset>,
    budget: &Budget,
    seed: u64,
) -> Result<TurnReview, String> {
    let at = session_at(s, snap);
    let mut rng = SmallRng::seed_from_u64(seed);
    let mut worlds = Vec::new();
    let mut cert = 0.0;
    let mut unknowns = Vec::new();
    for _ in 0..budget.determinizations.max(1) {
        let d = belief::determinize(ds, &at, meta, &mut rng)?;
        cert += d.certainty;
        unknowns = d.unknowns;
        worlds.push((d.state, 1.0));
    }
    let chosen_actions = choices_to_actions(ds, &worlds[0].0, choices);
    let input = SearchInput {
        ds,
        worlds,
        side: 0,
        budget: budget.clone(),
        data_confidence: if ds.meta.validation == "verified" { 1.0 } else { 0.7 },
        hidden_info: cert / budget.determinizations.max(1) as f32,
        unknowns: unknowns.clone(),
        seed,
        force: chosen_actions.clone().unwrap_or_default(),
    };
    let rec = ai::recommend(&input, &AtomicBool::new(false), |_| {}).map_err(|_| "análise cancelada".to_string())?;
    let best = rec.ranking.first().ok_or("sem ações avaliadas")?;
    let mut notes = Vec::new();
    let (chosen, chosen_robust, rank) = match &chosen_actions {
        Some(acts) => match rec.ranking.iter().position(|r| same_actions(&r.actions, acts)) {
            Some(i) => (Some(rec.ranking[i].label.clone()), Some(rec.ranking[i].robust), Some(i + 1)),
            None => {
                notes.push("Ação registrada não está entre as ações avaliadas".into());
                (None, None, None)
            }
        },
        None => {
            if !choices.is_empty() {
                notes.push("Ação registrada incompatível com o estado observado (golpe/troca inexistente)".into());
            }
            (None, None, None)
        }
    };
    let regret = chosen_robust.map(|c| ((best.robust - c).max(0.0) * 1000.0).round() / 1000.0);
    let critical = regret.map(|r| r >= CRITICAL_REGRET).unwrap_or(false);
    if critical {
        notes.push(format!("Alternativa melhor estimada: {}", best.label));
    }
    if !unknowns.is_empty() {
        notes.push(format!("{} informação(ões) desconhecida(s) naquele turno", unknowns.len()));
    }
    Ok(TurnReview {
        turn: snap.turn,
        kind: kind_of(choices),
        chosen,
        chosen_robust,
        best: best.label.clone(),
        best_robust: best.robust,
        regret,
        rank,
        candidates: rec.ranking.len(),
        critical,
        alternatives: rec.ranking.iter().take(3).map(|r| (r.label.clone(), (r.robust * 1000.0).round() / 1000.0)).collect(),
        notes,
    })
}

fn same_actions(a: &[(Slot, Action)], b: &[(Slot, Action)]) -> bool {
    a.len() == b.len() && a.iter().all(|x| b.contains(x))
}

/// Leads: compara os iniciais escolhidos com a melhor combinação pela matriz de matchups contra o preview.
pub fn review_leads(ds: &Dataset, s: &Session, first: &TurnSnapshot) -> Option<LeadReview> {
    let slots = s.format.active_slots();
    let brought: Vec<usize> = first.mine.iter().filter(|m| m.brought).map(|m| m.index).collect();
    let chosen: Vec<usize> = first.mine.iter().filter(|m| m.active_slot.is_some()).map(|m| m.index).collect();
    if first.opponent_preview.is_empty() || brought.len() < slots || chosen.len() != slots {
        return None;
    }
    let sets: Vec<_> = brought.iter().filter_map(|i| s.team.sets.get(*i).cloned()).collect();
    let mm = team::matchup_matrix(ds, &s.ruleset, &sets, &first.opponent_preview);
    let score_of = |idx: &[usize]| -> f64 {
        idx.iter()
            .map(|i| {
                let sp = to_id(&s.team.sets[*i].species);
                mm.iter()
                    .filter(|c| c.member == sp)
                    .map(|c| c.best_out_pct.min(100.0) / 100.0 - 0.6 * c.best_in_pct.min(100.0) / 100.0 + if c.faster == Some(true) { 0.15 } else { 0.0 })
                    .sum::<f64>()
            })
            .sum::<f64>()
            / first.opponent_preview.len().max(1) as f64
    };
    let mut best: (f64, Vec<usize>) = (f64::MIN, vec![]);
    for a in 0..brought.len() {
        if slots == 1 {
            let c = vec![brought[a]];
            let v = score_of(&c);
            if v > best.0 {
                best = (v, c);
            }
            continue;
        }
        for b in a + 1..brought.len() {
            let c = vec![brought[a], brought[b]];
            let v = score_of(&c);
            if v > best.0 {
                best = (v, c);
            }
        }
    }
    let name = |i: &usize| ds.species(&s.team.sets[*i].species).map(|x| x.name.clone()).unwrap_or_default();
    Some(LeadReview {
        chosen: chosen.iter().map(name).collect(),
        suggested: best.1.iter().map(name).collect(),
        chosen_score: (score_of(&chosen) * 1000.0).round() / 1000.0,
        suggested_score: (best.0 * 1000.0).round() / 1000.0,
        basis: "Matriz de matchups contra o team preview (hipóteses padrão; heurística)".into(),
    })
}

/// Condições de vitória no último estado conhecido: quem ainda ameaça quem.
pub fn win_conditions(ds: &Dataset, s: &Session, last: &TurnSnapshot) -> Vec<String> {
    let mine: Vec<_> = last.mine.iter().filter(|m| m.brought && m.hp_pct > 0.0).filter_map(|m| s.team.sets.get(m.index).cloned()).collect();
    let opp: Vec<(String, f32)> = last.opponent.iter().filter(|o| o.hp_pct > 0.0).map(|o| (to_id(&o.species), o.hp_pct)).collect();
    if mine.is_empty() || opp.is_empty() {
        return vec![];
    }
    let mm = team::matchup_matrix(ds, &s.ruleset, &mine, &opp.iter().map(|o| o.0.clone()).collect::<Vec<_>>());
    let mut out = Vec::new();
    for m in &mine {
        let sp = to_id(&m.species);
        let kills: Vec<String> = mm
            .iter()
            .filter(|c| c.member == sp)
            .filter(|c| opp.iter().any(|(o, hp)| *o == c.opponent && c.best_out_pct >= *hp as f64 && c.faster == Some(true)))
            .map(|c| ds.species(&c.opponent).map(|x| x.name.clone()).unwrap_or_default())
            .collect();
        if !kills.is_empty() {
            out.push(format!("{} age antes e pode nocautear: {}", ds.species(&sp).map(|x| x.name.clone()).unwrap_or_default(), kills.join(", ")));
        }
    }
    if out.is_empty() {
        out.push("Nenhuma condição de vitória direta identificada no último estado registrado".into());
    }
    out
}

/// Revisão completa de uma partida registrada.
pub fn review(ds: &Dataset, s: &Session, meta: Option<&MetaDataset>, profile: Profile, seed: u64) -> Result<ReplayReview, String> {
    let mut budget = Budget::for_profile(profile);
    budget.determinizations = budget.determinizations.min(2);
    let mut turns = Vec::new();
    for (k, snap) in s.snapshots.iter().enumerate() {
        match review_turn(ds, s, snap, &snap.record.my_choices, meta, &budget, seed.wrapping_add(k as u64)) {
            Ok(t) => turns.push(t),
            Err(e) => turns.push(TurnReview {
                turn: snap.turn,
                kind: "erro".into(),
                chosen: None,
                chosen_robust: None,
                best: String::new(),
                best_robust: 0.0,
                regret: None,
                rank: None,
                candidates: 0,
                critical: false,
                alternatives: vec![],
                notes: vec![e],
            }),
        }
    }
    let regrets: Vec<f64> = turns.iter().filter_map(|t| t.regret).collect();
    let sw: Vec<f64> = turns.iter().filter(|t| t.kind == "troca").filter_map(|t| t.regret).collect();
    let avg = |v: &[f64]| if v.is_empty() { None } else { Some((v.iter().sum::<f64>() / v.len() as f64 * 1000.0).round() / 1000.0) };
    Ok(ReplayReview {
        session_id: s.id.clone(),
        result: s.result.clone(),
        critical_turns: turns.iter().filter(|t| t.critical).map(|t| t.turn).collect(),
        avg_regret: avg(&regrets),
        switch_decisions: turns.iter().filter(|t| t.kind == "troca").count(),
        switch_avg_regret: avg(&sw),
        leads: s.snapshots.first().and_then(|f| review_leads(ds, s, f)),
        win_conditions: s.snapshots.last().map(|l| win_conditions(ds, s, l)).unwrap_or_default(),
        turns,
        disclaimer:
            "Avaliação com a informação disponível em cada turno, por simulação e hipóteses. Arrependimento é heurístico, não probabilidade de vitória.".into(),
    })
}

// ---------------- Estatísticas pessoais ----------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Record {
    pub games: u32,
    pub wins: u32,
}
impl Record {
    fn add(&mut self, win: bool) {
        self.games += 1;
        self.wins += win as u32;
    }
    fn rate(&self) -> f64 {
        if self.games == 0 {
            0.0
        } else {
            self.wins as f64 / self.games as f64
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PersonalStats {
    pub total: Record,
    pub by_format: BTreeMap<String, Record>,
    pub by_team: BTreeMap<String, Record>,
    pub by_my_pokemon: BTreeMap<String, Record>,
    pub fainted_count: BTreeMap<String, u32>,
    pub by_opponent: BTreeMap<String, Record>,
    pub recent_rate: Option<f64>,
    pub previous_rate: Option<f64>,
    pub critical_by_kind: BTreeMap<String, u32>,
    /// Recomendações personalizadas derivadas do histórico (aprendizado separado do estado factual).
    pub insights: Vec<String>,
    pub note: String,
}

pub fn personal_stats(ds: &Dataset, sessions: &[Session], reviews: &[ReplayReview]) -> PersonalStats {
    let mut st = PersonalStats {
        total: Record::default(),
        by_format: Default::default(),
        by_team: Default::default(),
        by_my_pokemon: Default::default(),
        fainted_count: Default::default(),
        by_opponent: Default::default(),
        recent_rate: None,
        previous_rate: None,
        critical_by_kind: Default::default(),
        insights: vec![],
        note: "Taxas observadas no histórico local; amostras pequenas são pouco confiáveis.".into(),
    };
    let mut finished: Vec<&Session> = sessions.iter().filter(|s| matches!(s.result.as_deref(), Some("win") | Some("loss"))).collect();
    finished.sort_by_key(|s| s.created_ms);
    let name = |id: &str| ds.species(id).map(|x| x.name.clone()).unwrap_or_else(|| id.to_string());
    for s in &finished {
        let win = s.result.as_deref() == Some("win");
        st.total.add(win);
        st.by_format.entry(format!("{:?}", s.format).to_lowercase()).or_default().add(win);
        st.by_team.entry(s.team.name.clone()).or_default().add(win);
        let last = s.snapshots.last();
        for m in s.mine.iter().filter(|m| m.brought) {
            let Some(set) = s.team.sets.get(m.index) else { continue };
            st.by_my_pokemon.entry(name(&to_id(&set.species))).or_default().add(win);
            let fainted = last.and_then(|l| l.mine.iter().find(|x| x.index == m.index)).map(|x| x.hp_pct <= 0.0).unwrap_or(false) || m.hp_pct <= 0.0;
            if fainted {
                *st.fainted_count.entry(name(&to_id(&set.species))).or_default() += 1;
            }
        }
        for o in &s.opponent {
            st.by_opponent.entry(name(&to_id(&o.species))).or_default().add(win);
        }
    }
    let rate =
        |v: &[&&Session]| if v.is_empty() { None } else { Some(v.iter().filter(|s| s.result.as_deref() == Some("win")).count() as f64 / v.len() as f64) };
    let refs: Vec<&&Session> = finished.iter().collect();
    let n = refs.len();
    if n >= 4 {
        let half = (n / 2).min(10);
        st.recent_rate = rate(&refs[n - half..]);
        st.previous_rate = rate(&refs[n.saturating_sub(2 * half)..n - half]);
    }
    for r in reviews {
        for t in r.turns.iter().filter(|t| t.critical) {
            *st.critical_by_kind.entry(t.kind.clone()).or_default() += 1;
        }
    }
    // Insights (somente com amostra mínima)
    let mut hard: Vec<(&String, &Record)> = st.by_opponent.iter().filter(|(_, r)| r.games >= 3).collect();
    hard.sort_by(|a, b| a.1.rate().partial_cmp(&b.1.rate()).unwrap());
    if let Some((o, r)) = hard.first() {
        if r.rate() < 0.4 {
            st.insights.push(format!("Dificuldade contra {o}: {}/{} vitórias. Revise leads e matchups contra ele.", r.wins, r.games));
        }
    }
    let mut weak: Vec<(&String, &Record)> = st.by_my_pokemon.iter().filter(|(_, r)| r.games >= 3).collect();
    weak.sort_by(|a, b| a.1.rate().partial_cmp(&b.1.rate()).unwrap());
    if let Some((p, r)) = weak.first() {
        if r.rate() < 0.4 {
            st.insights.push(format!("{p} tem o pior desempenho quando levado ({}/{}). Considere o Team Optimizer.", r.wins, r.games));
        }
    }
    if let Some((k, c)) = st.critical_by_kind.iter().max_by_key(|x| *x.1) {
        if *c >= 2 {
            st.insights.push(format!("Decisões críticas mais frequentes: {k} ({c}). Pratique cenários desse tipo no Treinamento."));
        }
    }
    if let (Some(a), Some(b)) = (st.recent_rate, st.previous_rate) {
        st.insights.push(format!("Tendência: {:.0}% recente vs {:.0}% anterior.", a * 100.0, b * 100.0));
    }
    if st.insights.is_empty() {
        st.insights.push("Registre mais partidas (com ações por turno) para recomendações personalizadas.".into());
    }
    st
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::battle::tests::set;
    use crate::data::{fixtures::dataset, Ruleset};
    use crate::model::Stats;
    use crate::session::{OpponentMon, SessionManager, TeamSnapshot, TurnRecord};

    fn session() -> Session {
        let team = TeamSnapshot::new(
            None,
            0,
            "T",
            vec![
                set(
                    "garchomp",
                    "roughskin",
                    None,
                    "jolly",
                    Stats { atk: 32, spe: 32, hp: 2, ..Default::default() },
                    &["earthquake", "dragonclaw", "protect", "swordsdance"],
                ),
                set("whimsicott", "prankster", None, "timid", Stats::default(), &["moonblast", "tailwind"]),
            ],
        );
        let m = SessionManager::new();
        let (mut s, _) = m.start(Ruleset::builtin_singles(), "ds", "sha", team).unwrap();
        s.opponent_preview = vec!["incineroar".into(), "kingambit".into()];
        s.opponent = vec![OpponentMon { species: "incineroar".into(), active_slot: Some(0), hp_pct: 100.0, ..Default::default() }];
        s
    }

    fn snap(s: &Session, turn: u32, choices: Vec<ChoiceSpec>) -> TurnSnapshot {
        TurnSnapshot {
            turn,
            mine: s.mine.clone(),
            opponent: s.opponent.clone(),
            opponent_preview: s.opponent_preview.clone(),
            field: s.field.clone(),
            record: TurnRecord { turn, at_ms: 0, my_actions: vec![], opp_actions: vec![], notes: vec![], my_choices: choices },
        }
    }

    fn mv(m: &str) -> ChoiceSpec {
        ChoiceSpec { slot: 0, kind: "move".into(), move_id: Some(m.into()), ..Default::default() }
    }

    #[test]
    fn good_choice_low_regret_bad_choice_critical() {
        let ds = dataset();
        let s = session();
        let b = Budget { max_ms: 2000, max_rounds: 16, threads: 2, top_k_per_slot: 6, rollout_depth: 0, determinizations: 1 };
        let good = review_turn(ds, &s, &snap(&s, 1, vec![mv("earthquake")]), &[mv("earthquake")], None, &b, 3).unwrap();
        assert!(good.rank.unwrap() <= 2, "{good:?}");
        assert!(!good.critical);
        let bad = review_turn(ds, &s, &snap(&s, 1, vec![mv("swordsdance")]), &[mv("swordsdance")], None, &b, 3).unwrap();
        assert!(bad.regret.unwrap() > good.regret.unwrap());
        let sw = review_turn(
            ds,
            &s,
            &snap(&s, 1, vec![]),
            &[ChoiceSpec { slot: 0, kind: "switch".into(), switch_species: Some("Whimsicott".into()), ..Default::default() }],
            None,
            &b,
            3,
        )
        .unwrap();
        assert_eq!(sw.kind, "troca");
        assert!(sw.rank.is_some(), "troca registrada avaliada mesmo se podada");
        let inv = review_turn(ds, &s, &snap(&s, 1, vec![]), &[mv("hyperbeam")], None, &b, 3).unwrap();
        assert!(inv.rank.is_none() && !inv.notes.is_empty());
    }

    #[test]
    fn no_future_information_leak() {
        let mut s = session();
        let early = snap(&s, 1, vec![mv("earthquake")]);
        // Informação revelada depois do turno 1
        s.opponent[0].revealed_moves = vec!["fakeout".into()];
        s.opponent[0].item = Some("sitrusberry".into());
        let at = session_at(&s, &early);
        assert!(at.opponent[0].revealed_moves.is_empty() && at.opponent[0].item.is_none());
    }

    #[test]
    fn full_review_leads_and_stats() {
        let ds = dataset();
        let mut s = session();
        s.snapshots = vec![snap(&s, 1, vec![mv("earthquake")]), snap(&s, 2, vec![mv("protect")])];
        s.result = Some("win".into());
        let r = review(ds, &s, None, Profile::UltraLite, 1).unwrap();
        assert_eq!(r.turns.len(), 2);
        assert!(r.leads.is_some());
        assert!(!r.win_conditions.is_empty());
        let mut l = s.clone();
        l.result = Some("loss".into());
        l.created_ms += 1;
        let st = personal_stats(ds, &[s.clone(), l.clone(), l.clone(), l], &[r]);
        assert_eq!(st.total.games, 4);
        assert_eq!(st.by_opponent["Incineroar"].games, 4);
        assert!(st.insights.iter().any(|i| i.contains("Incineroar")));
        assert!(st.recent_rate.is_some());
    }
}
