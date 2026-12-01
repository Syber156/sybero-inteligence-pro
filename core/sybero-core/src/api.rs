//! API unificada JSON (requisição/resposta) consumida por FFI (Desktop) e JNI (Android).
//! Formato: {"method": "...", "params": {...}} -> {"ok": true, "result": ...} | {"ok": false, "error": "..."}
//! Desenvolvido por Marcelo de Oliveira Lima

use crate::ai::{self, Budget, Profile, Recommendation, SearchInput};
use crate::battle::PokemonSet;
use crate::belief;
use crate::damage::{self, Combatant, FieldCtx};
use crate::data::{calc_stats, to_id, Dataset, Ruleset};
use crate::db::{Db, HistoryEntry, InventoryFilter, InventoryMon, Resource};
use crate::meta::{MetaDataset, MetaStore};
use crate::model::*;
use crate::session::{new_id, now_ms, RecommendationRecord, Session, SessionManager, TeamSnapshot, TurnRecord};
use crate::speed::{self, SpeedCtx};
use crate::team::{self, BuildRequest, Locks};
use rand::{rngs::SmallRng, Rng, SeedableRng};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, RwLock};

#[path = "api_vision.rs"]
mod vision_api;

pub const EMBEDDED_DATASET: &[u8] = include_bytes!("../../../data/champions/dataset.json");

pub type ProgressFn = Box<dyn Fn(&str) + Send + Sync>;

pub struct Engine {
    ds: RwLock<Arc<Dataset>>,
    db: Mutex<Db>,
    sessions: SessionManager,
    meta: RwLock<MetaStore>,
    progress: Mutex<Option<String>>,
    progress_cb: RwLock<Option<ProgressFn>>,
    profile: RwLock<Profile>,
    last_frame: Mutex<Option<crate::vision::Frame>>,
    vision_lib: Mutex<Option<crate::vision::TemplateLibrary>>,
    vision_seq: Mutex<Option<crate::vision::SequenceAnalyzer>>,
}

#[derive(Deserialize)]
struct Req {
    method: String,
    #[serde(default)]
    params: Value,
}

fn p<T: for<'de> Deserialize<'de>>(v: &Value) -> Result<T, String> {
    serde_json::from_value(v.clone()).map_err(|e| format!("parâmetros inválidos: {e}"))
}
fn s(v: &Value, k: &str) -> Result<String, String> {
    v.get(k).and_then(|x| x.as_str()).map(|x| x.to_string()).ok_or(format!("parâmetro ausente: {k}"))
}
fn fmt_of(v: &Value) -> Format {
    if v.get("format").and_then(|x| x.as_str()) == Some("doubles") {
        Format::Doubles
    } else {
        Format::Singles
    }
}

#[derive(Deserialize)]
struct CombatSpec {
    set: PokemonSet,
    #[serde(default = "hundred")]
    hp_pct: f32,
    #[serde(default)]
    boosts: Boosts,
    #[serde(default)]
    status: Option<Status>,
}
fn hundred() -> f32 {
    100.0
}

