//! Speed Engine: velocidade efetiva, ordem de ações, empates e faixas desconhecidas.
//! Desenvolvido por Marcelo de Oliveira Lima

use crate::model::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SpeedCtx {
    pub stat: u16,
    #[serde(default)]
    pub stage: i8,
    #[serde(default)]
    pub ability: String,
    #[serde(default)]
    pub item: Option<String>,
    #[serde(default)]
    pub paralyzed: bool,
    #[serde(default)]
    pub tailwind: bool,
    #[serde(default)]
    pub weather: Option<Weather>,
    #[serde(default)]
    pub terrain: Option<Terrain>,
}

/// Velocidade efetiva (Gen 9): estágio -> modificadores encadeados -> paralisia (x0,5).
pub fn effective_speed(c: &SpeedCtx) -> u32 {
    let mut s = apply_stage(c.stat as u32, c.stage);
    let mut mods: Vec<u32> = Vec::new();
    let w = c.weather;
    match c.ability.as_str() {
        "swiftswim" if w == Some(Weather::Rain) => mods.push(8192),
        "chlorophyll" if w == Some(Weather::Sun) => mods.push(8192),
        "sandrush" if w == Some(Weather::Sand) => mods.push(8192),
        "slushrush" if w == Some(Weather::Snow) => mods.push(8192),
        "surgesurfer" if c.terrain == Some(Terrain::Electric) => mods.push(8192),
        "quickfeet" if c.paralyzed => mods.push(6144),
        _ => {}
    }
    match c.item.as_deref() {
        Some("choicescarf") => mods.push(6144),
        Some("ironball") | Some("machobrace") | Some("powerweight") | Some("powerbracer") | Some("powerbelt") | Some("powerlens") | Some("powerband")
        | Some("poweranklet") => mods.push(2048),
        _ => {}
    }
    if c.tailwind {
        mods.push(8192);
    }
    let m = mods.iter().fold(4096u32, |a, x| ((a as u64 * *x as u64 + 2048) >> 12) as u32);
    s = crate::damage::modify(s, m);
    if c.paralyzed && c.ability != "quickfeet" {
        s /= 2;
    }
    s.min(10000)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Actor {
    pub id: String,
    pub priority: i8,
    pub speed: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderEntry {
    pub id: String,
    pub priority: i8,
    pub speed: u32,
    pub position: usize,
    pub tie_group: Option<usize>,
}

/// Ordena ações por prioridade e velocidade (invertida sob Trick Room). Empates recebem grupo comum.
pub fn order(actors: &[Actor], trick_room: bool) -> Vec<OrderEntry> {
    let mut v: Vec<&Actor> = actors.iter().collect();
    v.sort_by(|a, b| b.priority.cmp(&a.priority).then_with(|| if trick_room { a.speed.cmp(&b.speed) } else { b.speed.cmp(&a.speed) }));
    let mut out: Vec<OrderEntry> = Vec::new();
    let mut group = 0usize;
    for (i, a) in v.iter().enumerate() {
        let tied_prev = i > 0 && v[i - 1].priority == a.priority && v[i - 1].speed == a.speed;
        let tied_next = i + 1 < v.len() && v[i + 1].priority == a.priority && v[i + 1].speed == a.speed;
        let tie = if tied_prev {
            out[i - 1].tie_group
        } else if tied_next {
            group += 1;
            Some(group)
        } else {
            None
        };
        out.push(OrderEntry { id: a.id.clone(), priority: a.priority, speed: a.speed, position: i, tie_group: tie });
    }
    out
}

/// Probabilidade de `a` agir antes de `b`.
pub fn p_first(a: &Actor, b: &Actor, trick_room: bool) -> f64 {
    if a.priority != b.priority {
        return if a.priority > b.priority { 1.0 } else { 0.0 };
    }
    if a.speed == b.speed {
        return 0.5;
    }
    let faster = a.speed > b.speed;
    if faster != trick_room {
        1.0
    } else {
        0.0
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum RangeVerdict {
    AlwaysFaster,
    AlwaysSlower,
    Depends { tie_possible: bool },
}

/// Compara uma velocidade conhecida com uma faixa desconhecida [lo, hi] do oponente.
pub fn compare_range(mine: u32, lo: u32, hi: u32, trick_room: bool) -> RangeVerdict {
    let (f, s) = if mine > hi {
        (true, false)
    } else if mine < lo {
        (false, true)
    } else {
        (false, false)
    };
    match (f, s, trick_room) {
        (true, _, false) | (_, true, true) => RangeVerdict::AlwaysFaster,
        (true, _, true) | (_, true, false) => RangeVerdict::AlwaysSlower,
        _ => RangeVerdict::Depends { tie_possible: mine >= lo && mine <= hi },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn modifiers() {
        let base = SpeedCtx { stat: 100, ..Default::default() };
        assert_eq!(effective_speed(&base), 100);
        assert_eq!(effective_speed(&SpeedCtx { tailwind: true, ..base.clone() }), 200);
        assert_eq!(effective_speed(&SpeedCtx { paralyzed: true, ..base.clone() }), 50);
        assert_eq!(effective_speed(&SpeedCtx { item: Some("choicescarf".into()), ..base.clone() }), 150);
        assert_eq!(effective_speed(&SpeedCtx { stage: 1, item: Some("choicescarf".into()), ..base.clone() }), 225);
        assert_eq!(effective_speed(&SpeedCtx { ability: "swiftswim".into(), weather: Some(Weather::Rain), ..base.clone() }), 200);
        assert_eq!(effective_speed(&SpeedCtx { ability: "swiftswim".into(), weather: Some(Weather::Sun), ..base }), 100);
    }
    #[test]
    fn ordering_trick_room_priority_ties() {
        let a = Actor { id: "a".into(), priority: 0, speed: 100 };
        let b = Actor { id: "b".into(), priority: 0, speed: 50 };
        let c = Actor { id: "c".into(), priority: 1, speed: 10 };
        let d = Actor { id: "d".into(), priority: 0, speed: 50 };
        let o = order(&[a.clone(), b.clone(), c.clone(), d.clone()], false);
        assert_eq!(o[0].id, "c");
        assert_eq!(o[1].id, "a");
        assert!(o[2].tie_group.is_some() && o[2].tie_group == o[3].tie_group);
        let tr = order(&[a.clone(), b.clone(), c.clone()], true);
        assert_eq!(tr.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), vec!["c", "b", "a"]);
        assert_eq!(p_first(&b, &d, false), 0.5);
        assert_eq!(p_first(&b, &a, true), 1.0);
    }
    #[test]
    fn ranges() {
        assert_eq!(compare_range(130, 72, 123, false), RangeVerdict::AlwaysFaster);
        assert_eq!(compare_range(130, 72, 123, true), RangeVerdict::AlwaysSlower);
        assert_eq!(compare_range(100, 72, 123, false), RangeVerdict::Depends { tie_possible: true });
    }
}
