//! Prediction Engine: geração de ações conjuntas, simulação Monte Carlo sobre hipóteses,
//! avaliação robusta (esperado × pior caso), resultados progressivos e cancelamento.
//! Pontuação heurística, probabilidade calculada e confiança dos dados são campos separados.
//! Desenvolvido por Marcelo de Oliveira Lima

use crate::battle::{Action, BattleState, Slot};
use crate::damage::{self, FieldCtx};
use crate::data::Dataset;
use crate::model::*;
use crate::speed::{p_first, Actor};
use rand::{rngs::SmallRng, Rng, SeedableRng};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Profile {
    UltraLite,
    Balanced,
    Performance,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Budget {
    pub max_ms: u64,
    pub max_rounds: u32,
    pub threads: usize,
    pub top_k_per_slot: usize,
    pub rollout_depth: u8,
    pub determinizations: usize,
}

impl Budget {
    pub fn for_profile(p: Profile) -> Budget {
        match p {
            Profile::UltraLite => Budget { max_ms: 600, max_rounds: 24, threads: 1, top_k_per_slot: 5, rollout_depth: 0, determinizations: 2 },
            Profile::Balanced => Budget { max_ms: 1500, max_rounds: 64, threads: 2, top_k_per_slot: 8, rollout_depth: 1, determinizations: 4 },
            Profile::Performance => Budget { max_ms: 4000, max_rounds: 256, threads: 4, top_k_per_slot: 12, rollout_depth: 2, determinizations: 8 },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DamageSummary {
    pub user: String,
    pub mv: String,
    pub target: String,
    pub min_pct: f64,
    pub max_pct: f64,
    pub ko_chance: Option<f64>,
    pub supported: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionEval {
    pub label: String,
    pub actions: Vec<(Slot, Action)>,
    /// Pontuação heurística do estado resultante (0..1). NÃO é probabilidade de vitória.
    pub heuristic_expected: f64,
    pub heuristic_worst: f64,
    pub robust_score: f64,
    pub damage: Vec<DamageSummary>,
    pub moves_first_probability: Vec<(String, f64)>,
    pub justification: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OppResponse {
    pub label: String,
    pub weight: f64,
    pub heuristic_for_us: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Confidence {
    /// Qualidade do dataset (verified=1, reference_unverified=0.7, fixture=0).
    pub data: f32,
    /// Fração da informação adversária conhecida.
    pub hidden_info: f32,
    /// Convergência da busca (rodadas/limite).
    pub search: f32,
    pub overall: f32,
    pub unknowns: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Recommendation {
    pub best: ActionEval,
    pub second: Option<ActionEval>,
    pub conservative: Option<ActionEval>,
    pub opponent_responses: Vec<OppResponse>,
    pub risks: Vec<String>,
    pub confidence: Confidence,
    pub rounds: u32,
    pub simulations: u64,
    pub elapsed_ms: u64,
    pub complete: bool,
    pub disclaimer: String,
    /// Todas as ações conjuntas avaliadas, da melhor para a pior (escala heurística).
    #[serde(default)]
    pub ranking: Vec<RankedAction>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RankedAction {
    pub label: String,
    pub actions: Vec<(Slot, Action)>,
    pub robust: f64,
    pub expected: f64,
    pub worst: f64,
}

/// Avaliação heurística (0..1) do ponto de vista de `side`.
pub fn evaluate(st: &BattleState, side: usize) -> f64 {
    if let Some(w) = st.winner {
        return match w {
            Some(x) if x == side => 1.0,
            Some(_) => 0.0,
            None => 0.5,
        };
    }
    let score = |i: usize| -> f64 {
        let sd = &st.sides[i];
        let mut s = 0.0;
        for m in sd.team.iter().filter(|m| !m.fainted()) {
            let st_pen = match m.status {
                Some(Status::Slp) | Some(Status::Frz) => 0.7,
                Some(Status::Tox) => 0.8,
                Some(_) => 0.88,
                None => 1.0,
            };
            s += (0.45 + 0.55 * m.hp_frac()) * st_pen;
        }
        for a in sd.active.iter().flatten() {
            let m = &sd.team[*a];
            if m.fainted() {
                continue;
            }
            let b = m.boosts;
            let off = b.atk.max(b.spa) as f64;
            s += (off.clamp(-3.0, 3.0) * 0.06) + (b.spe.clamp(-2, 2) as f64 * 0.04) + ((b.def + b.spd) as f64).clamp(-4.0, 4.0) * 0.02;
        }
        s += sd.tailwind.min(3) as f64 * 0.05 + (sd.reflect.min(3) + sd.light_screen.min(3) + sd.aurora_veil.min(3)) as f64 * 0.03;
        let other = &st.sides[1 - i];
        s += if other.stealth_rock { 0.08 } else { 0.0 } + other.spikes as f64 * 0.04;
        s += if sd.mega_used { 0.0 } else { 0.03 };
        s.max(0.001)
    };
    let (a, b) = (score(side), score(1 - side));
    a / (a + b)
}

fn action_label(ds: &Dataset, st: &BattleState, s: Slot, a: &Action) -> String {
    let Some(m) = st.mon(s) else { return "—".into() };
    let name = ds.species(&m.species).map(|x| x.name.clone()).unwrap_or(m.species.clone());
    match a {
        Action::Pass => format!("{name}: aguardar"),
        Action::Switch { to } => {
            let t = &st.sides[s.side].team[*to];
            format!("Trocar {name} por {}", ds.species(&t.species).map(|x| x.name.clone()).unwrap_or(t.species.clone()))
        }
        Action::Move { idx, target, mega } => {
            let mv = m.moves.get(*idx).and_then(|x| ds.move_(x)).map(|x| x.name.clone()).unwrap_or("Struggle".into());
            let tgt = target
                .and_then(|t| st.mon(t))
                .map(|t| {
                    let n = ds.species(&t.species).map(|x| x.name.clone()).unwrap_or(t.species.clone());
                    if target.unwrap().side == s.side {
                        format!(" → aliado {n}")
                    } else {
                        format!(" → {n}")
                    }
                })
                .unwrap_or_default();
            format!("{}{name}: {mv}{tgt}", if *mega { "[Mega] " } else { "" })
        }
    }
}

/// Valor imediato aproximado de uma ação (para poda): dano esperado em fração de HP do alvo.
fn quick_value(ds: &Dataset, st: &BattleState, s: Slot, a: &Action) -> f64 {
    match a {
        Action::Pass => -1.0,
        Action::Switch { .. } => 0.05,
        Action::Move { idx, target, mega } => {
            let Some(m) = st.mon(s) else { return -1.0 };
            let Some(mv) = m.moves.get(*idx).and_then(|x| ds.move_(x)) else { return 0.0 };
            let bonus = if *mega { 0.05 } else { 0.0 };
            if mv.category == Category::Status {
                let v = match mv.id.as_str() {
                    "protect" | "detect" | "spikyshield" | "kingsshield" | "banefulbunker" | "silktrap" | "burningbulwark" => 0.15,
                    "tailwind" | "trickroom" | "followme" | "ragepowder" => 0.3,
                    _ if mv.boosts.is_some() || mv.status.is_some() || mv.weather.is_some() || mv.terrain.is_some() || mv.side_condition.is_some() => 0.2,
                    _ => 0.1,
                };
                return v + bonus;
            }
            let targets: Vec<Slot> = if mv.is_spread() { st.foes(s.side) } else { target.iter().copied().collect() };
            let mut v = 0.0;
            for t in targets {
                let Some(tm) = st.mon(t) else { continue };
                if t.side == s.side {
                    v -= 0.3;
                    continue;
                }
                let f = FieldCtx {
                    weather: st.weather(),
                    terrain: st.field.terrain,
                    doubles: st.format == Format::Doubles,
                    spread: mv.is_spread(),
                    ..Default::default()
                };
                let (r, _) = damage::rolls(ds, &m.combatant(st.level), &tm.combatant(st.level), mv, &f, false);
                let mean = r.iter().sum::<u32>() as f64 / 16.0;
                v += (mean / tm.hp.max(1) as f64).min(1.0) * mv.acc.map(|x| x as f64 / 100.0).unwrap_or(1.0);
            }
            if mv.id == "fakeout" {
                v += 0.25;
            }
            v + bonus
        }
    }
}

/// Ações conjuntas podadas para um lado.
pub fn joint_actions(ds: &Dataset, st: &BattleState, side: usize, k: usize) -> Vec<Vec<(Slot, Action)>> {
    joint_actions_with(ds, st, side, k, &[])
}

/// Como `joint_actions`, garantindo que ações específicas (ex.: a escolhida pelo jogador) não sejam podadas.
pub fn joint_actions_with(ds: &Dataset, st: &BattleState, side: usize, k: usize, force: &[(Slot, Action)]) -> Vec<Vec<(Slot, Action)>> {
    let slots: Vec<Slot> = (0..st.sides[side].active.len()).map(|slot| Slot { side, slot }).filter(|s| st.mon(*s).is_some()).collect();
    if slots.is_empty() {
        return vec![vec![]];
    }
    let per: Vec<Vec<(Slot, Action)>> = slots
        .iter()
        .map(|s| {
            let mut v: Vec<(f64, Action)> = st.legal_actions(ds, *s).into_iter().map(|a| (quick_value(ds, st, *s, &a), a)).collect();
            v.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
            // garante ao menos uma troca e uma proteção quando existirem
            let mut keep: Vec<Action> = v.iter().take(k).map(|x| x.1.clone()).collect();
            if let Some(sw) = v.iter().find(|x| matches!(x.1, Action::Switch { .. })) {
                if !keep.contains(&sw.1) {
                    keep.push(sw.1.clone());
                }
            }
            for (fs, fa) in force {
                if fs == s && !keep.contains(fa) && v.iter().any(|x| &x.1 == fa) {
                    keep.push(fa.clone());
                }
            }
            keep.into_iter().map(|a| (*s, a)).collect()
        })
        .collect();
    let mut out: Vec<Vec<(Slot, Action)>> = vec![vec![]];
    for options in per {
        let mut next = Vec::new();
        for prefix in &out {
            for o in &options {
                // Evita duas trocas para o mesmo reserva ou duas Megas
                let clash = prefix.iter().any(|(_, a)| match (a, &o.1) {
                    (Action::Switch { to: x }, Action::Switch { to: y }) => x == y,
                    (Action::Move { mega: true, .. }, Action::Move { mega: true, .. }) => true,
                    _ => false,
                });
                if !clash {
                    let mut p = prefix.clone();
                    p.push(o.clone());
                    next.push(p);
                }
            }
        }
        out = next;
    }
    out
}

/// Política gulosa pública (simulador/treino).
pub fn greedy_policy(ds: &Dataset, st: &BattleState, side: usize, rng: &mut SmallRng) -> Vec<(Slot, Action)> {
    greedy(ds, st, side, rng)
}

/// Política gulosa para rollouts: maior valor imediato.
fn greedy(ds: &Dataset, st: &BattleState, side: usize, rng: &mut SmallRng) -> Vec<(Slot, Action)> {
    let mut v = Vec::new();
    for slot in 0..st.sides[side].active.len() {
        let s = Slot { side, slot };
        if st.mon(s).is_none() {
            continue;
        }
        let acts = st.legal_actions(ds, s);
        let best = acts
            .iter()
            .filter(|a| !matches!(a, Action::Switch { .. }))
            .map(|a| (quick_value(ds, st, s, a) + rng.gen::<f64>() * 0.05, a))
            .max_by(|a, b| a.0.partial_cmp(&b.0).unwrap())
            .map(|x| x.1.clone())
            .unwrap_or(Action::Pass);
        v.push((s, best));
    }
    v
}

/// Entrada da busca: estados determinizados (hipóteses) com pesos.
pub struct SearchInput<'a> {
    pub ds: &'a Dataset,
    pub worlds: Vec<(BattleState, f64)>,
    pub side: usize,
    pub budget: Budget,
    pub data_confidence: f32,
    pub hidden_info: f32,
    pub unknowns: Vec<String>,
    pub seed: u64,
    /// Ações que devem ser avaliadas mesmo se a poda as descartaria (revisão de replays).
    pub force: Vec<(Slot, Action)>,
}

pub struct Cancelled;

/// Busca progressiva. `on_progress` recebe recomendações parciais; `cancel` interrompe.
pub fn recommend(input: &SearchInput, cancel: &AtomicBool, mut on_progress: impl FnMut(&Recommendation)) -> Result<Recommendation, Cancelled> {
    let t0 = Instant::now();
    let ds = input.ds;
    let base = &input.worlds.first().ok_or(Cancelled)?.0;
    let side = input.side;
    let mine = joint_actions_with(ds, base, side, input.budget.top_k_per_slot, &input.force);
    let theirs = joint_actions(ds, base, 1 - side, input.budget.top_k_per_slot.min(8));
    let (ni, nj) = (mine.len(), theirs.len());
    let mut sum = vec![vec![0.0f64; nj]; ni];
    let mut cnt = vec![vec![0u32; nj]; ni];
    let total_w: f64 = input.worlds.iter().map(|w| w.1).sum::<f64>().max(1e-9);
    let threads = input.budget.threads.max(1).min(ni.max(1));
    let mut rounds = 0u32;
    let mut sims = 0u64;
    let mut last: Option<Recommendation> = None;
    let mut next_report = 1u32;
    while rounds < input.budget.max_rounds {
        if cancel.load(Ordering::Relaxed) {
            return Err(Cancelled);
        }
        if t0.elapsed().as_millis() as u64 >= input.budget.max_ms && rounds > 0 {
            break;
        }
        // Uma amostra para cada par (i, j), em paralelo por blocos de i.
        let world_pick = {
            let mut r = SmallRng::seed_from_u64(input.seed ^ (rounds as u64).wrapping_mul(0x9E37_79B9));
            let mut x = r.gen::<f64>() * total_w;
            let mut k = 0;
            for (i, w) in input.worlds.iter().enumerate() {
                x -= w.1;
                if x <= 0.0 {
                    k = i;
                    break;
                }
                k = i;
            }
            k
        };
        let world = &input.worlds[world_pick].0;
        let chunk = ni.div_ceil(threads);
        let results: Vec<Vec<(usize, usize, f64)>> = std::thread::scope(|sc| {
            let hs: Vec<_> = (0..threads)
                .map(|tid| {
                    let mine = &mine;
                    let theirs = &theirs;
                    sc.spawn(move || {
                        let mut rng = SmallRng::seed_from_u64(input.seed.wrapping_add((rounds as u64) << 20).wrapping_add(tid as u64));
                        let mut out = Vec::new();
                        for i in (tid * chunk)..((tid + 1) * chunk).min(ni) {
                            if cancel.load(Ordering::Relaxed) {
                                break;
                            }
                            for j in 0..nj {
                                let mut st = world.clone();
                                let mut choices = mine[i].clone();
                                choices.extend(theirs[j].iter().cloned());
                                st.step(ds, &choices, &mut rng);
                                for _ in 0..input.budget.rollout_depth {
                                    if st.winner.is_some() {
                                        break;
                                    }
                                    let mut c = greedy(ds, &st, side, &mut rng);
                                    c.extend(greedy(ds, &st, 1 - side, &mut rng));
                                    st.step(ds, &c, &mut rng);
                                }
                                out.push((i, j, evaluate(&st, side)));
                            }
                        }
                        out
                    })
                })
                .collect();
            hs.into_iter().map(|h| h.join().unwrap_or_default()).collect()
        });
        for (i, j, v) in results.into_iter().flatten() {
            sum[i][j] += v;
            cnt[i][j] += 1;
            sims += 1;
        }
        rounds += 1;
        if rounds >= next_report || rounds == input.budget.max_rounds {
            next_report *= 2;
            let r = build(input, base, &mine, &theirs, &sum, &cnt, rounds, sims, t0.elapsed().as_millis() as u64, false);
            on_progress(&r);
            last = Some(r);
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(Cancelled);
    }
    let _ = last;
    let r = build(input, base, &mine, &theirs, &sum, &cnt, rounds, sims, t0.elapsed().as_millis() as u64, true);
    on_progress(&r);
    Ok(r)
}

#[allow(clippy::too_many_arguments)]
fn build(
    input: &SearchInput,
    base: &BattleState,
    mine: &[Vec<(Slot, Action)>],
    theirs: &[Vec<(Slot, Action)>],
    sum: &[Vec<f64>],
    cnt: &[Vec<u32>],
    rounds: u32,
    sims: u64,
    elapsed: u64,
    complete: bool,
) -> Recommendation {
    let ds = input.ds;
    let side = input.side;
    let mean = |i: usize, j: usize| if cnt[i][j] == 0 { 0.5 } else { sum[i][j] / cnt[i][j] as f64 };
    // Modelo do oponente: softmax sobre as respostas que mais nos prejudicam (temperatura 0.05).
    let tau = 0.05;
    let opp_weights = |i: usize| -> Vec<f64> {
        let vals: Vec<f64> = (0..theirs.len()).map(|j| -mean(i, j) / tau).collect();
        let mx = vals.iter().cloned().fold(f64::MIN, f64::max);
        let e: Vec<f64> = vals.iter().map(|v| (v - mx).exp()).collect();
        let s: f64 = e.iter().sum();
        e.into_iter().map(|x| x / s).collect()
    };
    let mut scored: Vec<(usize, f64, f64, f64)> = (0..mine.len())
        .map(|i| {
            let w = opp_weights(i);
            let uniform: f64 = (0..theirs.len()).map(|j| mean(i, j)).sum::<f64>() / theirs.len().max(1) as f64;
            let expected: f64 = 0.5 * uniform + 0.5 * (0..theirs.len()).map(|j| w[j] * mean(i, j)).sum::<f64>();
            let worst = (0..theirs.len()).map(|j| mean(i, j)).fold(1.0, f64::min);
            (i, expected, worst, 0.7 * expected + 0.3 * worst)
        })
        .collect();
    scored.sort_by(|a, b| b.3.partial_cmp(&a.3).unwrap());
    let mk = |(i, e, w, r): (usize, f64, f64, f64)| -> ActionEval {
        let acts = mine[i].clone();
        let label = acts.iter().map(|(s, a)| action_label(ds, base, *s, a)).collect::<Vec<_>>().join(" + ");
        let damage = damage_for(ds, base, &acts);
        let mfp = first_probs(ds, base, &acts);
        let mut just = Vec::new();
        for d in &damage {
            if !d.supported {
                just.push(format!("{} → {}: dano não modelado", d.mv, d.target));
                continue;
            }
            let ko = d.ko_chance.map(|k| format!(", chance de KO {:.0}%", (k * 100.0).max(0.0))).unwrap_or_default();
            just.push(format!("{} em {}: {:.0}–{:.0}%{ko}", d.mv, d.target, d.min_pct, d.max_pct));
        }
        for (n, p) in &mfp {
            if *p >= 0.99 {
                just.push(format!("{n} age antes dos oponentes ativos"));
            } else if *p <= 0.01 {
                just.push(format!("{n} age depois dos oponentes"));
            }
        }
        just.push(format!("Resultado esperado {:.2} e pior caso {:.2} (escala heurística 0–1)", e, w));
        ActionEval {
            label,
            actions: acts,
            heuristic_expected: e,
            heuristic_worst: w,
            robust_score: r,
            damage,
            moves_first_probability: mfp,
            justification: just,
        }
    };
    let best = mk(scored[0]);
    let second = scored.get(1).map(|x| mk(*x));
    let cons_idx = scored.iter().max_by(|a, b| a.2.partial_cmp(&b.2).unwrap()).copied();
    let conservative = cons_idx.filter(|c| c.0 != scored[0].0).map(mk);
    let wb = opp_weights(scored[0].0);
    let mut resp: Vec<OppResponse> = (0..theirs.len())
        .map(|j| OppResponse {
            label: theirs[j].iter().map(|(s, a)| action_label(ds, base, *s, a)).collect::<Vec<_>>().join(" + "),
            weight: wb[j],
            heuristic_for_us: mean(scored[0].0, j),
        })
        .collect();
    resp.sort_by(|a, b| b.weight.partial_cmp(&a.weight).unwrap());
    resp.truncate(3);
    let risks = risks(ds, base, side);
    let ranking = scored
        .iter()
        .map(|(i, e, w, r)| RankedAction {
            label: mine[*i].iter().map(|(s, a)| action_label(ds, base, *s, a)).collect::<Vec<_>>().join(" + "),
            actions: mine[*i].clone(),
            robust: *r,
            expected: *e,
            worst: *w,
        })
        .collect();
    let search = (rounds as f32 / input.budget.max_rounds.max(1) as f32).min(1.0);
    let overall = (input.data_confidence * 0.4 + input.hidden_info * 0.35 + search * 0.25).clamp(0.0, 1.0);
    Recommendation {
        best,
        second,
        conservative,
        opponent_responses: resp,
        risks,
        confidence: Confidence { data: input.data_confidence, hidden_info: input.hidden_info, search, overall, unknowns: input.unknowns.clone() },
        rounds,
        simulations: sims,
        elapsed_ms: elapsed,
        complete,
        disclaimer: "Estimativa baseada em simulação e hipóteses; não garante a melhor jogada.".into(),
        ranking,
    }
}

fn damage_for(ds: &Dataset, st: &BattleState, acts: &[(Slot, Action)]) -> Vec<DamageSummary> {
    let mut v = Vec::new();
    for (s, a) in acts {
        let Action::Move { idx, target, .. } = a else { continue };
        let Some(m) = st.mon(*s) else { continue };
        let Some(mv) = m.moves.get(*idx).and_then(|x| ds.move_(x)) else { continue };
        if !mv.is_damaging() {
            continue;
        }
        let targets: Vec<Slot> = if mv.is_spread() { st.foes(s.side) } else { target.iter().copied().collect() };
        for t in targets {
            let Some(tm) = st.mon(t) else { continue };
            let sd = &st.sides[t.side];
            let f = FieldCtx {
                weather: st.weather(),
                terrain: st.field.terrain,
                doubles: st.format == Format::Doubles,
                spread: mv.is_spread() && st.foes(s.side).len() > 1,
                reflect: sd.reflect > 0,
                light_screen: sd.light_screen > 0,
                aurora_veil: sd.aurora_veil > 0,
                helping_hand: false,
            };
            let r = damage::calculate(ds, &m.combatant(st.level), &tm.combatant(st.level), mv, &f);
            v.push(DamageSummary {
                user: m.species.clone(),
                mv: mv.name.clone(),
                target: ds.species(&tm.species).map(|x| x.name.clone()).unwrap_or(tm.species.clone()),
                min_pct: r.min_pct,
                max_pct: r.max_pct,
                ko_chance: if r.supported { Some(r.ko.by_hits[0]) } else { None },
                supported: r.supported,
            });
        }
    }
    v
}

fn first_probs(ds: &Dataset, st: &BattleState, acts: &[(Slot, Action)]) -> Vec<(String, f64)> {
    let tr = st.field.trick_room > 0;
    let mut v = Vec::new();
    for (s, a) in acts {
        let Action::Move { idx, .. } = a else { continue };
        let Some(m) = st.mon(*s) else { continue };
        let pr = m.moves.get(*idx).and_then(|x| ds.move_(x)).map(|x| x.priority).unwrap_or(0);
        let me = Actor { id: m.species.clone(), priority: pr, speed: st.speed_of(*s) };
        let mut p = 1.0;
        for f in st.foes(s.side) {
            p *= p_first(&me, &Actor { id: String::new(), priority: 0, speed: st.speed_of(f) }, tr);
        }
        v.push((ds.species(&m.species).map(|x| x.name.clone()).unwrap_or(m.species.clone()), p));
    }
    v
}

/// Riscos: golpes adversários (revelados/hipotéticos) com chance relevante de KO em nossos ativos.
fn risks(ds: &Dataset, st: &BattleState, side: usize) -> Vec<String> {
    let mut out = Vec::new();
    for f in st.foes(side) {
        let fm = st.mon(f).unwrap();
        for mid in &fm.moves {
            let Some(mv) = ds.move_(mid) else { continue };
            if !mv.is_damaging() {
                continue;
            }
            for slot in 0..st.sides[side].active.len() {
                let t = Slot { side, slot };
                let Some(tm) = st.mon(t) else { continue };
                let fx = FieldCtx {
                    weather: st.weather(),
                    terrain: st.field.terrain,
                    doubles: st.format == Format::Doubles,
                    spread: mv.is_spread(),
                    ..Default::default()
                };
                let r = damage::calculate(ds, &fm.combatant(st.level), &tm.combatant(st.level), mv, &fx);
                let p = r.ko.by_hits.first().copied().unwrap_or(0.0);
                if p >= 0.25 {
                    let tag = if fm.revealed.moves.contains(mid) { "revelado" } else { "hipótese" };
                    out.push(format!(
                        "{} pode nocautear {} com {} ({:.0}%, {tag})",
                        ds.species(&fm.species).map(|x| x.name.clone()).unwrap_or_default(),
                        ds.species(&tm.species).map(|x| x.name.clone()).unwrap_or_default(),
                        mv.name,
                        p * 100.0
                    ));
                }
            }
        }
    }
    out.sort();
    out.dedup();
    out.truncate(6);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::battle::tests::set;
    use crate::data::{fixtures::dataset, Ruleset};

    fn input<'a>(ds: &'a Dataset, st: BattleState) -> SearchInput<'a> {
        SearchInput {
            ds,
            worlds: vec![(st, 1.0)],
            side: 0,
            budget: Budget { max_ms: 3000, max_rounds: 12, threads: 2, top_k_per_slot: 6, rollout_depth: 1, determinizations: 1 },
            data_confidence: 0.7,
            hidden_info: 0.5,
            unknowns: vec![],
            seed: 42,
            force: vec![],
        }
    }

    #[test]
    fn picks_super_effective_ko_in_singles() {
        let ds = dataset();
        let rs = Ruleset::builtin_singles();
        let a = [set(
            "garchomp",
            "roughskin",
            None,
            "jolly",
            Stats { atk: 32, spe: 32, hp: 2, ..Default::default() },
            &["earthquake", "dragonclaw", "protect", "swordsdance"],
        )];
        let b = [set("incineroar", "blaze", None, "serious", Stats::default(), &["flareblitz", "knockoff"])];
        let st = BattleState::new(ds, &rs, [&a, &b]).unwrap();
        let cancel = AtomicBool::new(false);
        let mut partials = 0;
        let r = recommend(&input(ds, st), &cancel, |_| partials += 1).ok().unwrap();
        assert!(r.best.label.contains("Earthquake"), "{}", r.best.label);
        assert!(partials >= 2, "resultados progressivos");
        assert!(r.best.damage[0].ko_chance.unwrap() > 0.99);
        assert!(r.second.is_some());
        assert!(r.complete);
    }

    /// Benchmark (release): primeira recomendação válida em Doubles no perfil Ultra Lite dentro do orçamento.
    #[test]
    #[ignore]
    fn perf_ultra_lite_doubles_budget() {
        let ds = dataset();
        let rs = Ruleset::builtin_doubles();
        let a = [
            set("incineroar", "intimidate", None, "careful", Stats::default(), &["fakeout", "flareblitz", "darkestlariat", "protect"]),
            set(
                "garchomp",
                "roughskin",
                None,
                "jolly",
                Stats { atk: 32, spe: 32, ..Default::default() },
                &["earthquake", "rockslide", "protect", "dragonclaw"],
            ),
        ];
        let b = [
            set("whimsicott", "prankster", None, "timid", Stats::default(), &["tailwind", "moonblast", "protect", "encore"]),
            set("kingambit", "defiant", None, "adamant", Stats::default(), &["kowtowcleave", "suckerpunch", "protect", "ironhead"]),
        ];
        let st = BattleState::new(ds, &rs, [&a, &b]).unwrap();
        let mut inp = input(ds, st);
        inp.budget = Budget::for_profile(Profile::UltraLite);
        let cancel = AtomicBool::new(false);
        let t0 = Instant::now();
        let mut first: Option<u128> = None;
        let r = recommend(&inp, &cancel, |_| {
            if first.is_none() {
                first = Some(t0.elapsed().as_millis());
            }
        })
        .ok()
        .unwrap();
        let total = t0.elapsed().as_millis();
        eprintln!("primeiro resultado {:?} ms, total {total} ms, {} simulações", first, r.simulations);
        assert!(first.unwrap() < 600, "primeiro resultado em < 600 ms");
        assert!(total < 1500);
    }

    #[test]
    fn doubles_joint_actions_and_cancel() {
        let ds = dataset();
        let rs = Ruleset::builtin_doubles();
        let a = [
            set("incineroar", "intimidate", None, "careful", Stats::default(), &["fakeout", "knockoff", "flareblitz", "protect"]),
            set(
                "garchomp",
                "roughskin",
                None,
                "jolly",
                Stats { atk: 32, spe: 32, ..Default::default() },
                &["earthquake", "rockslide", "protect", "dragonclaw"],
            ),
        ];
        let b = [
            set("whimsicott", "prankster", None, "timid", Stats::default(), &["tailwind", "moonblast", "protect"]),
            set("kingambit", "defiant", None, "adamant", Stats::default(), &["kowtowcleave", "suckerpunch", "protect"]),
        ];
        let st = BattleState::new(ds, &rs, [&a, &b]).unwrap();
        let ja = joint_actions(ds, &st, 0, 6);
        assert!(ja.len() > 10 && ja.iter().all(|x| x.len() == 2));
        let cancel = AtomicBool::new(true);
        assert!(recommend(&input(ds, st.clone()), &cancel, |_| {}).is_err(), "cancelamento respeitado");
        let cancel = AtomicBool::new(false);
        let r = recommend(&input(ds, st), &cancel, |_| {}).ok().unwrap();
        assert_eq!(r.best.actions.len(), 2);
        assert!(r.confidence.overall > 0.0 && r.confidence.overall <= 1.0);
        assert!(r.best.heuristic_expected >= 0.0 && r.best.heuristic_expected <= 1.0);
    }
}