impl Engine {
    /// `db_path`: arquivo SQLite (ou ":memory:"). Usa o dataset embutido; pode ser substituído via `data.load`.
    pub fn new(db_path: &str) -> Result<Engine, String> {
        let ds = Dataset::from_bytes(EMBEDDED_DATASET, None).map_err(|e| e.to_string())?;
        let db = Db::open(db_path).map_err(|e| e.to_string())?;
        let mut store = MetaStore::default();
        if let Ok(mut st) = db_meta_all(&db) {
            for m in st.drain(..) {
                store.insert(m);
            }
        }
        let profile = match db.setting_get("profile").ok().flatten().as_deref() {
            Some("performance") => Profile::Performance,
            Some("balanced") => Profile::Balanced,
            _ => Profile::UltraLite,
        };
        let e = Engine {
            ds: RwLock::new(Arc::new(ds)),
            db: Mutex::new(db),
            sessions: SessionManager::new(),
            meta: RwLock::new(store),
            progress: Mutex::new(None),
            progress_cb: RwLock::new(None),
            last_frame: Mutex::new(None),
            vision_lib: Mutex::new(None),
            vision_seq: Mutex::new(None),
            profile: RwLock::new(profile),
        };
        // Recuperação de sessão após encerramento inesperado
        if let Ok(Some(s)) = e.db().session_recoverable() {
            e.sessions.recover(s);
        }
        Ok(e)
    }
    fn db(&self) -> std::sync::MutexGuard<'_, Db> {
        self.db.lock().unwrap_or_else(|p| p.into_inner())
    }
    fn dataset(&self) -> Arc<Dataset> {
        self.ds.read().unwrap_or_else(|p| p.into_inner()).clone()
    }
    pub fn set_progress_callback(&self, cb: Option<ProgressFn>) {
        *self.progress_cb.write().unwrap_or_else(|p| p.into_inner()) = cb;
    }

    pub fn handle(&self, request: &str) -> String {
        let out = match serde_json::from_str::<Req>(request) {
            Err(e) => Err(format!("requisição inválida: {e}")),
            Ok(r) => std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.dispatch(&r.method, &r.params)))
                .unwrap_or_else(|_| Err("falha interna no motor".into())),
        };
        match out {
            Ok(v) => json!({"ok": true, "result": v}).to_string(),
            Err(e) => json!({"ok": false, "error": e}).to_string(),
        }
    }

    fn persist_session(&self, s: &Session) {
        let _ = self.db().session_save(s);
    }

    fn dispatch(&self, m: &str, v: &Value) -> Result<Value, String> {
        let ds = self.dataset();
        let e = |x: crate::db::DbError| x.to_string();
        Ok(match m {
            "app.info" => {
                json!({ "brand": serde_json::from_str::<Value>(crate::brand::BRAND_JSON).unwrap_or(Value::Null), "engine_version": env!("CARGO_PKG_VERSION"),
                "dataset": ds.meta, "dataset_sha256": ds.sha256, "schema": self.db().schema_version().map_err(e)?, "profile": format!("{:?}", *self.profile.read().unwrap()) })
            }
            "data.load" => {
                let path = s(v, "path")?;
                let bytes = std::fs::read(&path).map_err(|x| format!("leitura: {x}"))?;
                let sha = v.get("sha256").and_then(|x| x.as_str());
                let nd = Dataset::from_bytes(&bytes, sha).map_err(|x| x.to_string())?;
                let meta = nd.meta.clone();
                *self.ds.write().unwrap() = Arc::new(nd);
                json!({ "loaded": meta })
            }
            "data.reset" => {
                *self.ds.write().unwrap() = Arc::new(Dataset::from_bytes(EMBEDDED_DATASET, None).map_err(|x| x.to_string())?);
                json!(true)
            }
            "data.species_search" => {
                let q = to_id(v.get("query").and_then(|x| x.as_str()).unwrap_or(""));
                let lim = v.get("limit").and_then(|x| x.as_u64()).unwrap_or(50) as usize;
                let off = v.get("offset").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
                let ty = v.get("type").and_then(|x| x.as_str()).map(|x| x.to_string());
                let r: Vec<Value> = ds
                    .species
                    .iter()
                    .filter(|x| q.is_empty() || x.id.contains(&q))
                    .filter(|x| ty.as_ref().map(|t| x.types.iter().any(|y| y.eq_ignore_ascii_case(t))).unwrap_or(true))
                    .skip(off)
                    .take(lim)
                    .map(|x| json!({"id": x.id, "name": x.name, "types": x.types, "base": x.base, "abilities": x.abilities, "is_mega": x.is_mega}))
                    .collect();
                json!(r)
            }
            "data.species" => {
                let id = s(v, "id")?;
                let sp = ds.species(&id).ok_or("espécie não encontrada")?;
                json!({"species": sp, "learnset": ds.learnset(&id)})
            }
            "data.move" => json!(ds.move_(&s(v, "id")?).ok_or("golpe não encontrado")?),
            "data.moves" => match v.get("ids") {
                Some(x) if !x.is_null() => {
                    let ids: Vec<String> = p(x)?;
                    json!(ids.iter().filter_map(|i| ds.move_(i)).collect::<Vec<_>>())
                }
                _ => json!(ds.moves),
            },
            "data.items" => json!(ds.items),
            "data.abilities" => json!(ds.abilities),
            "data.natures" => json!(ds.natures),
            "data.rulesets" => json!([Ruleset::builtin_singles(), Ruleset::builtin_doubles()]),
            "calc.stats" => {
                let set: PokemonSet = p(&v["set"])?;
                let rs = Ruleset::builtin(fmt_of(v));
                let sp = ds.species(&set.species).ok_or("espécie não encontrada")?;
                json!(calc_stats(&rs, &sp.base, &set.sp, ds.nature(&set.nature)))
            }
            "calc.damage" => {
                let rs = Ruleset::builtin(fmt_of(v));
                let a: CombatSpec = p(&v["attacker"])?;
                let d: CombatSpec = p(&v["defender"])?;
                let mv = ds.move_(&s(v, "move")?).ok_or("golpe não encontrado")?;
                let f: FieldCtx = v.get("field").map(p).transpose()?.unwrap_or_default();
                let ac = combatant(&ds, &rs, &a)?;
                let dc = combatant(&ds, &rs, &d)?;
                json!(damage::calculate(&ds, &ac, &dc, mv, &f))
            }
            "calc.damage_compare" => {
                // Compara múltiplas builds do atacante contra o mesmo alvo/golpe
                let rs = Ruleset::builtin(fmt_of(v));
                let builds: Vec<CombatSpec> = p(&v["attackers"])?;
                let d: CombatSpec = p(&v["defender"])?;
                let mv = ds.move_(&s(v, "move")?).ok_or("golpe não encontrado")?;
                let f: FieldCtx = v.get("field").map(p).transpose()?.unwrap_or_default();
                let dc = combatant(&ds, &rs, &d)?;
                json!(builds.iter().map(|b| combatant(&ds, &rs, b).map(|ac| damage::calculate(&ds, &ac, &dc, mv, &f))).collect::<Result<Vec<_>, _>>()?)
            }
            "calc.speed" => {
                let entries: Vec<(String, i8, SpeedCtx)> = p(&v["entries"])?;
                let tr = v.get("trick_room").and_then(|x| x.as_bool()).unwrap_or(false);
                let actors: Vec<speed::Actor> =
                    entries.iter().map(|(id, pr, c)| speed::Actor { id: id.clone(), priority: *pr, speed: speed::effective_speed(c) }).collect();
                json!(speed::order(&actors, tr))
            }
            "calc.speed_range" => {
                let rs = Ruleset::builtin(fmt_of(v));
                let sp = ds.species(&s(v, "species")?).ok_or("espécie não encontrada")?;
                let (lo, hi) = crate::data::stat_range(&rs, sp.base.spe, Stat::Spe);
                let mine = v.get("mine").and_then(|x| x.as_u64()).map(|x| x as u32);
                let tr = v.get("trick_room").and_then(|x| x.as_bool()).unwrap_or(false);
                json!({"min": lo, "max": hi, "verdict": mine.map(|m| speed::compare_range(m, lo as u32, hi as u32, tr))})
            }
            "calc.types" => {
                let types: Vec<String> = p(&v["types"])?;
                let defs: Vec<Type> = types.iter().filter_map(|t| Type::parse(t)).collect();
                let rows: Vec<Value> = Type::ALL.iter().map(|a| json!({"attacking": a, "multiplier": ds.effectiveness_vs(*a, &defs)})).collect();
                let off: Vec<Value> = defs
                    .iter()
                    .map(|a| json!({"attacking": a, "vs": Type::ALL.iter().map(|d| (d.name(), ds.effectiveness(*a, *d))).collect::<Vec<_>>()}))
                    .collect();
                json!({"defensive": rows, "offensive": off})
            }
            "team.validate" => {
                let t: Vec<PokemonSet> = p(&v["members"])?;
                json!(team::validate(&ds, &Ruleset::builtin(fmt_of(v)), &t))
            }
            "team.types" => {
                let t: Vec<PokemonSet> = p(&v["members"])?;
                json!(team::type_analysis(&ds, &t))
            }
            "team.evaluate" => {
                let t: Vec<PokemonSet> = p(&v["members"])?;
                let rs = Ruleset::builtin(fmt_of(v));
                let meta = self.meta.read().unwrap();
                json!(team::evaluate(&ds, &rs, &t, meta.get(rs.format, &ds.meta.regulation)))
            }
            "team.matchups" => {
                let t: Vec<PokemonSet> = p(&v["members"])?;
                let opps: Vec<String> = p(&v["opponents"])?;
                json!(team::matchup_matrix(&ds, &Ruleset::builtin(fmt_of(v)), &t, &opps))
            }
            "team.build" => {
                let rs = Ruleset::builtin(fmt_of(v));
                let mut req: BuildRequest = p(&v["request"])?;
                if req.mode == team::BuildMode::Inventory && req.pool.is_empty() {
                    req.pool = self
                        .db()
                        .inventory_list(&InventoryFilter { only_available: true, limit: Some(u32::MAX), ..Default::default() })
                        .map_err(e)?
                        .into_iter()
                        .map(|m| m.set)
                        .collect();
                    if req.pool.is_empty() {
                        return Err("Inventário vazio: cadastre Pokémon para usar este modo".into());
                    }
                }
                if *self.profile.read().unwrap() == Profile::UltraLite {
                    req.beam_width = req.beam_width.min(3);
                }
                let meta = self.meta.read().unwrap();
                json!(team::build(&ds, &rs, &req, meta.get(rs.format, &ds.meta.regulation)))
            }
            "team.replace" => {
                let rs = Ruleset::builtin(fmt_of(v));
                let t: Vec<PokemonSet> = p(&v["members"])?;
                let idx = v.get("index").and_then(|x| x.as_u64()).ok_or("index ausente")? as usize;
                let locks: Locks = v.get("locks").map(p).transpose()?.unwrap_or_default();
                let pool: Vec<PokemonSet> = v.get("pool").map(p).transpose()?.unwrap_or_default();
                let meta = self.meta.read().unwrap();
                json!(team::propose_replacement(&ds, &rs, &t, idx, &locks, &pool, meta.get(rs.format, &ds.meta.regulation), 8)?)
            }
            "team.save" => {
                let t: Vec<PokemonSet> = p(&v["members"])?;
                let id = v.get("id").and_then(|x| x.as_str());
                json!(self
                    .db()
                    .team_save(
                        id,
                        &s(v, "name")?,
                        if fmt_of(v) == Format::Doubles { "doubles" } else { "singles" },
                        &t,
                        v.get("note").and_then(|x| x.as_str()).unwrap_or("")
                    )
                    .map_err(e)?)
            }
            "team.list" => json!(self.db().team_list().map_err(e)?),
            "team.get" => json!(self.db().team_get(&s(v, "id")?).map_err(e)?),
            "team.versions" => json!(self.db().team_versions(&s(v, "id")?).map_err(e)?),
            "team.restore" => {
                json!(self.db().team_restore(&s(v, "id")?, v.get("version").and_then(|x| x.as_u64()).ok_or("version ausente")? as u32).map_err(e)?)
            }
            "team.duplicate" => json!(self.db().team_duplicate(&s(v, "id")?, &s(v, "name")?).map_err(e)?),
            "team.delete" => {
                self.db().team_delete(&s(v, "id")?).map_err(e)?;
                json!(true)
            }
            "inventory.upsert" => {
                let mm: InventoryMon = p(&v["mon"])?;
                json!(self.db().inventory_upsert(&mm).map_err(e)?)
            }
            "inventory.list" => {
                let f: InventoryFilter = v.get("filter").map(p).transpose()?.unwrap_or_default();
                json!(self.db().inventory_list(&f).map_err(e)?)
            }
            "inventory.delete" => json!(self.db().inventory_delete(&s(v, "id")?).map_err(e)?),
            "inventory.duplicates" => json!(self.db().inventory_duplicates().map_err(e)?),
            "inventory.import" => {
                let list: Vec<InventoryMon> = p(&v["mons"])?;
                let rs = Ruleset::builtin(Format::Singles);
                let mut ids = Vec::new();
                for (i, m) in list.iter().enumerate() {
                    let issues = team::validate(&ds, &rs, std::slice::from_ref(&m.set));
                    if !issues.is_empty() {
                        return Err(format!("item {i}: {}", issues[0].message));
                    }
                    ids.push(m.clone());
                }
                let db = self.db();
                json!(ids.iter().map(|m| db.inventory_upsert(m)).collect::<Result<Vec<_>, _>>().map_err(e)?)
            }
            "resources.set" => {
                let r: Resource = p(&v["resource"])?;
                self.db().resource_set(&r).map_err(e)?;
                json!(true)
            }
            "resources.list" => json!(self.db().resources().map_err(e)?),
            "session.start" => {
                let format = fmt_of(v);
                let rs = Ruleset::builtin(format);
                let (snap, team_id) = if let Some(id) = v.get("team_id").and_then(|x| x.as_str()) {
                    let t = self.db().team_get(id).map_err(e)?.ok_or("time inexistente")?;
                    (TeamSnapshot::new(Some(t.id.clone()), t.version, &t.name, t.members), Some(t.id))
                } else {
                    let m: Vec<PokemonSet> = p(&v["members"])?;
                    (TeamSnapshot::new(None, 0, v.get("name").and_then(|x| x.as_str()).unwrap_or("Time avulso"), m), None)
                };
                let issues = team::validate(&ds, &rs, &snap.sets);
                if issues.iter().any(|i| i.code != "size") {
                    return Err(format!("time ilegal: {}", issues[0].message));
                }
                let (sess, _) = self.sessions.start(rs, &ds.meta.dataset_id, &ds.sha256, snap).map_err(|x| x.to_string())?;
                *self.progress.lock().unwrap() = None;
                let db = self.db();
                db.session_archive_all_active(&sess.id).map_err(e)?;
                drop(db);
                self.persist_session(&sess);
                let _ = team_id;
                json!(sess)
            }
            "session.get" => json!(self.sessions.current()),
            "session.update" => {
                // Atualiza observações (mine, opponent, opponent_preview, field, turn) e registra turno opcional.
                let patch = v.clone();
                let sess = self
                    .sessions
                    .update(|ss| {
                        // Registro do turno primeiro: o snapshot guarda as observações vigentes no momento da decisão.
                        if let Some(x) = patch.get("turn_record") {
                            let mut tr: TurnRecord = serde_json::from_value(x.clone()).map_err(|e| e.to_string())?;
                            tr.at_ms = now_ms();
                            ss.snapshots.push(crate::session::TurnSnapshot {
                                turn: tr.turn,
                                mine: ss.mine.clone(),
                                opponent: ss.opponent.clone(),
                                opponent_preview: ss.opponent_preview.clone(),
                                field: ss.field.clone(),
                                record: tr.clone(),
                            });
                            ss.turn = ss.turn.max(tr.turn);
                            ss.history.push(tr);
                        }
                        if let Some(x) = patch.get("mine") {
                            ss.mine = serde_json::from_value(x.clone()).map_err(|e| e.to_string())?;
                        }
                        if let Some(x) = patch.get("opponent") {
                            ss.opponent = serde_json::from_value(x.clone()).map_err(|e| e.to_string())?;
                        }
                        if let Some(x) = patch.get("opponent_preview") {
                            ss.opponent_preview = serde_json::from_value(x.clone()).map_err(|e| e.to_string())?;
                        }
                        if let Some(x) = patch.get("field") {
                            ss.field = serde_json::from_value(x.clone()).map_err(|e| e.to_string())?;
                        }
                        if let Some(t) = patch.get("turn").and_then(|x| x.as_u64()) {
                            ss.turn = t as u32;
                        }
                        Ok(())
                    })
                    .map_err(|x| x.to_string())?;
                self.sessions.cancel_running();
                self.persist_session(&sess);
                json!(sess)
            }
            "session.recommend" => json!(self.recommend(v)?),
            "replay.turns" => {
                // Cenários de treino: cada turno registrado com as observações daquele momento.
                let sess = self.db().session_get(&s(v, "session_id")?).map_err(e)?.ok_or("sessão não encontrada")?;
                json!(sess
                    .snapshots
                    .iter()
                    .map(|sn| json!({"turn": sn.turn, "situation": crate::replay::session_at(&sess, sn), "recorded": sn.record}))
                    .collect::<Vec<_>>())
            }
            "replay.review" => {
                let sess = self.db().session_get(&s(v, "session_id")?).map_err(e)?.ok_or("sessão não encontrada")?;
                if sess.snapshots.is_empty() {
                    return Err("Partida sem turnos registrados: registre as ações por turno durante a partida.".into());
                }
                let profile = match v.get("profile").and_then(|x| x.as_str()) {
                    Some("performance") => Profile::Performance,
                    Some("balanced") => Profile::Balanced,
                    _ => Profile::UltraLite,
                };
                let meta_store = self.meta.read().unwrap();
                let r = crate::replay::review(
                    &ds,
                    &sess,
                    meta_store.get(sess.format, &ds.meta.regulation),
                    profile,
                    v.get("seed").and_then(|x| x.as_u64()).unwrap_or(7),
                )?;
                let j = serde_json::to_string(&r).map_err(|x| x.to_string())?;
                self.db().review_save(&sess.id, &j).map_err(e)?;
                json!(r)
            }
            "training.grade" => {
                // O usuário escolhe uma ação para um turno passado; avaliada só com a informação daquele turno.
                let sess = self.db().session_get(&s(v, "session_id")?).map_err(e)?.ok_or("sessão não encontrada")?;
                let turn = v.get("turn").and_then(|x| x.as_u64()).ok_or("turn ausente")? as u32;
                let snap = sess.snapshots.iter().find(|x| x.turn == turn).ok_or("turno não registrado")?;
                let choices: Vec<crate::session::ChoiceSpec> = p(&v["choices"])?;
                let meta_store = self.meta.read().unwrap();
                json!(crate::replay::review_turn(
                    &ds,
                    &sess,
                    snap,
                    &choices,
                    meta_store.get(sess.format, &ds.meta.regulation),
                    &Budget::for_profile(Profile::UltraLite),
                    11
                )?)
            }
            "history.personal" => {
                let sessions = self.db().sessions_finished().map_err(e)?;
                let reviews: Vec<crate::replay::ReplayReview> =
                    self.db().reviews_all().map_err(e)?.iter().filter_map(|j| serde_json::from_str(j).ok()).collect();
                json!(crate::replay::personal_stats(&ds, &sessions, &reviews))
            }
            "analysis.snapshot" => {
                // Treinamento/replay: analisa um estado salvo sem alterar a sessão ativa.
                let sess: Session = p(&v["session"])?;
                let profile = match v.get("profile").and_then(|x| x.as_str()) {
                    Some("performance") => Profile::Performance,
                    Some("balanced") => Profile::Balanced,
                    _ => Profile::UltraLite,
                };
                let budget = Budget::for_profile(profile);
                let seed = v.get("seed").and_then(|x| x.as_u64()).unwrap_or(1);
                let mut rng = SmallRng::seed_from_u64(seed);
                let meta_store = self.meta.read().unwrap();
                let meta = meta_store.get(sess.format, &ds.meta.regulation);
                let mut worlds = Vec::new();
                let mut cert = 0.0;
                let mut unknowns = Vec::new();
                for _ in 0..budget.determinizations.max(1) {
                    let d = belief::determinize(&ds, &sess, meta, &mut rng)?;
                    cert += d.certainty;
                    unknowns = d.unknowns;
                    worlds.push((d.state, 1.0));
                }
                let n = budget.determinizations.max(1) as f32;
                let input = SearchInput {
                    force: vec![],
                    ds: &ds,
                    worlds,
                    side: 0,
                    budget,
                    data_confidence: if ds.meta.validation == "verified" { 1.0 } else { 0.7 },
                    hidden_info: cert / n,
                    unknowns,
                    seed,
                };
                let cancel = std::sync::atomic::AtomicBool::new(false);
                json!(ai::recommend(&input, &cancel, |_| {}).map_err(|_| "cancelado".to_string())?)
            }
            "sim.battle" => {
                // Simulação completa entre dois times com política gulosa ou IA (treinamento).
                let rs = Ruleset::builtin(fmt_of(v));
                let a: Vec<PokemonSet> = p(&v["team_a"])?;
                let b: Vec<PokemonSet> = p(&v["team_b"])?;
                let seed = v.get("seed").and_then(|x| x.as_u64()).unwrap_or(1);
                let max_turns = v.get("max_turns").and_then(|x| x.as_u64()).unwrap_or(60) as u32;
                let ai_side = v.get("ai_side_a").and_then(|x| x.as_bool()).unwrap_or(false);
                let pick = rs.pick.min(a.len()).min(b.len()).max(1);
                let mut st = crate::battle::BattleState::new(&ds, &rs, [&a[..pick.min(a.len())], &b[..pick.min(b.len())]])?;
                st.log_enabled = true;
                let mut rng = SmallRng::seed_from_u64(seed);
                while st.winner.is_none() && st.field.turn < max_turns {
                    let mut c = if ai_side {
                        let input = SearchInput {
                            force: vec![],
                            ds: &ds,
                            worlds: vec![(st.clone(), 1.0)],
                            side: 0,
                            budget: Budget::for_profile(Profile::UltraLite),
                            data_confidence: 0.7,
                            hidden_info: 1.0,
                            unknowns: vec![],
                            seed: rng.gen(),
                        };
                        let cancel = std::sync::atomic::AtomicBool::new(false);
                        ai::recommend(&input, &cancel, |_| {}).map(|r| r.best.actions).unwrap_or_default()
                    } else {
                        ai::greedy_policy(&ds, &st, 0, &mut rng)
                    };
                    c.extend(ai::greedy_policy(&ds, &st, 1, &mut rng));
                    st.step(&ds, &c, &mut rng);
                }
                json!({"winner": st.winner, "turns": st.field.turn, "log": st.log, "final": {"a": st.sides[0].team.iter().map(|m| (m.species.clone(), m.hp, m.max_hp)).collect::<Vec<_>>(), "b": st.sides[1].team.iter().map(|m| (m.species.clone(), m.hp, m.max_hp)).collect::<Vec<_>>()}})
            }
            "session.progress" => self.progress.lock().unwrap().as_ref().map(|x| serde_json::from_str(x).unwrap_or(Value::Null)).unwrap_or(Value::Null),
            "session.cancel" => {
                self.sessions.cancel_running();
                json!(true)
            }
            "session.finish" => {
                let result = s(v, "result")?;
                let sess = self.sessions.finish(&result).map_err(|x| x.to_string())?;
                self.persist_session(&sess);
                let h = HistoryEntry {
                    id: new_id("his"),
                    session_id: Some(sess.id.clone()),
                    format: format!("{:?}", sess.format).to_lowercase(),
                    team_id: sess.team.team_id.clone(),
                    result,
                    opponents: sess.opponent.iter().map(|o| o.species.clone()).collect(),
                    archetype: v.get("archetype").and_then(|x| x.as_str()).map(|x| x.into()),
                    created_ms: now_ms(),
                };
                self.db().history_add(&h).map_err(e)?;
                json!(sess)
            }
            "history.list" => json!(self.db().history_list(v.get("limit").and_then(|x| x.as_u64()).unwrap_or(200) as u32).map_err(e)?),
            "history.stats" => json!(history_stats(&self.db().history_list(u32::MAX).map_err(e)?)),
            "history.delete_all" => {
                self.db().delete_history_and_sessions().map_err(e)?;
                json!(true)
            }
            "session.load" => json!(self.db().session_get(&s(v, "id")?).map_err(e)?),
            "settings.get" => json!(self.db().setting_get(&s(v, "key")?).map_err(e)?),
            "settings.set" => {
                let k = s(v, "key")?;
                let val = s(v, "value")?;
                if k == "profile" {
                    *self.profile.write().unwrap() = match val.as_str() {
                        "performance" => Profile::Performance,
                        "balanced" => Profile::Balanced,
                        _ => Profile::UltraLite,
                    };
                }
                self.db().setting_set(&k, &val).map_err(e)?;
                json!(true)
            }
            "backup.export" => json!(self.db().export_backup().map_err(e)?),
            "backup.import" => {
                let j = v.get("backup").ok_or("backup ausente")?.to_string();
                self.db().import_backup(&j).map_err(e)?;
                json!(true)
            }
            "meta.import" => {
                let j = s(v, "json")?;
                let mm = MetaDataset::from_json(&j)?;
                let issues = mm.validate(&ds);
                if v.get("strict").and_then(|x| x.as_bool()).unwrap_or(true) && !issues.is_empty() {
                    return Err(format!("meta com {} inconsistência(s): {}", issues.len(), issues[0].problem));
                }
                db_meta_save(&self.db(), &mm).map_err(e)?;
                let info = mm.meta.clone();
                self.meta.write().unwrap().insert(mm);
                json!({"imported": info, "issues": issues})
            }
            "meta.list" => json!(self.meta.read().unwrap().list()),
            "meta.top" => {
                let rs = Ruleset::builtin(fmt_of(v));
                let store = self.meta.read().unwrap();
                match store.get(rs.format, &ds.meta.regulation) {
                    Some(m) => json!({"available": true, "info": m.meta, "top": m.top(v.get("limit").and_then(|x| x.as_u64()).unwrap_or(30) as usize)}),
                    None => json!({"available": false, "message": "Nenhum dado de meta importado para este formato/regulamento."}),
                }
            }
            _ if m.starts_with("vision.") => return self.vision_dispatch(m, v),
            _ => return Err(format!("método desconhecido: {m}")),
        })
    }

    fn recommend(&self, v: &Value) -> Result<Recommendation, String> {
        let ds = self.dataset();
        let ticket = self.sessions.ticket().map_err(|x| x.to_string())?;
        let sess = self.sessions.current().ok_or("sem sessão")?;
        let profile = match v.get("profile").and_then(|x| x.as_str()) {
            Some("performance") => Profile::Performance,
            Some("balanced") => Profile::Balanced,
            Some("ultra_lite") => Profile::UltraLite,
            _ => *self.profile.read().unwrap(),
        };
        let mut budget = Budget::for_profile(profile);
        if let Some(ms) = v.get("max_ms").and_then(|x| x.as_u64()) {
            budget.max_ms = ms;
        }
        let meta_store = self.meta.read().unwrap();
        let meta = meta_store.get(sess.format, &ds.meta.regulation);
        let seed = v.get("seed").and_then(|x| x.as_u64()).unwrap_or_else(now_ms);
        let mut rng = SmallRng::seed_from_u64(seed);
        let mut worlds = Vec::new();
        let mut cert = 0.0;
        let mut unknowns = Vec::new();
        for _ in 0..budget.determinizations.max(1) {
            let d = belief::determinize(&ds, &sess, meta, &mut rng)?;
            cert += d.certainty;
            unknowns = d.unknowns;
            worlds.push((d.state, 1.0));
        }
        if meta.is_none() {
            unknowns.push("Sem dados de meta: hipóteses adversárias geradas por heurística".into());
        }
        let input = SearchInput {
            force: vec![],
            ds: &ds,
            worlds,
            side: 0,
            budget: budget.clone(),
            data_confidence: if ds.meta.validation == "verified" { 1.0 } else { 0.7 },
            hidden_info: cert / budget.determinizations.max(1) as f32,
            unknowns,
            seed,
        };
        let cb = self.progress_cb.read().unwrap();
        let res = ai::recommend(&input, &ticket.cancel, |r| {
            if let Ok(j) = serde_json::to_string(r) {
                if let Some(f) = cb.as_ref() {
                    f(&j);
                }
                *self.progress.lock().unwrap() = Some(j);
            }
        })
        .map_err(|_| "análise cancelada".to_string())?;
        if ticket.cancel.load(Ordering::Relaxed) {
            return Err("análise cancelada".into());
        }
        let rec = RecommendationRecord {
            turn: sess.turn,
            at_ms: now_ms(),
            best: res.best.label.clone(),
            alternatives: res.second.iter().map(|x| x.label.clone()).collect(),
            followed: None,
        };
        self.sessions.apply(&ticket, |s| s.recommendations.push(rec)).map_err(|x| format!("resultado descartado: {x}"))?;
        if let Some(cur) = self.sessions.current() {
            self.persist_session(&cur);
        }
        Ok(res)
    }
}

