//! Session Engine: partidas isoladas, snapshot imutável do time, cancelamento e rejeição de resultados obsoletos.
//! Desenvolvido por Marcelo de Oliveira Lima

use crate::battle::PokemonSet;
use crate::data::{sha256_hex, Ruleset};
use crate::model::*;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Identificador único (tempo + contador + entropia do sistema).
pub fn new_id(prefix: &str) -> String {
    let c = COUNTER.fetch_add(1, Ordering::Relaxed);
    let r: u64 = {
        use rand::RngCore;
        rand::rngs::OsRng.next_u64()
    };
    format!("{prefix}-{:x}-{:x}-{:08x}", now_ms(), c, r as u32)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TeamSnapshot {
    pub team_id: Option<String>,
    pub team_version: u32,
    pub name: String,
    pub sets: Vec<PokemonSet>,
    pub sha256: String,
}

impl TeamSnapshot {
    pub fn new(team_id: Option<String>, team_version: u32, name: &str, sets: Vec<PokemonSet>) -> TeamSnapshot {
        let sha = sha256_hex(serde_json::to_string(&sets).unwrap_or_default().as_bytes());
        TeamSnapshot { team_id, team_version, name: name.into(), sets, sha256: sha }
    }
    pub fn verify(&self) -> bool {
        sha256_hex(serde_json::to_string(&self.sets).unwrap_or_default().as_bytes()) == self.sha256
    }
}

/// Informação observada de um Pokémon adversário (nunca inventada).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct OpponentMon {
    pub species: String,
    #[serde(default)]
    pub revealed_moves: Vec<String>,
    pub item: Option<String>,
    pub ability: Option<String>,
    #[serde(default = "full")]
    pub hp_pct: f32,
    pub status: Option<Status>,
    #[serde(default)]
    pub boosts: Boosts,
    #[serde(default)]
    pub mega: bool,
    #[serde(default)]
    pub active_slot: Option<usize>,
}
fn full() -> f32 {
    100.0
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct ObservedField {
    pub weather: Option<Weather>,
    pub terrain: Option<Terrain>,
    #[serde(default)]
    pub trick_room: bool,
    #[serde(default)]
    pub my_tailwind: bool,
    #[serde(default)]
    pub opp_tailwind: bool,
    #[serde(default)]
    pub my_reflect: bool,
    #[serde(default)]
    pub my_light_screen: bool,
    #[serde(default)]
    pub opp_reflect: bool,
    #[serde(default)]
    pub opp_light_screen: bool,
}

/// Estado do próprio lado (HP/status atuais; o set vem do snapshot).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MyMonState {
    pub index: usize,
    pub hp_pct: f32,
    pub status: Option<Status>,
    #[serde(default)]
    pub boosts: Boosts,
    pub active_slot: Option<usize>,
    #[serde(default)]
    pub mega: bool,
    /// Levado para a partida (seleção da team preview).
    #[serde(default = "yes")]
    pub brought: bool,
}
fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TurnRecord {
    pub turn: u32,
    pub at_ms: u64,
    pub my_actions: Vec<String>,
    pub opp_actions: Vec<String>,
    pub notes: Vec<String>,
    /// Escolhas estruturadas (permitem comparar com alternativas na revisão).
    #[serde(default)]
    pub my_choices: Vec<ChoiceSpec>,
}

/// Ação escolhida pelo jogador em um slot ativo.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct ChoiceSpec {
    pub slot: usize,
    /// "move" | "switch"
    pub kind: String,
    #[serde(default)]
    pub move_id: Option<String>,
    /// Alvo: lado (0 = próprio, 1 = adversário) e slot.
    #[serde(default)]
    pub target: Option<(usize, usize)>,
    #[serde(default)]
    pub switch_species: Option<String>,
    #[serde(default)]
    pub mega: bool,
}

