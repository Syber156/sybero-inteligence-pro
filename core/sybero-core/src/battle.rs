//! Battle Engine: estado de batalha Singles/Doubles e resolução de turnos.
//! Mecânicas específicas do Champions seguem o mod de referência (paralisia 1/8, sono 2-3 turnos,
//! congelamento máx. 3 turnos, uma Mega Evolução por batalha). Mecânicas não modeladas são listadas em SPEC.md.
//! Desenvolvido por Marcelo de Oliveira Lima

use crate::damage::{self, Combatant, FieldCtx};
use crate::data::{calc_stats, to_id, Dataset, Move, Ruleset};
use crate::model::*;
use crate::speed::{effective_speed, SpeedCtx};
use rand::Rng;
use serde::{Deserialize, Serialize};

/// Configuração de um integrante (entrada de time).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Hash)]
pub struct PokemonSet {
    pub species: String,
    #[serde(default)]
    pub ability: String,
    #[serde(default)]
    pub item: Option<String>,
    #[serde(default = "serious")]
    pub nature: String,
    /// Pontos de treinamento (Stat Points no Champions).
    #[serde(default)]
    pub sp: Stats,
    pub moves: Vec<String>,
}
fn serious() -> String {
    "serious".into()
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Revealed {
    pub moves: Vec<String>,
    pub item: bool,
    pub ability: bool,
    pub species: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BattleMon {
    pub species: String,
    pub base_species: String,
    pub types: Vec<Type>,
    pub stats: Stats,
    pub max_hp: u16,
    pub hp: u16,
    pub status: Option<Status>,
    pub status_turns: u8,
    pub boosts: Boosts,
    pub ability: String,
    pub item: Option<String>,
    pub moves: Vec<String>,
    pub mega_target: Option<String>,
    pub is_mega: bool,
    pub sp: Stats,
    pub nature: String,
    pub turns_active: u16,
    pub protect_streak: u8,
    pub protected: bool,
    pub flinched: bool,
    pub choice_lock: Option<String>,
    pub last_move: Option<String>,
    pub revealed: Revealed,
    /// Pontuação de confiança da hipótese (1.0 = dados confirmados).
    #[serde(default = "one")]
    pub certainty: f32,
}
fn one() -> f32 {
    1.0
}

impl BattleMon {
    pub fn from_set(ds: &Dataset, rs: &Ruleset, set: &PokemonSet) -> Result<BattleMon, String> {
        let sp = ds.species(&set.species).ok_or_else(|| format!("espécie desconhecida: {}", set.species))?;
        let stats = calc_stats(rs, &sp.base, &set.sp, ds.nature(&set.nature));
        let mega_target = set.item.as_deref().and_then(|i| ds.mega_for(&sp.id, i)).map(|m| m.id.clone());
        Ok(BattleMon {
            species: sp.id.clone(),
            base_species: sp.base_species.clone(),
            types: sp.type_list(),
            stats,
            max_hp: stats.hp,
            hp: stats.hp,
            status: None,
            status_turns: 0,
            boosts: Boosts::default(),
            ability: to_id(&set.ability),
            item: set.item.as_ref().map(|i| to_id(i)).filter(|i| !i.is_empty()),
            moves: set.moves.iter().map(|m| to_id(m)).collect(),
            mega_target,
            is_mega: false,
            sp: set.sp,
            nature: to_id(&set.nature),
            turns_active: 0,
            protect_streak: 0,
            protected: false,
            flinched: false,
            choice_lock: None,
            last_move: None,
            revealed: Revealed::default(),
            certainty: 1.0,
        })
    }
    pub fn fainted(&self) -> bool {
        self.hp == 0
    }
    pub fn hp_frac(&self) -> f64 {
        self.hp as f64 / self.max_hp.max(1) as f64
    }
    pub fn has_item(&self, i: &str) -> bool {
        self.item.as_deref() == Some(i)
    }
    pub fn grounded(&self) -> bool {
        !self.types.contains(&Type::Flying) && self.ability != "levitate" && !self.has_item("airballoon")
    }
    pub fn combatant(&self, level: u8) -> Combatant {
        Combatant {
            species: self.species.clone(),
            types: self.types.clone(),
            level,
            stats: self.stats,
            boosts: self.boosts,
            ability: self.ability.clone(),
            item: self.item.clone(),
            status: self.status,
            hp: self.hp,
            max_hp: self.max_hp,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Side {
    pub team: Vec<BattleMon>,
    pub active: Vec<Option<usize>>,
    pub tailwind: u8,
    pub reflect: u8,
    pub light_screen: u8,
    pub aurora_veil: u8,
    pub stealth_rock: bool,
    pub spikes: u8,
    pub toxic_spikes: u8,
    pub sticky_web: bool,
    pub mega_used: bool,
    pub follow_me: Option<usize>,
    pub wide_guard: bool,
    pub quick_guard: bool,
    pub helping_hand: [bool; 2],
}

impl Side {
    pub fn alive(&self) -> usize {
        self.team.iter().filter(|m| !m.fainted()).count()
    }
    pub fn bench(&self) -> Vec<usize> {
        (0..self.team.len()).filter(|i| !self.team[*i].fainted() && !self.active.contains(&Some(*i))).collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Field {
    pub weather: Option<Weather>,
    pub weather_turns: u8,
    pub terrain: Option<Terrain>,
    pub terrain_turns: u8,
    pub trick_room: u8,
    pub turn: u32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub struct Slot {
    pub side: usize,
    pub slot: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum Action {
    Move { idx: usize, target: Option<Slot>, mega: bool },
    Switch { to: usize },
    Pass,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Event {
    Turn(u32),
    SwitchIn { at: Slot, species: String },
    Mega { at: Slot, species: String },
    UseMove { at: Slot, mv: String },
    Fail { at: Slot, reason: String },
    Miss { at: Slot, target: Slot },
    Protected { target: Slot },
    Damage { target: Slot, amount: u16, hp: u16, crit: bool, eff: f32 },
    Heal { target: Slot, amount: u16, hp: u16 },
    Faint { at: Slot },
    StatusSet { at: Slot, status: Status },
    Boost { at: Slot, stat: String, delta: i8 },
    WeatherSet(Option<Weather>),
    TerrainSet(Option<Terrain>),
    TrickRoom(bool),
    SideCondition { side: usize, cond: String },
    Win(Option<usize>),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BattleState {
    pub format: Format,
    pub level: u8,
    pub ruleset: Ruleset,
    pub sides: [Side; 2],
    pub field: Field,
    pub winner: Option<Option<usize>>,
    #[serde(skip)]
    pub log_enabled: bool,
    #[serde(skip)]
    pub log: Vec<Event>,
}

// Constantes do Champions (mod de referência data/mods/champions/conditions.ts).
const PAR_FULL_CHANCE: f64 = 1.0 / 8.0;
const FRZ_THAW_CHANCE: f64 = 0.25;
const FRZ_MAX_TURNS: u8 = 3;

const PROTECT_MOVES: [&str; 8] = ["protect", "detect", "spikyshield", "kingsshield", "banefulbunker", "silktrap", "burningbulwark", "obstruct"];

impl BattleState {
    pub fn new(ds: &Dataset, rs: &Ruleset, teams: [&[PokemonSet]; 2]) -> Result<BattleState, String> {
        let n = rs.format.active_slots();
        let mut sides: [Side; 2] = Default::default();
        for (i, t) in teams.iter().enumerate() {
            if t.is_empty() {
                return Err(format!("lado {i} sem Pokémon"));
            }
            sides[i].team = t.iter().map(|s| BattleMon::from_set(ds, rs, s)).collect::<Result<_, _>>()?;
            sides[i].active = (0..n).map(|k| if k < t.len() { Some(k) } else { None }).collect();
        }
        let mut st = BattleState {
            format: rs.format,
            level: rs.level,
            ruleset: rs.clone(),
            sides,
            field: Field::default(),
            winner: None,
            log_enabled: false,
            log: Vec::new(),
        };
        st.field.turn = 0;
        // Efeitos de entrada inicial (ordem por velocidade)
        let mut entries: Vec<Slot> = st.active_slots();
        entries.sort_by_key(|s| std::cmp::Reverse(st.speed_of(*s)));
        for s in entries {
            st.on_switch_in(s);
        }
        Ok(st)
    }

    fn emit(&mut self, e: Event) {
        if self.log_enabled {
            self.log.push(e);
        }
    }

    pub fn active_slots(&self) -> Vec<Slot> {
        let mut v = Vec::new();
        for side in 0..2 {
            for (slot, a) in self.sides[side].active.iter().enumerate() {
                if let Some(i) = a {
                    if !self.sides[side].team[*i].fainted() {
                        v.push(Slot { side, slot });
                    }
                }
            }
        }
        v
    }
    pub fn mon(&self, s: Slot) -> Option<&BattleMon> {
        self.sides[s.side].active.get(s.slot).copied().flatten().map(|i| &self.sides[s.side].team[i]).filter(|m| !m.fainted())
    }
    fn mon_mut(&mut self, s: Slot) -> Option<&mut BattleMon> {
        let i = self.sides[s.side].active.get(s.slot).copied().flatten()?;
        let m = &mut self.sides[s.side].team[i];
        if m.fainted() {
            None
        } else {
            Some(m)
        }
    }
    pub fn weather(&self) -> Option<Weather> {
        let suppressed = self.active_slots().iter().any(|s| self.mon(*s).map(|m| m.ability == "cloudnine" || m.ability == "airlock").unwrap_or(false));
        if suppressed {
            None
        } else {
            self.field.weather
        }
    }
    pub fn speed_of(&self, s: Slot) -> u32 {
        let Some(m) = self.mon(s) else { return 0 };
        effective_speed(&SpeedCtx {
            stat: m.stats.spe,
            stage: m.boosts.spe,
            ability: m.ability.clone(),
            item: m.item.clone(),
            paralyzed: m.status == Some(Status::Par),
            tailwind: self.sides[s.side].tailwind > 0,
            weather: self.weather(),
            terrain: self.field.terrain,
        })
    }
    pub fn foes(&self, side: usize) -> Vec<Slot> {
        self.active_slots().into_iter().filter(|s| s.side != side).collect()
    }
    pub fn ally(&self, s: Slot) -> Option<Slot> {
        if self.format == Format::Singles {
            return None;
        }
        let a = Slot { side: s.side, slot: 1 - s.slot };
        self.mon(a).map(|_| a)
    }

    /// Ações legais de um slot.
    pub fn legal_actions(&self, ds: &Dataset, s: Slot) -> Vec<Action> {
        let Some(m) = self.mon(s) else { return vec![Action::Pass] };
        let mut v = Vec::new();
        let can_mega = m.mega_target.is_some() && !m.is_mega && !self.sides[s.side].mega_used;
        for (idx, mid) in m.moves.iter().enumerate() {
            if let Some(lock) = &m.choice_lock {
                if lock != mid {
                    continue;
                }
            }
            let Some(mv) = ds.move_(mid) else { continue };
            if matches!(mv.id.as_str(), "fakeout" | "firstimpression") && m.turns_active > 0 {
                continue;
            }
            let targets: Vec<Option<Slot>> = match mv.target.as_str() {
                "normal" | "any" | "adjacentFoe" => {
                    let f = self.foes(s.side);
                    if f.is_empty() {
                        vec![None]
                    } else {
                        f.into_iter().map(Some).collect()
                    }
                }
                "adjacentAlly" => match self.ally(s) {
                    Some(a) => vec![Some(a)],
                    None => continue,
                },
                _ => vec![None],
            };
            for t in targets {
                v.push(Action::Move { idx, target: t, mega: false });
                if can_mega {
                    v.push(Action::Move { idx, target: t, mega: true });
                }
            }
        }
        if v.is_empty() {
            v.push(Action::Move { idx: usize::MAX, target: self.foes(s.side).first().copied(), mega: false });
        } // Struggle
        for b in self.sides[s.side].bench() {
            v.push(Action::Switch { to: b });
        }
        v
    }

    fn priority_of(&self, ds: &Dataset, s: Slot, a: &Action) -> i8 {
        match a {
            Action::Switch { .. } => 7,
            Action::Pass => -8,
            Action::Move { idx, .. } => {
                let Some(m) = self.mon(s) else { return 0 };
                let Some(mv) = m.moves.get(*idx).and_then(|id| ds.move_(id)) else { return 0 };
                let mut p = mv.priority;
                if m.ability == "prankster" && mv.category == Category::Status {
                    p += 1;
                }
                if m.ability == "galewings" && mv.ty() == Type::Flying && m.hp == m.max_hp {
                    p += 1;
                }
                if m.ability == "triage" && (mv.drain.is_some() || mv.heal.is_some()) {
                    p += 3;
                }
                if mv.id == "grassyglide" && self.field.terrain == Some(Terrain::Grassy) && m.grounded() {
                    p += 1;
                }
                p
            }
        }
    }

    /// Resolve um turno completo. `choices`: (slot, ação) para cada Pokémon ativo.
    pub fn step<R: Rng>(&mut self, ds: &Dataset, choices: &[(Slot, Action)], rng: &mut R) {
        if self.winner.is_some() {
            return;
        }
        self.field.turn += 1;
        self.emit(Event::Turn(self.field.turn));
        // 1. Trocas
        let mut switches: Vec<(Slot, usize)> = choices.iter().filter_map(|(s, a)| if let Action::Switch { to } = a { Some((*s, *to)) } else { None }).collect();
        switches.sort_by_key(|(s, _)| std::cmp::Reverse(self.speed_of(*s)));
        for (s, to) in switches {
            self.do_switch(s, to);
        }
        // 2. Mega Evolução
        for (s, a) in choices {
            if let Action::Move { mega: true, .. } = a {
                self.mega_evolve(ds, *s);
            }
        }
        // 3. Ordem de ações (prioridade, velocidade, Trick Room, empate aleatório)
        let tr = self.field.trick_room > 0;
        let mut queue: Vec<(Slot, Action, i8, u32, u32)> = choices
            .iter()
            .filter(|(_, a)| matches!(a, Action::Move { .. }))
            .map(|(s, a)| (*s, a.clone(), self.priority_of(ds, *s, a), self.speed_of(*s), rng.gen::<u32>()))
            .collect();
        queue.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| if tr { a.3.cmp(&b.3) } else { b.3.cmp(&a.3) }).then_with(|| a.4.cmp(&b.4)));
        for (s, a, ..) in queue {
            if self.winner.is_some() {
                break;
            }
            if let Action::Move { idx, target, .. } = a {
                self.run_move(ds, s, idx, target, rng);
            }
        }
        // 4. Final de turno
        self.end_of_turn(ds);
        self.auto_replace();
        self.check_winner();
    }

    fn do_switch(&mut self, s: Slot, to: usize) {
        let side = &mut self.sides[s.side];
        if to >= side.team.len() || side.team[to].fainted() || side.active.contains(&Some(to)) {
            return;
        }
        if let Some(old) = side.active[s.slot] {
            let m = &mut side.team[old];
            m.boosts = Boosts::default();
            m.choice_lock = None;
            m.protect_streak = 0;
            m.turns_active = 0;
            if m.ability == "regenerator" && !m.fainted() {
                m.hp = (m.hp + m.max_hp / 3).min(m.max_hp);
            }
            if m.ability == "naturalcure" {
                m.status = None;
            }
            if m.status == Some(Status::Tox) {
                m.status_turns = 0;
            }
        }
        side.active[s.slot] = Some(to);
        self.on_switch_in(s);
    }

    fn on_switch_in(&mut self, s: Slot) {
        let Some(m) = self.mon(s) else { return };
        let (species, ability, types, grounded, boots) = (m.species.clone(), m.ability.clone(), m.types.clone(), m.grounded(), m.has_item("heavydutyboots"));
        self.emit(Event::SwitchIn { at: s, species });
        // Hazards
        if !boots && ability != "magicguard" {
            let side = &self.sides[s.side];
            let mut dmg = 0u32;
            let max = self.mon(s).map(|m| m.max_hp as u32).unwrap_or(0);
            if side.stealth_rock {
                let eff: f32 = types
                    .iter()
                    .map(|t| match t {
                        Type::Fire | Type::Ice | Type::Flying | Type::Bug => 2.0,
                        Type::Fighting | Type::Ground | Type::Steel => 0.5,
                        _ => 1.0,
                    })
                    .product();
                dmg += (max as f32 * eff / 8.0) as u32;
            }
            if grounded && side.spikes > 0 {
                dmg += max / [8, 6, 4][(side.spikes as usize - 1).min(2)];
            }
            let tspikes = side.toxic_spikes;
            let web = side.sticky_web;
            if dmg > 0 {
                self.apply_damage(s, dmg.max(1) as u16, false, 1.0);
            }
            if grounded && tspikes > 0 {
                if types.contains(&Type::Poison) {
                    self.sides[s.side].toxic_spikes = 0;
                } else {
                    self.try_status(s, if tspikes >= 2 { Status::Tox } else { Status::Psn }, None);
                }
            }
            if grounded && web {
                self.boost(s, "spe", -1);
            }
        }
        if self.mon(s).is_none() {
            return;
        }
        match ability.as_str() {
            "intimidate" => {
                for f in self.foes(s.side) {
                    let blocked = self.mon(f).map(|m| matches!(m.ability.as_str(), "innerfocus" | "oblivious" | "owntempo" | "scrappy")).unwrap_or(true);
                    if !blocked {
                        self.boost(f, "atk", -1);
                        if self.mon(f).map(|m| m.ability == "defiant").unwrap_or(false) {
                            self.boost(f, "atk", 2);
                        }
                        if self.mon(f).map(|m| m.ability == "competitive").unwrap_or(false) {
                            self.boost(f, "spa", 2);
                        }
                    }
                }
            }
            "drought" | "megasol" => self.set_weather(Weather::Sun, s),
            "drizzle" => self.set_weather(Weather::Rain, s),
            "sandstream" => self.set_weather(Weather::Sand, s),
            "snowwarning" => self.set_weather(Weather::Snow, s),
            "electricsurge" | "hadronengine" => self.set_terrain(Terrain::Electric, s),
            "grassysurge" => self.set_terrain(Terrain::Grassy, s),
            "psychicsurge" => self.set_terrain(Terrain::Psychic, s),
            "mistysurge" => self.set_terrain(Terrain::Misty, s),
            _ => {}
        }
    }

    fn set_weather(&mut self, w: Weather, by: Slot) {
        if self.field.weather == Some(w) {
            return;
        }
        let ext = self.mon(by).and_then(|m| m.item.clone());
        let long = matches!(
            (w, ext.as_deref()),
            (Weather::Sun, Some("heatrock")) | (Weather::Rain, Some("damprock")) | (Weather::Sand, Some("smoothrock")) | (Weather::Snow, Some("icyrock"))
        );
        self.field.weather = Some(w);
        self.field.weather_turns = if long { 8 } else { 5 };
        self.emit(Event::WeatherSet(Some(w)));
    }
    fn set_terrain(&mut self, t: Terrain, by: Slot) {
        if self.field.terrain == Some(t) {
            return;
        }
        let long = self.mon(by).map(|m| m.has_item("terrainextender")).unwrap_or(false);
        self.field.terrain = Some(t);
        self.field.terrain_turns = if long { 8 } else { 5 };
        self.emit(Event::TerrainSet(Some(t)));
    }

    fn mega_evolve(&mut self, ds: &Dataset, s: Slot) {
        if self.sides[s.side].mega_used && self.ruleset.max_megas_per_battle <= 1 {
            return;
        }
        let Some(m) = self.mon(s) else { return };
        let Some(target) = m.mega_target.clone() else { return };
        let Some(sp) = ds.species(&target) else { return };
        let i = self.sides[s.side].active[s.slot].unwrap();
        let rs = self.ruleset.clone();
        let m = &mut self.sides[s.side].team[i];
        // Recalcula atributos com a base da forma Mega; HP permanece inalterado.
        let ns = calc_stats(&rs, &sp.base, &m.sp, ds.nature(&m.nature));
        m.stats = Stats { hp: m.stats.hp, ..ns };
        m.species = sp.id.clone();
        m.types = sp.type_list();
        if let Some(a) = sp.abilities.first() {
            m.ability = a.clone();
        }
        m.is_mega = true;
        self.sides[s.side].mega_used = true;
        self.emit(Event::Mega { at: s, species: sp.id.clone() });
        // Habilidades de entrada da forma Mega
        let ab = self.mon(s).map(|m| m.ability.clone()).unwrap_or_default();
        match ab.as_str() {
            "drought" | "megasol" => self.set_weather(Weather::Sun, s),
            "drizzle" => self.set_weather(Weather::Rain, s),
            "sandstream" => self.set_weather(Weather::Sand, s),
            "snowwarning" => self.set_weather(Weather::Snow, s),
            "intimidate" => {
                for f in self.foes(s.side) {
                    self.boost(f, "atk", -1);
                }
            }
            _ => {}
        }
    }

    fn boost(&mut self, s: Slot, stat: &str, delta: i8) {
        let Some(m) = self.mon_mut(s) else { return };
        let d = if m.ability == "contrary" {
            -delta
        } else if m.ability == "simple" {
            delta * 2
        } else {
            delta
        };
        if d < 0 && matches!(m.ability.as_str(), "clearbody" | "whitesmoke" | "fullmetalbody") {
            return;
        }
        let applied = m.boosts.apply(stat, d);
        if applied != 0 {
            self.emit(Event::Boost { at: s, stat: stat.into(), delta: applied });
        }
    }

    fn try_status(&mut self, s: Slot, st: Status, by: Option<Slot>) -> bool {
        let terrain = self.field.terrain;
        let Some(m) = self.mon(s) else { return false };
        if m.status.is_some() {
            return false;
        }
        let immune = match st {
            Status::Brn => m.types.contains(&Type::Fire) || m.ability == "waterveil" || m.ability == "waterbubble",
            Status::Par => m.types.contains(&Type::Electric) || m.ability == "limber",
            Status::Psn | Status::Tox => {
                (m.types.contains(&Type::Poison) || m.types.contains(&Type::Steel))
                    && by.and_then(|b| self.mon(b)).map(|b| b.ability != "corrosion").unwrap_or(true)
                    || m.ability == "immunity"
            }
            Status::Frz => m.types.contains(&Type::Ice) || self.weather() == Some(Weather::Sun),
            Status::Slp => m.ability == "insomnia" || m.ability == "vitalspirit" || (terrain == Some(Terrain::Electric) && m.grounded()),
        } || (terrain == Some(Terrain::Misty) && m.grounded())
            || m.ability == "purifyingsalt"
            || m.ability == "comatose";
        if immune {
            return false;
        }
        let m = self.mon_mut(s).unwrap();
        m.status = Some(st);
        m.status_turns = match st {
            Status::Slp => 0,
            _ => 0,
        };
        self.emit(Event::StatusSet { at: s, status: st });
        true
    }

    fn apply_damage(&mut self, s: Slot, amount: u16, _from_move: bool, eff: f32) -> u16 {
        let Some(m) = self.mon_mut(s) else { return 0 };
        let dealt = amount.min(m.hp);
        m.hp -= dealt;
        let hp = m.hp;
        self.emit(Event::Damage { target: s, amount: dealt, hp, crit: false, eff });
        if hp == 0 {
            self.emit(Event::Faint { at: s });
        }
        dealt
    }
    fn heal(&mut self, s: Slot, amount: u16) {
        let Some(m) = self.mon_mut(s) else { return };
        let before = m.hp;
        m.hp = (m.hp as u32 + amount as u32).min(m.max_hp as u32) as u16;
        let (gain, hp) = (m.hp - before, m.hp);
        if gain > 0 {
            self.emit(Event::Heal { target: s, amount: gain, hp });
        }
    }

    fn resolve_targets(&self, ds: &Dataset, user: Slot, mv: &Move, chosen: Option<Slot>) -> Vec<Slot> {
        match mv.target.as_str() {
            "normal" | "any" | "adjacentFoe" | "randomNormal" => {
                let foes = self.foes(user.side);
                if foes.is_empty() {
                    return vec![];
                }
                let user_mon = self.mon(user);
                let ignores_redirect = user_mon.map(|m| matches!(m.ability.as_str(), "stalwart" | "propellertail")).unwrap_or(false) || mv.id == "snipeshot";
                if let Some(fm) = self.sides[1 - user.side].follow_me {
                    let r = Slot { side: 1 - user.side, slot: fm };
                    if !ignores_redirect && self.mon(r).is_some() {
                        return vec![r];
                    }
                }
                if mv.ty() == Type::Electric || mv.ty() == Type::Water {
                    let ab = if mv.ty() == Type::Electric { "lightningrod" } else { "stormdrain" };
                    if let Some(r) = foes.iter().find(|f| self.mon(**f).map(|m| m.ability == ab).unwrap_or(false)) {
                        if !ignores_redirect {
                            return vec![*r];
                        }
                    }
                }
                match chosen {
                    Some(c) if c.side != user.side && self.mon(c).is_some() => vec![c],
                    _ => vec![foes[0]],
                }
            }
            "allAdjacentFoes" => self.foes(user.side),
            "allAdjacent" => {
                let mut v = self.foes(user.side);
                if let Some(a) = self.ally(user) {
                    v.push(a);
                }
                v
            }
            "adjacentAlly" => self.ally(user).into_iter().collect(),
            "adjacentAllyOrSelf" => vec![chosen.filter(|c| c.side == user.side && self.mon(*c).is_some()).unwrap_or(user)],
            "self" | "allySide" | "allies" | "all" | "foeSide" | "randomNormal2" => {
                let _ = ds;
                vec![user]
            }
            _ => vec![user],
        }
    }

    fn run_move<R: Rng>(&mut self, ds: &Dataset, s: Slot, idx: usize, chosen: Option<Slot>, rng: &mut R) {
        let Some(m) = self.mon(s) else { return };
        let mid = if idx == usize::MAX {
            "struggle".to_string()
        } else {
            match m.moves.get(idx) {
                Some(x) => x.clone(),
                None => return,
            }
        };
        // Status que impedem ação
        if m.flinched {
            self.emit(Event::Fail { at: s, reason: "flinch".into() });
            return;
        }
        match m.status {
            Some(Status::Slp) => {
                let m = self.mon_mut(s).unwrap();
                m.status_turns += 1;
                // Champions: acorda no 2º turno com 1/3, garantidamente no 3º.
                let wake = m.status_turns >= 3 || (m.status_turns == 2 && rng.gen_bool(1.0 / 3.0));
                if wake {
                    m.status = None;
                    m.status_turns = 0;
                } else if mid != "sleeptalk" {
                    self.emit(Event::Fail { at: s, reason: "slp".into() });
                    return;
                }
            }
            Some(Status::Frz) => {
                let defrost = ds.move_(&mid).map(|mv| mv.has_flag("defrost")).unwrap_or(false);
                let m = self.mon_mut(s).unwrap();
                m.status_turns += 1;
                if defrost || m.status_turns >= FRZ_MAX_TURNS || rng.gen_bool(FRZ_THAW_CHANCE) {
                    m.status = None;
                    m.status_turns = 0;
                } else {
                    self.emit(Event::Fail { at: s, reason: "frz".into() });
                    return;
                }
            }
            Some(Status::Par) if rng.gen_bool(PAR_FULL_CHANCE) => {
                self.emit(Event::Fail { at: s, reason: "par".into() });
                return;
            }
            _ => {}
        }
        let struggle;
        let mv: &Move = match ds.move_(&mid) {
            Some(x) => x,
            None if mid == "struggle" => {
                struggle = Move {
                    id: "struggle".into(),
                    name: "Struggle".into(),
                    move_type: "Normal".into(),
                    category: Category::Physical,
                    bp: 50,
                    acc: None,
                    priority: 0,
                    pp: 1,
                    target: "randomNormal".into(),
                    flags: vec!["contact".into()],
                    crit_ratio: 1,
                    will_crit: false,
                    multihit: None,
                    drain: None,
                    recoil: Some([1, 4]),
                    heal: None,
                    status: None,
                    volatile: None,
                    boosts: None,
                    self_boosts: None,
                    secondary: vec![],
                    weather: None,
                    terrain: None,
                    side_condition: None,
                    pseudo_weather: None,
                    ohko: false,
                    force_switch: false,
                    self_switch: false,
                    breaks_protect: false,
                    stalling: false,
                    ignore_immunity: false,
                    override_offensive_stat: None,
                    override_defensive_stat: None,
                    has_custom_bp: false,
                    short_desc: String::new(),
                };
                &struggle
            }
            None => return,
        };
        self.emit(Event::UseMove { at: s, mv: mv.id.clone() });
        {
            let m = self.mon_mut(s).unwrap();
            m.last_move = Some(mv.id.clone());
            if !m.revealed.moves.contains(&mv.id) {
                m.revealed.moves.push(mv.id.clone());
            }
            if m.item.as_deref().map(|i| i.starts_with("choice")).unwrap_or(false) {
                m.choice_lock = Some(mv.id.clone());
            }
        }
        if matches!(mv.id.as_str(), "fakeout" | "firstimpression") && self.mon(s).map(|m| m.turns_active > 0).unwrap_or(true) {
            self.emit(Event::Fail { at: s, reason: "first-turn-only".into() });
            return;
        }
        // Proteções
        if PROTECT_MOVES.contains(&mv.id.as_str()) || matches!(mv.id.as_str(), "wideguard" | "quickguard") {
            let streak = self.mon(s).map(|m| m.protect_streak).unwrap_or(0);
            let ok = streak == 0 || rng.gen_bool(1.0 / 3f64.powi(streak as i32));
            let m = self.mon_mut(s).unwrap();
            if ok {
                m.protect_streak += 1;
                match mv.id.as_str() {
                    "wideguard" => self.sides[s.side].wide_guard = true,
                    "quickguard" => self.sides[s.side].quick_guard = true,
                    _ => m.protected = true,
                }
            } else {
                m.protect_streak = 0;
                self.emit(Event::Fail { at: s, reason: "protect-fail".into() });
            }
            return;
        }
        if let Some(m) = self.mon_mut(s) {
            m.protect_streak = 0;
        }
        match mv.id.as_str() {
            "followme" | "ragepowder" if self.format == Format::Doubles => {
                self.sides[s.side].follow_me = Some(s.slot);
                return;
            }
            "helpinghand" => {
                if let Some(a) = self.ally(s) {
                    self.sides[s.side].helping_hand[a.slot] = true;
                }
                return;
            }
            _ => {}
        }
        let targets = self.resolve_targets(ds, s, mv, chosen);
        if targets.is_empty() {
            self.emit(Event::Fail { at: s, reason: "no-target".into() });
            return;
        }
        let spread = mv.is_spread() && targets.len() > 1;
        let user_side_status =
            mv.category == Category::Status && matches!(mv.target.as_str(), "self" | "allySide" | "allies" | "all" | "foeSide" | "adjacentAllyOrSelf");
        let mut total_dealt: u32 = 0;
        let mut any_hit = false;
        for t in targets.clone() {
            if self.mon(t).is_none() {
                continue;
            }
            let targets_foe = t.side != s.side;
            if targets_foe && !user_side_status {
                let tm = self.mon(t).unwrap();
                let blocked = (tm.protected && mv.has_flag("protect") && !mv.breaks_protect)
                    || (self.sides[t.side].wide_guard && mv.is_spread())
                    || (self.sides[t.side].quick_guard && self.priority_of(ds, s, &Action::Move { idx, target: chosen, mega: false }) > 0);
                if blocked {
                    self.emit(Event::Protected { target: t });
                    continue;
                }
                // Precisão
                if let Some(acc) = mv.acc {
                    let um = self.mon(s).unwrap();
                    let noguard = um.ability == "noguard" || tm.ability == "noguard";
                    let mut p = acc as f64 / 100.0;
                    if um.ability == "compoundeyes" {
                        p *= 1.3;
                    }
                    if um.ability == "hustle" && mv.category == Category::Physical {
                        p *= 0.8;
                    }
                    let stg = (um.boosts.accuracy - tm.boosts.evasion).clamp(-6, 6) as i32;
                    p *= if stg >= 0 { (3 + stg) as f64 / 3.0 } else { 3.0 / (3 - stg) as f64 };
                    if !noguard && !rng.gen_bool(p.min(1.0)) {
                        self.emit(Event::Miss { at: s, target: t });
                        continue;
                    }
                }
            }
            if mv.is_damaging() {
                let dealt = self.hit(ds, s, t, mv, spread, rng);
                if dealt.is_some() {
                    any_hit = true;
                    total_dealt += dealt.unwrap_or(0) as u32;
                }
            } else {
                any_hit |= self.apply_status_move(ds, s, t, mv, rng);
            }
        }
        // Efeitos do usuário após o golpe
        if any_hit {
            if let Some([n, d]) = mv.drain {
                self.heal(s, ((total_dealt * n as u32) / d as u32).max(1) as u16);
            }
            if let Some([n, d]) = mv.recoil {
                let rock = self.mon(s).map(|m| m.ability == "rockhead" || m.ability == "magicguard").unwrap_or(true);
                let amt = if mv.id == "struggle" { self.mon(s).map(|m| m.max_hp / 4).unwrap_or(0) as u32 } else { total_dealt * n as u32 / d as u32 };
                if !rock || mv.id == "struggle" {
                    self.apply_damage(s, amt.max(1) as u16, false, 1.0);
                }
            }
            if mv.is_damaging() && total_dealt > 0 {
                let lo = self
                    .mon(s)
                    .map(|m| m.has_item("lifeorb") && m.ability != "magicguard" && !(m.ability == "sheerforce" && !mv.secondary.is_empty()))
                    .unwrap_or(false);
                if lo {
                    let mh = self.mon(s).unwrap().max_hp;
                    self.apply_damage(s, (mh / 10).max(1), false, 1.0);
                }
            }
            if let Some(b) = &mv.self_boosts {
                for (k, v) in b {
                    self.boost(s, k, *v);
                }
            }
            if mv.self_switch {
                if let Some(b) = self.sides[s.side].bench().first().copied() {
                    if self.mon(s).is_some() {
                        self.do_switch(s, b);
                    }
                }
            }
        }
    }

    /// Aplica um golpe ofensivo a um alvo. Retorna dano causado (None se não afetou).
    fn hit<R: Rng>(&mut self, ds: &Dataset, s: Slot, t: Slot, mv: &Move, spread: bool, rng: &mut R) -> Option<u16> {
        let level = self.level;
        let atk_c = self.mon(s)?.combatant(level);
        let def_m = self.mon(t)?;
        let def_c = def_m.combatant(level);
        let side = &self.sides[t.side];
        let f = FieldCtx {
            weather: self.weather(),
            terrain: self.field.terrain,
            doubles: self.format == Format::Doubles,
            spread,
            reflect: side.reflect > 0,
            light_screen: side.light_screen > 0,
            aurora_veil: side.aurora_veil > 0,
            helping_hand: self.sides[s.side].helping_hand[s.slot],
        };
        let hits_range = mv.multihit.unwrap_or([1, 1]);
        let nhits = if hits_range[0] == hits_range[1] || atk_c.ability == "skilllink" {
            hits_range[1]
        } else {
            let r: f64 = rng.gen();
            if hits_range == [2, 5] {
                if r < 0.35 {
                    2
                } else if r < 0.70 {
                    3
                } else if r < 0.85 {
                    4
                } else {
                    5
                }
            } else {
                rng.gen_range(hits_range[0]..=hits_range[1])
            }
        };
        let crit_stage =
            if mv.will_crit { 4 } else { mv.crit_ratio + (atk_c.ability == "superluck") as u8 + (atk_c.item.as_deref() == Some("scopelens")) as u8 };
        let crit_immune = matches!(def_c.ability.as_str(), "battlearmor" | "shellarmor");
        let mut total = 0u16;
        let mut eff_seen = 1.0;
        for _ in 0..nhits {
            if self.mon(t).is_none() {
                break;
            }
            let crit = !crit_immune && rng.gen_bool(damage::crit_chance(crit_stage));
            let mut cur_def = self.mon(t)?.combatant(level);
            cur_def.boosts = self.mon(t)?.boosts;
            let (rolls, eff) = damage::rolls(ds, &atk_c, &cur_def, mv, &f, crit);
            eff_seen = eff;
            if eff == 0.0 {
                self.emit(Event::Fail { at: t, reason: "immune".into() });
                return None;
            }
            let mut dmg = rolls[rng.gen_range(0..16)] as u16;
            let tm = self.mon(t)?;
            if dmg >= tm.hp && tm.hp == tm.max_hp && nhits == 1 && (tm.ability == "sturdy" || tm.has_item("focussash")) {
                dmg = tm.hp - 1;
                if tm.has_item("focussash") {
                    self.mon_mut(t)?.item = None;
                }
            }
            let dealt = self.apply_damage(t, dmg, true, eff);
            if let Some(Event::Damage { crit: c, .. }) = self.log.last_mut() {
                *c = crit;
            }
            total += dealt;
            // Contato
            if mv.has_flag("contact") && atk_c.ability != "longreach" && !atk_c.item.as_deref().map(|i| i == "protectivepads").unwrap_or(false) {
                let (rh, rough) = (def_c.item.as_deref() == Some("rockyhelmet"), matches!(def_c.ability.as_str(), "roughskin" | "ironbarbs"));
                let max = atk_c.max_hp;
                if rh && self.mon(s).is_some() {
                    self.apply_damage(s, (max / 6).max(1), false, 1.0);
                }
                if rough && self.mon(s).is_some() {
                    self.apply_damage(s, (max / 8).max(1), false, 1.0);
                }
            }
            if self.mon(s).is_none() {
                break;
            }
        }
        let _ = eff_seen;
        // Efeitos secundários (Sheer Force remove; Shield Dust protege)
        let sheer = atk_c.ability == "sheerforce";
        let shield = self.mon(t).map(|m| m.ability == "shielddust" || m.has_item("covertcloak")).unwrap_or(true);
        if !sheer && total > 0 {
            for sec in &mv.secondary {
                let chance = if atk_c.ability == "serenegrace" { (sec.chance as f64 * 2.0).min(100.0) } else { sec.chance as f64 } / 100.0;
                if !rng.gen_bool(chance.min(1.0)) {
                    continue;
                }
                if let Some(sb) = &sec.self_boosts {
                    for (k, v) in sb {
                        self.boost(s, k, *v);
                    }
                }
                if shield || self.mon(t).is_none() {
                    continue;
                }
                if let Some(st) = sec.status.as_deref().and_then(Status::parse) {
                    self.try_status(t, st, Some(s));
                }
                if let Some(b) = &sec.boosts {
                    for (k, v) in b {
                        self.boost(t, k, *v);
                    }
                }
                if sec.volatile.as_deref() == Some("flinch") {
                    if let Some(m) = self.mon_mut(t) {
                        if m.ability != "innerfocus" {
                            m.flinched = true;
                        }
                    }
                }
            }
        }
        // Fake Out sempre causa flinch (secundário 100% no dataset)
        if let Some(b) = &mv.boosts {
            if mv.is_damaging() {
                for (k, v) in b {
                    self.boost(t, k, *v);
                }
            }
        }
        Some(total)
    }

    fn apply_status_move<R: Rng>(&mut self, ds: &Dataset, s: Slot, t: Slot, mv: &Move, _rng: &mut R) -> bool {
        let mut did = false;
        if let Some(w) = mv.weather.as_deref().and_then(Weather::parse) {
            self.set_weather(w, s);
            did = true;
        }
        if let Some(tt) = mv.terrain.as_deref().and_then(Terrain::parse) {
            self.set_terrain(tt, s);
            did = true;
        }
        if mv.pseudo_weather.as_deref() == Some("trickroom") {
            self.field.trick_room = if self.field.trick_room > 0 { 0 } else { 5 };
            self.emit(Event::TrickRoom(self.field.trick_room > 0));
            did = true;
        }
        if let Some(sc) = mv.side_condition.as_deref() {
            let (side_idx, cond) = match sc {
                "tailwind" | "reflect" | "lightscreen" | "auroraveil" => (s.side, sc),
                _ => (1 - s.side, sc),
            };
            let snow = self.weather() == Some(Weather::Snow);
            let ext = self.mon(s).map(|m| m.has_item("lightclay")).unwrap_or(false);
            let sd = &mut self.sides[side_idx];
            let screen_turns = if ext { 8 } else { 5 };
            let ok = match cond {
                "tailwind" => {
                    if sd.tailwind == 0 {
                        sd.tailwind = 4;
                        true
                    } else {
                        false
                    }
                }
                "reflect" => {
                    if sd.reflect == 0 {
                        sd.reflect = screen_turns;
                        true
                    } else {
                        false
                    }
                }
                "lightscreen" => {
                    if sd.light_screen == 0 {
                        sd.light_screen = screen_turns;
                        true
                    } else {
                        false
                    }
                }
                "auroraveil" => {
                    if snow && sd.aurora_veil == 0 {
                        sd.aurora_veil = screen_turns;
                        true
                    } else {
                        false
                    }
                }
                "stealthrock" => {
                    let ok = !sd.stealth_rock;
                    sd.stealth_rock = true;
                    ok
                }
                "spikes" => {
                    if sd.spikes < 3 {
                        sd.spikes += 1;
                        true
                    } else {
                        false
                    }
                }
                "toxicspikes" => {
                    if sd.toxic_spikes < 2 {
                        sd.toxic_spikes += 1;
                        true
                    } else {
                        false
                    }
                }
                "stickyweb" => {
                    let ok = !sd.sticky_web;
                    sd.sticky_web = true;
                    ok
                }
                _ => false,
            };
            if ok {
                self.emit(Event::SideCondition { side: side_idx, cond: cond.into() });
            }
            did |= ok;
        }
        if mv.id == "defog" || mv.id == "rapidspin" || mv.id == "mortalspin" {
            let sd = &mut self.sides[s.side];
            sd.stealth_rock = false;
            sd.spikes = 0;
            sd.toxic_spikes = 0;
            sd.sticky_web = false;
            did = true;
        }
        if let Some(st) = mv.status.as_deref().and_then(Status::parse) {
            // Imunidade de tipo para golpes de status de tipo (ex.: Thunder Wave em Ground)
            let immune = self
                .mon(t)
                .map(|tm| {
                    mv.ty() == Type::Electric && st == Status::Par && tm.types.contains(&Type::Ground)
                        || (mv.has_flag("powder") && (tm.types.contains(&Type::Grass) || tm.ability == "overcoat" || tm.has_item("safetygoggles")))
                })
                .unwrap_or(true);
            let pranked = self.mon(s).map(|m| m.ability == "prankster").unwrap_or(false)
                && t.side != s.side
                && self.mon(t).map(|m| m.types.contains(&Type::Dark)).unwrap_or(false);
            if !immune && !pranked {
                did |= self.try_status(t, st, Some(s));
            }
        }
        if let Some(b) = &mv.boosts {
            let pranked = self.mon(s).map(|m| m.ability == "prankster").unwrap_or(false)
                && t.side != s.side
                && self.mon(t).map(|m| m.types.contains(&Type::Dark)).unwrap_or(false);
            if !pranked {
                for (k, v) in b {
                    self.boost(t, k, *v);
                }
                did = true;
            }
        }
        if let Some([n, d]) = mv.heal {
            let mh = self.mon(t).map(|m| m.max_hp).unwrap_or(0) as u32;
            self.heal(t, (mh * n as u32 / d as u32) as u16);
            did = true;
        }
        if mv.force_switch && t.side != s.side {
            if let Some(b) = self.sides[t.side].bench().first().copied() {
                self.do_switch(t, b);
                did = true;
            }
        }
        let _ = ds;
        did
    }

    fn end_of_turn(&mut self, _ds: &Dataset) {
        let w = self.weather();
        for s in self.active_slots() {
            let Some(m) = self.mon(s) else { continue };
            let (mh, ab, types, grounded) = (m.max_hp, m.ability.clone(), m.types.clone(), m.grounded());
            let magic = ab == "magicguard";
            if w == Some(Weather::Sand)
                && !magic
                && !types.iter().any(|t| matches!(t, Type::Rock | Type::Ground | Type::Steel))
                && !matches!(ab.as_str(), "sandveil" | "sandrush" | "sandforce" | "overcoat")
                && !self.mon(s).unwrap().has_item("safetygoggles")
            {
                self.apply_damage(s, (mh / 16).max(1), false, 1.0);
            }
            if self.mon(s).is_none() {
                continue;
            }
            if self.field.terrain == Some(Terrain::Grassy) && grounded {
                self.heal(s, (mh / 16).max(1));
            }
            let m = self.mon(s).unwrap();
            if m.has_item("leftovers") {
                self.heal(s, (mh / 16).max(1));
            } else if m.has_item("blacksludge") {
                if types.contains(&Type::Poison) {
                    self.heal(s, (mh / 16).max(1));
                } else if !magic {
                    self.apply_damage(s, (mh / 8).max(1), false, 1.0);
                }
            }
            let Some(m) = self.mon(s) else { continue };
            if magic {
                continue;
            }
            match m.status {
                Some(Status::Brn) => {
                    self.apply_damage(s, (mh / 16).max(1), false, 1.0);
                }
                Some(Status::Psn) if ab != "poisonheal" => {
                    self.apply_damage(s, (mh / 8).max(1), false, 1.0);
                }
                Some(Status::Tox) if ab != "poisonheal" => {
                    let mm = self.mon_mut(s).unwrap();
                    mm.status_turns = (mm.status_turns + 1).min(15);
                    let n = mm.status_turns as u16;
                    self.apply_damage(s, (mh * n / 16).max(1), false, 1.0);
                }
                Some(Status::Psn) | Some(Status::Tox) => {
                    self.heal(s, (mh / 8).max(1));
                }
                _ => {}
            }
        }
        // Contadores
        let f = &mut self.field;
        if f.weather.is_some() {
            f.weather_turns = f.weather_turns.saturating_sub(1);
            if f.weather_turns == 0 {
                f.weather = None;
                self.log_push_if(Event::WeatherSet(None));
            }
        }
        let f = &mut self.field;
        if f.terrain.is_some() {
            f.terrain_turns = f.terrain_turns.saturating_sub(1);
            if f.terrain_turns == 0 {
                f.terrain = None;
                self.log_push_if(Event::TerrainSet(None));
            }
        }
        if self.field.trick_room > 0 {
            self.field.trick_room -= 1;
            if self.field.trick_room == 0 {
                self.log_push_if(Event::TrickRoom(false));
            }
        }
        for sd in self.sides.iter_mut() {
            sd.tailwind = sd.tailwind.saturating_sub(1);
            sd.reflect = sd.reflect.saturating_sub(1);
            sd.light_screen = sd.light_screen.saturating_sub(1);
            sd.aurora_veil = sd.aurora_veil.saturating_sub(1);
            sd.follow_me = None;
            sd.wide_guard = false;
            sd.quick_guard = false;
            sd.helping_hand = [false; 2];
            for slot in 0..sd.active.len() {
                if let Some(i) = sd.active[slot] {
                    let m = &mut sd.team[i];
                    if !m.protected && m.last_move.as_deref().map(|x| !PROTECT_MOVES.contains(&x) && x != "wideguard" && x != "quickguard").unwrap_or(true) {
                        m.protect_streak = 0;
                    }
                    m.protected = false;
                    m.flinched = false;
                    m.turns_active = m.turns_active.saturating_add(1);
                }
            }
        }
    }
    fn log_push_if(&mut self, e: Event) {
        self.emit(e);
    }

    /// Substitui Pokémon derrotados pelo primeiro reserva disponível (simulação). A UI pode chamar `replace`.
    pub fn auto_replace(&mut self) {
        for side in 0..2 {
            for slot in 0..self.sides[side].active.len() {
                let fainted = self.sides[side].active[slot].map(|i| self.sides[side].team[i].fainted()).unwrap_or(true);
                if fainted {
                    if let Some(b) = self.sides[side].bench().first().copied() {
                        self.sides[side].active[slot] = Some(b);
                        self.on_switch_in(Slot { side, slot });
                    } else {
                        self.sides[side].active[slot] = None;
                    }
                }
            }
        }
    }
    pub fn replace(&mut self, s: Slot, to: usize) {
        self.do_switch(s, to);
    }

    pub fn check_winner(&mut self) {
        let a = self.sides[0].alive();
        let b = self.sides[1].alive();
        let w = match (a, b) {
            (0, 0) => Some(None),
            (0, _) => Some(Some(1)),
            (_, 0) => Some(Some(0)),
            _ => None,
        };
        if let Some(w) = w {
            self.winner = Some(w);
            self.emit(Event::Win(w));
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::data::fixtures::dataset;
    use rand::{rngs::SmallRng, SeedableRng};

    pub fn set(species: &str, ability: &str, item: Option<&str>, nature: &str, sp: Stats, moves: &[&str]) -> PokemonSet {
        PokemonSet {
            species: species.into(),
            ability: ability.into(),
            item: item.map(|s| s.into()),
            nature: nature.into(),
            sp,
            moves: moves.iter().map(|s| s.to_string()).collect(),
        }
    }
    fn atk32() -> Stats {
        Stats { atk: 32, spe: 32, hp: 2, ..Default::default() }
    }

    #[test]
    fn singles_turn_and_ko() {
        let ds = dataset();
        let rs = Ruleset::builtin_singles();
        let a = [set("garchomp", "roughskin", None, "jolly", atk32(), &["earthquake", "dragonclaw", "protect", "swordsdance"])];
        let b = [set("incineroar", "blaze", None, "serious", Stats::default(), &["flareblitz", "knockoff", "fakeout", "uturn"])];
        let mut st = BattleState::new(ds, &rs, [&a, &b]).unwrap();
        st.log_enabled = true;
        let mut rng = SmallRng::seed_from_u64(7);
        let s0 = Slot { side: 0, slot: 0 };
        let s1 = Slot { side: 1, slot: 0 };
        st.step(ds, &[(s0, Action::Move { idx: 0, target: Some(s1), mega: false }), (s1, Action::Move { idx: 0, target: Some(s0), mega: false })], &mut rng);
        assert_eq!(st.winner, Some(Some(0)), "EQ garante OHKO em Incineroar 0 SP: {:?}", st.log);
    }

    #[test]
    fn protect_blocks_and_streak() {
        let ds = dataset();
        let rs = Ruleset::builtin_singles();
        let a = [set("garchomp", "roughskin", None, "jolly", atk32(), &["earthquake"])];
        let b = [set("incineroar", "blaze", None, "serious", Stats::default(), &["protect", "knockoff"])];
        let mut st = BattleState::new(ds, &rs, [&a, &b]).unwrap();
        let mut rng = SmallRng::seed_from_u64(1);
        let (s0, s1) = (Slot { side: 0, slot: 0 }, Slot { side: 1, slot: 0 });
        st.step(ds, &[(s0, Action::Move { idx: 0, target: Some(s1), mega: false }), (s1, Action::Move { idx: 0, target: None, mega: false })], &mut rng);
        assert_eq!(st.mon(s1).unwrap().hp, st.mon(s1).unwrap().max_hp);
        assert_eq!(st.mon(s1).unwrap().protect_streak, 1);
    }

    #[test]
    fn doubles_spread_fakeout_tailwind_trickroom() {
        let ds = dataset();
        let rs = Ruleset::builtin_doubles();
        let a = [
            set("incineroar", "intimidate", None, "careful", Stats::default(), &["fakeout", "knockoff"]),
            set("whimsicott", "prankster", None, "timid", Stats::default(), &["tailwind", "moonblast"]),
            set("garchomp", "roughskin", None, "jolly", atk32(), &["earthquake"]),
        ];
        let b = [
            set("garchomp", "roughskin", None, "jolly", atk32(), &["earthquake", "rockslide"]),
            set("hatterene", "magicbounce", None, "quiet", Stats::default(), &["trickroom", "dazzlinggleam"]),
            set("corviknight", "pressure", None, "serious", Stats::default(), &["bravebird"]),
        ];
        let mut st = BattleState::new(ds, &rs, [&a, &b]).unwrap();
        st.log_enabled = true;
        // Intimidate na entrada
        assert_eq!(st.mon(Slot { side: 1, slot: 0 }).unwrap().boosts.atk, -1);
        let mut rng = SmallRng::seed_from_u64(3);
        let (a0, a1, b0, b1) = (Slot { side: 0, slot: 0 }, Slot { side: 0, slot: 1 }, Slot { side: 1, slot: 0 }, Slot { side: 1, slot: 1 });
        st.step(
            ds,
            &[
                (a0, Action::Move { idx: 0, target: Some(b1), mega: false }),
                (a1, Action::Move { idx: 0, target: None, mega: false }),
                (b0, Action::Move { idx: 1, target: None, mega: false }),
                (b1, Action::Move { idx: 0, target: None, mega: false }),
            ],
            &mut rng,
        );
        assert!(st.sides[0].tailwind > 0, "Tailwind ativo");
        assert_eq!(st.field.trick_room, 0, "Hatterene recuou com Fake Out");
        assert!(st.log.iter().any(|e| matches!(e, Event::Fail { reason, .. } if reason == "flinch")));
        // Fake Out falha no turno seguinte
        let la = st.legal_actions(ds, a0);
        assert!(!la.iter().any(|x| matches!(x, Action::Move { idx: 0, .. })));
    }

    #[test]
    fn mega_evolution_once_per_battle() {
        let ds = dataset();
        let rs = Ruleset::builtin_singles();
        let a = [
            set("charizard", "blaze", Some("charizarditey"), "timid", Stats::default(), &["flamethrower"]),
            set("venusaur", "chlorophyll", Some("venusaurite"), "modest", Stats::default(), &["gigadrain"]),
        ];
        let b = [set("snorlax", "thickfat", None, "careful", Stats { hp: 32, spd: 32, ..Default::default() }, &["curse"])];
        let mut st = BattleState::new(ds, &rs, [&a, &b]).unwrap();
        let mut rng = SmallRng::seed_from_u64(9);
        let (s0, s1) = (Slot { side: 0, slot: 0 }, Slot { side: 1, slot: 0 });
        assert!(st.legal_actions(ds, s0).iter().any(|x| matches!(x, Action::Move { mega: true, .. })));
        st.step(ds, &[(s0, Action::Move { idx: 0, target: Some(s1), mega: true }), (s1, Action::Move { idx: 0, target: None, mega: false })], &mut rng);
        assert_eq!(st.mon(s0).unwrap().species, "charizardmegay");
        assert_eq!(st.field.weather, Some(Weather::Sun));
        st.step(ds, &[(s0, Action::Switch { to: 1 }), (s1, Action::Move { idx: 0, target: None, mega: false })], &mut rng);
        assert!(!st.legal_actions(ds, s0).iter().any(|x| matches!(x, Action::Move { mega: true, .. })), "uma Mega por batalha");
    }

    #[test]
    fn status_immunities_and_residual() {
        let ds = dataset();
        let rs = Ruleset::builtin_singles();
        let a = [set("whimsicott", "infiltrator", None, "timid", Stats::default(), &["thunderwave", "willowisp"])];
        let b = [set("garchomp", "roughskin", Some("leftovers"), "jolly", Stats::default(), &["swordsdance"])];
        let mut st = BattleState::new(ds, &rs, [&a, &b]).unwrap();
        let mut rng = SmallRng::seed_from_u64(2);
        let (s0, s1) = (Slot { side: 0, slot: 0 }, Slot { side: 1, slot: 0 });
        st.step(ds, &[(s0, Action::Move { idx: 0, target: Some(s1), mega: false }), (s1, Action::Move { idx: 0, target: None, mega: false })], &mut rng);
        assert_eq!(st.mon(s1).unwrap().status, None, "Ground imune a Thunder Wave");
        assert_eq!(st.mon(s1).unwrap().boosts.atk, 2);
        for _ in 0..10 {
            st.step(ds, &[(s0, Action::Move { idx: 1, target: Some(s1), mega: false }), (s1, Action::Move { idx: 0, target: None, mega: false })], &mut rng);
            if st.mon(s1).unwrap().status == Some(Status::Brn) {
                break;
            }
        }
        assert_eq!(st.mon(s1).unwrap().status, Some(Status::Brn));
    }
}