fn combatant(ds: &Dataset, rs: &Ruleset, c: &CombatSpec) -> Result<Combatant, String> {
    let sp = ds.species(&c.set.species).ok_or("espécie não encontrada")?;
    let st = calc_stats(rs, &sp.base, &c.set.sp, ds.nature(&c.set.nature));
    let hp = ((st.hp as f32 * c.hp_pct / 100.0).round() as u16).clamp(1, st.hp);
    Ok(Combatant {
        species: sp.id.clone(),
        types: sp.type_list(),
        level: rs.level,
        stats: st,
        boosts: c.boosts,
        ability: to_id(&c.set.ability),
        item: c.set.item.as_ref().map(|i| to_id(i)).filter(|i| !i.is_empty()),
        status: c.status,
        hp,
        max_hp: st.hp,
    })
}

fn history_stats(h: &[HistoryEntry]) -> Value {
    let mut by_format: std::collections::BTreeMap<String, (u32, u32)> = Default::default();
    let mut by_opp: std::collections::BTreeMap<String, (u32, u32)> = Default::default();
    for x in h {
        let w = (x.result == "win") as u32;
        let e = by_format.entry(x.format.clone()).or_default();
        e.0 += w;
        e.1 += 1;
        for o in &x.opponents {
            let e = by_opp.entry(o.clone()).or_default();
            e.0 += w;
            e.1 += 1;
        }
    }
    let mut hardest: Vec<(String, u32, u32)> = by_opp.iter().filter(|(_, v)| v.1 >= 3).map(|(k, v)| (k.clone(), v.0, v.1)).collect();
    hardest.sort_by(|a, b| (a.1 as f32 / a.2 as f32).partial_cmp(&(b.1 as f32 / b.2 as f32)).unwrap());
    json!({"total": h.len(), "by_format": by_format, "hardest_opponents": hardest.into_iter().take(5).collect::<Vec<_>>(), "note": "Taxas observadas no histórico local do usuário"})
}