/// Observações no momento da decisão (antes do turno). Nunca inclui informação revelada depois.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TurnSnapshot {
    pub turn: u32,
    pub mine: Vec<MyMonState>,
    pub opponent: Vec<OpponentMon>,
    pub opponent_preview: Vec<String>,
    pub field: ObservedField,
    pub record: TurnRecord,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RecommendationRecord {
    pub turn: u32,
    pub at_ms: u64,
    pub best: String,
    pub alternatives: Vec<String>,
    pub followed: Option<bool>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum SessionStatus {
    Active,
    Finished,
    Archived,
    Recovered,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Session {
    pub id: String,
    pub created_ms: u64,
    pub format: Format,
    pub ruleset: Ruleset,
    pub dataset_id: String,
    pub dataset_sha256: String,
    pub team: TeamSnapshot,
    pub status: SessionStatus,
    pub turn: u32,
    pub mine: Vec<MyMonState>,
    pub opponent_preview: Vec<String>,
    pub opponent: Vec<OpponentMon>,
    pub field: ObservedField,
    pub history: Vec<TurnRecord>,
    pub recommendations: Vec<RecommendationRecord>,
    pub result: Option<String>,
    #[serde(default)]
    pub snapshots: Vec<TurnSnapshot>,
}

#[derive(Debug, PartialEq)]
pub enum SessionError {
    NoSession,
    Stale { expected_epoch: u64, got_epoch: u64 },
    Cancelled,
    Invalid(String),
}

impl std::fmt::Display for SessionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

/// Bilhete entregue a tarefas assíncronas; só pode aplicar resultados na sessão/época de origem.
#[derive(Debug, Clone)]
pub struct Ticket {
    pub session_id: String,
    pub epoch: u64,
    pub cancel: Arc<AtomicBool>,
}

impl Ticket {
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

struct Inner {
    current: Option<Session>,
    epoch: u64,
    cancel: Arc<AtomicBool>,
    archived: Vec<Session>,
}

pub struct SessionManager {
    inner: Mutex<Inner>,
    max_archived_in_memory: usize,
}

impl Default for SessionManager {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionManager {
    pub fn new() -> Self {
        SessionManager {
            inner: Mutex::new(Inner { current: None, epoch: 0, cancel: Arc::new(AtomicBool::new(false)), archived: Vec::new() }),
            max_archived_in_memory: 8,
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Inicia nova partida: arquiva a anterior, cancela tarefas, descarta caches e cria novo identificador.
    pub fn start(&self, ruleset: Ruleset, dataset_id: &str, dataset_sha: &str, team: TeamSnapshot) -> Result<(Session, Ticket), SessionError> {
        if team.sets.is_empty() {
            return Err(SessionError::Invalid("time vazio".into()));
        }
        if !team.verify() {
            return Err(SessionError::Invalid("snapshot do time corrompido".into()));
        }
        let mut g = self.lock();
        g.cancel.store(true, Ordering::SeqCst);
        if let Some(mut old) = g.current.take() {
            if old.status == SessionStatus::Active {
                old.status = SessionStatus::Archived;
            }
            g.archived.push(old);
            let excess = g.archived.len().saturating_sub(self.max_archived_in_memory);
            g.archived.drain(..excess);
        }
        g.epoch += 1;
        g.cancel = Arc::new(AtomicBool::new(false));
        let n = ruleset.format.active_slots();
        let mine = (0..team.sets.len())
            .map(|i| MyMonState {
                index: i,
                hp_pct: 100.0,
                status: None,
                boosts: Boosts::default(),
                active_slot: if i < n { Some(i) } else { None },
                mega: false,
                brought: i < ruleset.pick.max(n),
            })
            .collect();
        let s = Session {
            id: new_id("ses"),
            created_ms: now_ms(),
            format: ruleset.format,
            ruleset,
            dataset_id: dataset_id.into(),
            dataset_sha256: dataset_sha.into(),
            team,
            status: SessionStatus::Active,
            turn: 0,
            mine,
            opponent_preview: vec![],
            opponent: vec![],
            field: ObservedField::default(),
            history: vec![],
            recommendations: vec![],
            result: None,
            snapshots: vec![],
        };
        g.current = Some(s.clone());
        let t = Ticket { session_id: s.id.clone(), epoch: g.epoch, cancel: g.cancel.clone() };
        Ok((s, t))
    }

    /// Restaura sessão persistida após encerramento inesperado.
    pub fn recover(&self, mut s: Session) -> Ticket {
        let mut g = self.lock();
        g.cancel.store(true, Ordering::SeqCst);
        if let Some(old) = g.current.take() {
            g.archived.push(old);
        }
        g.epoch += 1;
        g.cancel = Arc::new(AtomicBool::new(false));
        s.status = SessionStatus::Recovered;
        let t = Ticket { session_id: s.id.clone(), epoch: g.epoch, cancel: g.cancel.clone() };
        g.current = Some(s);
        t
    }

    pub fn current(&self) -> Option<Session> {
        self.lock().current.clone()
    }
    pub fn epoch(&self) -> u64 {
        self.lock().epoch
    }

    pub fn ticket(&self) -> Result<Ticket, SessionError> {
        let g = self.lock();
        let s = g.current.as_ref().ok_or(SessionError::NoSession)?;
        Ok(Ticket { session_id: s.id.clone(), epoch: g.epoch, cancel: g.cancel.clone() })
    }

    /// Cancela análises em andamento sem encerrar a sessão (novas análises usam novo token).
    pub fn cancel_running(&self) {
        let mut g = self.lock();
        g.cancel.store(true, Ordering::SeqCst);
        g.cancel = Arc::new(AtomicBool::new(false));
    }

    /// Altera a sessão atual (entrada do usuário/visão computacional).
    pub fn update<F: FnOnce(&mut Session) -> Result<(), String>>(&self, f: F) -> Result<Session, SessionError> {
        let mut g = self.lock();
        let s = g.current.as_mut().ok_or(SessionError::NoSession)?;
        if s.status == SessionStatus::Finished {
            return Err(SessionError::Invalid("sessão encerrada".into()));
        }
        f(s).map_err(SessionError::Invalid)?;
        Ok(s.clone())
    }

    /// Aplica um resultado assíncrono apenas se o bilhete ainda for válido.
    pub fn apply<F: FnOnce(&mut Session)>(&self, t: &Ticket, f: F) -> Result<(), SessionError> {
        let mut g = self.lock();
        if t.cancelled() {
            return Err(SessionError::Cancelled);
        }
        let epoch = g.epoch;
        let s = g.current.as_mut().ok_or(SessionError::NoSession)?;
        if s.id != t.session_id || epoch != t.epoch {
            return Err(SessionError::Stale { expected_epoch: epoch, got_epoch: t.epoch });
        }
        f(s);
        Ok(())
    }

    pub fn finish(&self, result: &str) -> Result<Session, SessionError> {
        let mut g = self.lock();
        g.cancel.store(true, Ordering::SeqCst);
        let s = g.current.as_mut().ok_or(SessionError::NoSession)?;
        s.status = SessionStatus::Finished;
        s.result = Some(result.into());
        Ok(s.clone())
    }

    pub fn archived(&self) -> Vec<Session> {
        self.lock().archived.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::battle::tests::set;

    fn team(name: &str) -> TeamSnapshot {
        TeamSnapshot::new(Some(name.into()), 1, name, vec![set("garchomp", "roughskin", None, "jolly", Stats::default(), &["earthquake"])])
    }

    #[test]
    fn new_session_isolates_and_rejects_stale() {
        let m = SessionManager::new();
        let (s1, t1) = m.start(Ruleset::builtin_singles(), "ds", "sha", team("a")).unwrap();
        m.update(|s| {
            s.opponent.push(OpponentMon { species: "incineroar".into(), ..Default::default() });
            Ok(())
        })
        .unwrap();
        let (s2, t2) = m.start(Ruleset::builtin_doubles(), "ds", "sha", team("b")).unwrap();
        assert_ne!(s1.id, s2.id);
        assert!(t1.cancelled(), "tarefas da sessão anterior canceladas");
        assert!(m.current().unwrap().opponent.is_empty(), "adversário anterior não vaza");
        assert_eq!(m.current().unwrap().format, Format::Doubles);
        assert!(m.apply(&t1, |s| s.turn = 99).is_err());
        assert!(m.apply(&t2, |s| s.turn = 1).is_ok());
        assert_eq!(m.archived()[0].status, SessionStatus::Archived);
    }

    #[test]
    fn snapshot_immutable_and_verified() {
        let mut t = team("a");
        let m = SessionManager::new();
        let (s, _) = m.start(Ruleset::builtin_singles(), "ds", "sha", t.clone()).unwrap();
        t.sets[0].moves.push("protect".into()); // edição posterior do time
        assert_eq!(m.current().unwrap().team, s.team);
        assert!(!t.verify(), "snapshot adulterado detectado");
        assert!(m.start(Ruleset::builtin_singles(), "ds", "sha", t).is_err());
    }

    #[test]
    fn concurrent_late_results_rejected() {
        let m = Arc::new(SessionManager::new());
        let (_, t1) = m.start(Ruleset::builtin_singles(), "ds", "sha", team("a")).unwrap();
        let mut handles = vec![];
        for i in 0..8 {
            let m2 = m.clone();
            let t = t1.clone();
            handles.push(std::thread::spawn(move || {
                if i == 4 {
                    m2.start(Ruleset::builtin_singles(), "ds", "sha", team("b")).unwrap();
                }
                let _ = m2.apply(&t, |s| s.turn += 1);
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        let cur = m.current().unwrap();
        assert_eq!(cur.team.name, "b");
        assert_eq!(cur.turn, 0, "nenhum resultado antigo aplicado na nova sessão");
        m.cancel_running();
        let t3 = m.ticket().unwrap();
        assert!(!t3.cancelled());
    }

    #[test]
    fn recovery_after_crash() {
        let m = SessionManager::new();
        let (s, _) = m.start(Ruleset::builtin_singles(), "ds", "sha", team("a")).unwrap();
        let json = serde_json::to_string(&s).unwrap();
        let m2 = SessionManager::new(); // reinício do processo
        let restored: Session = serde_json::from_str(&json).unwrap();
        let t = m2.recover(restored);
        assert_eq!(m2.current().unwrap().status, SessionStatus::Recovered);
        assert!(m2.apply(&t, |s| s.turn = 3).is_ok());
    }
}