fn db_meta_save(db: &Db, m: &MetaDataset) -> Result<(), crate::db::DbError> {
    db.meta_save(m)
}
fn db_meta_all(db: &Db) -> Result<Vec<MetaDataset>, crate::db::DbError> {
    db.meta_all()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn call(e: &Engine, m: &str, p: Value) -> Value {
        let r: Value = serde_json::from_str(&e.handle(&json!({"method": m, "params": p}).to_string())).unwrap();
        assert_eq!(r["ok"], true, "{m}: {r}");
        r["result"].clone()
    }

    #[test]
    fn end_to_end_api() {
        let e = Engine::new(":memory:").unwrap();
        assert_eq!(call(&e, "app.info", json!({}))["brand"]["name"], "Sybero Inteligence Pro");
        assert!(!call(&e, "data.species_search", json!({"query": "char"})).as_array().unwrap().is_empty());
        let gar = json!({"species": "garchomp", "ability": "roughskin", "nature": "jolly", "sp": {"hp":2,"atk":32,"def":0,"spa":0,"spd":0,"spe":32}, "moves": ["earthquake", "dragonclaw", "protect", "rockslide"]});
        let inc = json!({"species": "incineroar", "ability": "intimidate", "nature": "careful", "sp": {"hp":32,"atk":0,"def":2,"spa":0,"spd":32,"spe":0}, "moves": ["fakeout", "flareblitz", "darkestlariat", "partingshot"]});
        let d = call(&e, "calc.damage", json!({"attacker": {"set": gar}, "defender": {"set": inc}, "move": "earthquake"}));
        assert!(d["max"].as_u64().unwrap() > 0);
        let t = call(&e, "team.save", json!({"name": "Teste", "format": "doubles", "members": [gar, inc]}));
        let sess = call(&e, "session.start", json!({"format": "doubles", "team_id": t["id"]}));
        assert_eq!(sess["format"], "doubles");
        call(
            &e,
            "session.update",
            json!({"opponent_preview": ["whimsicott", "kingambit", "pelipper", "torkoal"],
            "opponent": [{"species": "whimsicott", "active_slot": 0, "revealed_moves": ["Tailwind"]}, {"species": "kingambit", "active_slot": 1}]}),
        );
        let r = call(&e, "session.recommend", json!({"profile": "ultra_lite", "max_ms": 400, "seed": 5}));
        assert!(r["best"]["label"].as_str().unwrap().len() > 3);
        assert!(!r["confidence"]["unknowns"].as_array().unwrap().is_empty());
        assert!(!call(&e, "session.progress", json!({})).is_null());
        // Novo time/formato: sessão nova e isolada
        let s2 = call(&e, "session.start", json!({"format": "singles", "members": [gar]}));
        assert_ne!(s2["id"], sess["id"]);
        assert!(s2["opponent"].as_array().unwrap().is_empty());
        call(&e, "session.update", json!({"opponent": [{"species": "incineroar", "active_slot": 0}], "opponent_preview": ["incineroar"]}));
        call(
            &e,
            "session.update",
            json!({"turn_record": {"turn": 1, "at_ms": 0, "my_actions": ["Garchomp: Earthquake"], "opp_actions": [], "notes": [],
            "my_choices": [{"slot": 0, "kind": "move", "move_id": "earthquake"}]}}),
        );
        let fin = call(&e, "session.finish", json!({"result": "win"}));
        let turns = call(&e, "replay.turns", json!({"session_id": fin["id"]}));
        assert_eq!(turns.as_array().unwrap().len(), 1);
        let rv = call(&e, "replay.review", json!({"session_id": fin["id"]}));
        assert!(rv["turns"][0]["rank"].is_number(), "{rv}");
        let g = call(&e, "training.grade", json!({"session_id": fin["id"], "turn": 1, "choices": [{"slot": 0, "kind": "move", "move_id": "protect"}]}));
        assert!(g["regret"].is_number());
        assert_eq!(call(&e, "history.personal", json!({}))["total"]["games"], 1);
        assert_eq!(call(&e, "history.list", json!({})).as_array().unwrap().len(), 1);
        let b = call(&e, "backup.export", json!({}));
        assert_eq!(b["schema"], 1);
        assert!(call(&e, "inventory.list", json!({"filter": {"limit": 10}})).is_array(), "filtro parcial aceito");
        let meta = call(&e, "meta.top", json!({"format": "doubles"}));
        assert_eq!(meta["available"], false);
        let sim = call(&e, "sim.battle", json!({"format": "singles", "team_a": [gar], "team_b": [inc], "seed": 3}));
        assert!(sim["turns"].as_u64().unwrap() >= 1 && !sim["log"].as_array().unwrap().is_empty());
        let snap = call(&e, "session.load", json!({"id": sess["id"]}));
        let an = call(&e, "analysis.snapshot", json!({"session": snap, "seed": 2}));
        assert!(an["best"]["label"].is_string());
        let bad: Value = serde_json::from_str(&e.handle("{nope")).unwrap();
        assert_eq!(bad["ok"], false);
        let unk: Value = serde_json::from_str(&e.handle(r#"{"method":"x.y"}"#)).unwrap();
        assert_eq!(unk["ok"], false);
    }

    #[test]
    fn illegal_team_rejected_and_inventory_build() {
        let e = Engine::new(":memory:").unwrap();
        let bad = json!({"species": "garchomp", "ability": "roughskin", "nature": "jolly", "sp": {"hp":40,"atk":32,"def":0,"spa":0,"spd":0,"spe":32}, "moves": ["spore"]});
        let r: Value = serde_json::from_str(&e.handle(&json!({"method":"session.start","params":{"format":"singles","members":[bad]}}).to_string())).unwrap();
        assert_eq!(r["ok"], false);
        let r: Value =
            serde_json::from_str(&e.handle(&json!({"method":"team.build","params":{"format":"singles","request":{"mode":"inventory"}}}).to_string())).unwrap();
        assert!(r["error"].as_str().unwrap().contains("Inventário vazio"));
    }
}
