//! Persistência local SQLite: migrations versionadas, transações, inventário, times versionados,
//! sessões (recuperação após falha), histórico, configurações e backup JSON versionado.
//! Desenvolvido por Marcelo de Oliveira Lima

use crate::battle::PokemonSet;
use crate::session::{new_id, now_ms, Session, SessionStatus};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

const MIGRATIONS: &[&str] = &[
    // v1
    "CREATE TABLE inventory (id TEXT PRIMARY KEY, species TEXT NOT NULL, json TEXT NOT NULL, notes TEXT NOT NULL DEFAULT '', available INTEGER NOT NULL DEFAULT 1, updated_ms INTEGER NOT NULL);
     CREATE INDEX idx_inventory_species ON inventory(species);
     CREATE TABLE teams (id TEXT PRIMARY KEY, name TEXT NOT NULL, format TEXT NOT NULL, current_version INTEGER NOT NULL, updated_ms INTEGER NOT NULL, deleted INTEGER NOT NULL DEFAULT 0);
     CREATE TABLE team_versions (team_id TEXT NOT NULL REFERENCES teams(id), version INTEGER NOT NULL, json TEXT NOT NULL, note TEXT NOT NULL DEFAULT '', created_ms INTEGER NOT NULL, PRIMARY KEY(team_id, version));
     CREATE TABLE sessions (id TEXT PRIMARY KEY, status TEXT NOT NULL, format TEXT NOT NULL, team_id TEXT, json TEXT NOT NULL, created_ms INTEGER NOT NULL, updated_ms INTEGER NOT NULL);
     CREATE INDEX idx_sessions_status ON sessions(status);
     CREATE TABLE history (id TEXT PRIMARY KEY, session_id TEXT, format TEXT NOT NULL, team_id TEXT, result TEXT NOT NULL, opponents TEXT NOT NULL, archetype TEXT, created_ms INTEGER NOT NULL);
     CREATE INDEX idx_history_created ON history(created_ms);
     CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
     CREATE TABLE resources (id TEXT PRIMARY KEY, name TEXT NOT NULL, quantity INTEGER NOT NULL, kind TEXT NOT NULL);",
    // v2
    "CREATE TABLE meta_sets (id TEXT PRIMARY KEY, format TEXT NOT NULL, regulation TEXT NOT NULL, period TEXT NOT NULL, json TEXT NOT NULL, imported_ms INTEGER NOT NULL);
     CREATE UNIQUE INDEX idx_meta_key ON meta_sets(format, regulation, period);",
    // v3 — revisões de replays (aprendizado separado do estado factual das partidas)
    "CREATE TABLE reviews (session_id TEXT PRIMARY KEY, json TEXT NOT NULL, created_ms INTEGER NOT NULL);",
];

pub const BACKUP_SCHEMA: u32 = 1;

#[derive(Debug)]
pub struct DbError(pub String);
impl std::fmt::Display for DbError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}
impl std::error::Error for DbError {}
impl From<rusqlite::Error> for DbError {
    fn from(e: rusqlite::Error) -> Self {
        DbError(format!("sqlite: {e}"))
    }
}
impl From<serde_json::Error> for DbError {
    fn from(e: serde_json::Error) -> Self {
        DbError(format!("json: {e}"))
    }
}
type R<T> = Result<T, DbError>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct InventoryMon {
    pub id: String,
    pub set: PokemonSet,
    #[serde(default)]
    pub notes: String,
    #[serde(default = "yes")]
    pub available: bool,
    #[serde(default)]
    pub resources_needed: Vec<String>,
}
fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TeamRecord {
    pub id: String,
    pub name: String,
    pub format: String,
    pub version: u32,
    pub members: Vec<PokemonSet>,
    pub updated_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TeamVersion {
    pub version: u32,
    pub note: String,
    pub created_ms: u64,
    pub members: Vec<PokemonSet>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HistoryEntry {
    pub id: String,
    pub session_id: Option<String>,
    pub format: String,
    pub team_id: Option<String>,
    pub result: String,
    pub opponents: Vec<String>,
    pub archetype: Option<String>,
    pub created_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Resource {
    pub id: String,
    pub name: String,
    pub quantity: i64,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Backup {
    pub schema: u32,
    pub app: String,
    pub created_ms: u64,
    pub inventory: Vec<InventoryMon>,
    pub teams: Vec<(TeamRecord, Vec<TeamVersion>)>,
    pub history: Vec<HistoryEntry>,
    pub settings: Vec<(String, String)>,
    pub resources: Vec<Resource>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct InventoryFilter {
    pub text: Option<String>,
    pub species: Option<String>,
    pub only_available: bool,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

pub struct Db {
    conn: Connection,
}

impl Db {
    pub fn open(path: &str) -> R<Db> {
        let conn = if path == ":memory:" { Connection::open_in_memory()? } else { Connection::open(path)? };
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA synchronous=NORMAL;")?;
        let mut db = Db { conn };
        db.migrate()?;
        Ok(db)
    }

    pub fn schema_version(&self) -> R<u32> {
        Ok(self.conn.query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0))?)
    }

    fn migrate(&mut self) -> R<()> {
        let cur = self.schema_version()? as usize;
        if cur > MIGRATIONS.len() {
            return Err(DbError(format!("banco criado por versão mais nova (schema {cur})")));
        }
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(cur) {
            let tx = self.conn.transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", (i + 1) as u32)?;
            tx.commit()?;
        }
        Ok(())
    }

    // ---- Inventário ----
    pub fn inventory_upsert(&self, m: &InventoryMon) -> R<String> {
        let id = if m.id.is_empty() { new_id("inv") } else { m.id.clone() };
        let mut m2 = m.clone();
        m2.id = id.clone();
        self.conn.execute("INSERT INTO inventory(id, species, json, notes, available, updated_ms) VALUES (?1,?2,?3,?4,?5,?6)
            ON CONFLICT(id) DO UPDATE SET species=excluded.species, json=excluded.json, notes=excluded.notes, available=excluded.available, updated_ms=excluded.updated_ms",
            params![id, crate::data::to_id(&m.set.species), serde_json::to_string(&m2)?, m.notes, m.available as i32, now_ms() as i64])?;
        Ok(id)
    }
    pub fn inventory_delete(&self, id: &str) -> R<bool> {
        Ok(self.conn.execute("DELETE FROM inventory WHERE id=?1", [id])? > 0)
    }
    pub fn inventory_list(&self, f: &InventoryFilter) -> R<Vec<InventoryMon>> {
        let mut sql = "SELECT json FROM inventory WHERE 1=1".to_string();
        let mut args: Vec<String> = Vec::new();
        if let Some(s) = &f.species {
            sql += " AND species = ?";
            args.push(crate::data::to_id(s));
        }
        if let Some(t) = &f.text {
            sql += " AND (json LIKE ? OR notes LIKE ?)";
            let p = format!("%{t}%");
            args.push(p.clone());
            args.push(p);
        }
        if f.only_available {
            sql += " AND available = 1";
        }
        sql += " ORDER BY species, updated_ms DESC";
        sql += &format!(" LIMIT {} OFFSET {}", f.limit.unwrap_or(500), f.offset.unwrap_or(0));
        let mut st = self.conn.prepare(&sql)?;
        let rows = st.query_map(rusqlite::params_from_iter(args.iter()), |r| r.get::<_, String>(0))?;
        rows.map(|j| Ok(serde_json::from_str(&j?)?)).collect()
    }
    /// Grupos de exemplares idênticos (mesmo set).
    pub fn inventory_duplicates(&self) -> R<Vec<Vec<String>>> {
        let all = self.inventory_list(&InventoryFilter { limit: Some(u32::MAX), ..Default::default() })?;
        let mut map: std::collections::HashMap<String, Vec<String>> = Default::default();
        for m in all {
            map.entry(serde_json::to_string(&m.set)?).or_default().push(m.id);
        }
        Ok(map.into_values().filter(|v| v.len() > 1).collect())
    }

    // ---- Times versionados ----
    pub fn team_save(&mut self, id: Option<&str>, name: &str, format: &str, members: &[PokemonSet], note: &str) -> R<TeamRecord> {
        let tx = self.conn.transaction()?;
        let id = id.map(|s| s.to_string()).unwrap_or_else(|| new_id("team"));
        let cur: Option<u32> = tx.query_row("SELECT current_version FROM teams WHERE id=?1", [&id], |r| r.get(0)).optional()?;
        let v = cur.unwrap_or(0) + 1;
        let now = now_ms() as i64;
        tx.execute("INSERT INTO teams(id,name,format,current_version,updated_ms) VALUES(?1,?2,?3,?4,?5)
            ON CONFLICT(id) DO UPDATE SET name=excluded.name, format=excluded.format, current_version=excluded.current_version, updated_ms=excluded.updated_ms, deleted=0",
            params![id, name, format, v, now])?;
        tx.execute(
            "INSERT INTO team_versions(team_id,version,json,note,created_ms) VALUES(?1,?2,?3,?4,?5)",
            params![id, v, serde_json::to_string(members)?, note, now],
        )?;
        tx.commit()?;
        Ok(TeamRecord { id, name: name.into(), format: format.into(), version: v, members: members.to_vec(), updated_ms: now as u64 })
    }
    pub fn team_get(&self, id: &str) -> R<Option<TeamRecord>> {
        self.conn.query_row("SELECT t.id,t.name,t.format,t.current_version,t.updated_ms,v.json FROM teams t JOIN team_versions v ON v.team_id=t.id AND v.version=t.current_version WHERE t.id=?1 AND t.deleted=0",
            [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, u32>(3)?, r.get::<_, i64>(4)?, r.get::<_, String>(5)?))).optional()?
            .map(|(id, name, format, version, up, j)| Ok(TeamRecord { id, name, format, version, updated_ms: up as u64, members: serde_json::from_str(&j)? })).transpose()
    }
    pub fn team_list(&self) -> R<Vec<TeamRecord>> {
        let ids: Vec<String> = {
            let mut st = self.conn.prepare("SELECT id FROM teams WHERE deleted=0 ORDER BY updated_ms DESC")?;
            let r = st.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
            r
        };
        ids.iter().filter_map(|i| self.team_get(i).transpose()).collect()
    }
    pub fn team_versions(&self, id: &str) -> R<Vec<TeamVersion>> {
        let mut st = self.conn.prepare("SELECT version,note,created_ms,json FROM team_versions WHERE team_id=?1 ORDER BY version")?;
        let rows = st.query_map([id], |r| Ok((r.get::<_, u32>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, String>(3)?)))?;
        rows.map(|x| {
            let (v, n, c, j) = x?;
            Ok(TeamVersion { version: v, note: n, created_ms: c as u64, members: serde_json::from_str(&j)? })
        })
        .collect()
    }
    /// Restaura uma versão anterior criando nova versão (histórico preservado).
    pub fn team_restore(&mut self, id: &str, version: u32) -> R<TeamRecord> {
        let t = self.team_get(id)?.ok_or_else(|| DbError("time inexistente".into()))?;
        let v = self.team_versions(id)?.into_iter().find(|x| x.version == version).ok_or_else(|| DbError("versão inexistente".into()))?;
        self.team_save(Some(id), &t.name, &t.format, &v.members, &format!("Restaurado da versão {version}"))
    }
    pub fn team_duplicate(&mut self, id: &str, new_name: &str) -> R<TeamRecord> {
        let t = self.team_get(id)?.ok_or_else(|| DbError("time inexistente".into()))?;
        self.team_save(None, new_name, &t.format, &t.members, &format!("Duplicado de {}", t.name))
    }
    pub fn team_delete(&self, id: &str) -> R<()> {
        self.conn.execute("UPDATE teams SET deleted=1 WHERE id=?1", [id])?;
        Ok(())
    }

    // ---- Sessões ----
    pub fn session_save(&self, s: &Session) -> R<()> {
        let status = format!("{:?}", s.status);
        self.conn.execute(
            "INSERT INTO sessions(id,status,format,team_id,json,created_ms,updated_ms) VALUES(?1,?2,?3,?4,?5,?6,?7)
            ON CONFLICT(id) DO UPDATE SET status=excluded.status, json=excluded.json, updated_ms=excluded.updated_ms",
            params![s.id, status, format!("{:?}", s.format), s.team.team_id, serde_json::to_string(s)?, s.created_ms as i64, now_ms() as i64],
        )?;
        Ok(())
    }
    /// Sessão ativa mais recente (para recuperação após encerramento inesperado).
    pub fn session_recoverable(&self) -> R<Option<Session>> {
        let j: Option<String> = self
            .conn
            .query_row("SELECT json FROM sessions WHERE status IN ('Active','Recovered') ORDER BY updated_ms DESC LIMIT 1", [], |r| r.get(0))
            .optional()?;
        j.map(|x| Ok(serde_json::from_str(&x)?)).transpose()
    }
    pub fn session_archive_all_active(&self, except: &str) -> R<usize> {
        let mut n = 0;
        let mut st = self.conn.prepare("SELECT json FROM sessions WHERE status IN ('Active','Recovered') AND id<>?1")?;
        let rows: Vec<String> = st.query_map([except], |r| r.get(0))?.collect::<Result<_, _>>()?;
        for j in rows {
            let mut s: Session = serde_json::from_str(&j)?;
            s.status = SessionStatus::Archived;
            self.session_save(&s)?;
            n += 1;
        }
        Ok(n)
    }
    pub fn session_get(&self, id: &str) -> R<Option<Session>> {
        let j: Option<String> = self.conn.query_row("SELECT json FROM sessions WHERE id=?1", [id], |r| r.get(0)).optional()?;
        j.map(|x| Ok(serde_json::from_str(&x)?)).transpose()
    }

    // ---- Histórico ----
    pub fn history_add(&self, h: &HistoryEntry) -> R<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO history(id,session_id,format,team_id,result,opponents,archetype,created_ms) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![h.id, h.session_id, h.format, h.team_id, h.result, serde_json::to_string(&h.opponents)?, h.archetype, h.created_ms as i64],
        )?;
        Ok(())
    }
    pub fn history_list(&self, limit: u32) -> R<Vec<HistoryEntry>> {
        let mut st =
            self.conn.prepare("SELECT id,session_id,format,team_id,result,opponents,archetype,created_ms FROM history ORDER BY created_ms DESC LIMIT ?1")?;
        let rows = st.query_map([limit], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, Option<String>>(6)?,
                r.get::<_, i64>(7)?,
            ))
        })?;
        rows.map(|x| {
            let x = x?;
            Ok(HistoryEntry {
                id: x.0,
                session_id: x.1,
                format: x.2,
                team_id: x.3,
                result: x.4,
                opponents: serde_json::from_str(&x.5)?,
                archetype: x.6,
                created_ms: x.7 as u64,
            })
        })
        .collect()
    }
    pub fn delete_history_and_sessions(&self) -> R<()> {
        self.conn.execute_batch("DELETE FROM history; DELETE FROM sessions; DELETE FROM reviews;")?;
        Ok(())
    }

    // ---- Configurações e recursos ----
    pub fn setting_set(&self, k: &str, v: &str) -> R<()> {
        self.conn.execute("INSERT OR REPLACE INTO settings(key,value) VALUES(?1,?2)", [k, v])?;
        Ok(())
    }
    pub fn setting_get(&self, k: &str) -> R<Option<String>> {
        Ok(self.conn.query_row("SELECT value FROM settings WHERE key=?1", [k], |r| r.get(0)).optional()?)
    }
    pub fn resource_set(&self, r: &Resource) -> R<()> {
        self.conn.execute("INSERT OR REPLACE INTO resources(id,name,quantity,kind) VALUES(?1,?2,?3,?4)", params![r.id, r.name, r.quantity, r.kind])?;
        Ok(())
    }
    pub fn resources(&self) -> R<Vec<Resource>> {
        let mut st = self.conn.prepare("SELECT id,name,quantity,kind FROM resources ORDER BY kind,name")?;
        let rows = st.query_map([], |r| Ok(Resource { id: r.get(0)?, name: r.get(1)?, quantity: r.get(2)?, kind: r.get(3)? }))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    // ---- Replays ----
    pub fn sessions_finished(&self) -> R<Vec<Session>> {
        let mut st = self.conn.prepare("SELECT json FROM sessions WHERE status='Finished' ORDER BY created_ms")?;
        let rows: Vec<String> = st.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        rows.into_iter().map(|j| Ok(serde_json::from_str(&j)?)).collect()
    }
    pub fn review_save(&self, session_id: &str, json: &str) -> R<()> {
        self.conn.execute("INSERT OR REPLACE INTO reviews(session_id,json,created_ms) VALUES(?1,?2,?3)", params![session_id, json, now_ms() as i64])?;
        Ok(())
    }
    pub fn reviews_all(&self) -> R<Vec<String>> {
        let mut st = self.conn.prepare("SELECT json FROM reviews ORDER BY created_ms")?;
        let rows: Vec<String> = st.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        Ok(rows)
    }

    // ---- Meta ----
    pub fn meta_save(&self, m: &crate::meta::MetaDataset) -> R<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO meta_sets(id,format,regulation,period,json,imported_ms) VALUES(?1,?2,?3,?4,?5,?6)",
            params![
                format!("{:?}-{}-{}", m.meta.format, m.meta.regulation, m.meta.period),
                format!("{:?}", m.meta.format),
                m.meta.regulation,
                m.meta.period,
                serde_json::to_string(m)?,
                now_ms() as i64
            ],
        )?;
        Ok(())
    }
    pub fn meta_all(&self) -> R<Vec<crate::meta::MetaDataset>> {
        let mut st = self.conn.prepare("SELECT json FROM meta_sets")?;
        let rows: Vec<String> = st.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        rows.into_iter().map(|j| Ok(serde_json::from_str(&j)?)).collect()
    }

    // ---- Backup ----
    pub fn export_backup(&self) -> R<Backup> {
        let teams = self
            .team_list()?
            .into_iter()
            .map(|t| {
                let v = self.team_versions(&t.id)?;
                Ok((t, v))
            })
            .collect::<R<Vec<_>>>()?;
        let settings = {
            let mut st = self.conn.prepare("SELECT key,value FROM settings")?;
            let r = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
            r
        };
        Ok(Backup {
            schema: BACKUP_SCHEMA,
            app: crate::brand::NAME.into(),
            created_ms: now_ms(),
            inventory: self.inventory_list(&InventoryFilter { limit: Some(u32::MAX), ..Default::default() })?,
            teams,
            history: self.history_list(u32::MAX)?,
            settings,
            resources: self.resources()?,
        })
    }
    /// Importação atômica e validada: tudo ou nada.
    pub fn import_backup(&mut self, json: &str) -> R<()> {
        let b: Backup = serde_json::from_str(json).map_err(|e| DbError(format!("backup inválido: {e}")))?;
        if b.schema > BACKUP_SCHEMA {
            return Err(DbError(format!("backup de versão mais nova ({})", b.schema)));
        }
        if b.app != crate::brand::NAME {
            return Err(DbError("backup de outro aplicativo".into()));
        }
        let tx = self.conn.transaction()?;
        for m in &b.inventory {
            tx.execute(
                "INSERT OR REPLACE INTO inventory(id,species,json,notes,available,updated_ms) VALUES(?1,?2,?3,?4,?5,?6)",
                params![m.id, crate::data::to_id(&m.set.species), serde_json::to_string(m)?, m.notes, m.available as i32, now_ms() as i64],
            )?;
        }
        for (t, vs) in &b.teams {
            tx.execute(
                "INSERT OR REPLACE INTO teams(id,name,format,current_version,updated_ms,deleted) VALUES(?1,?2,?3,?4,?5,0)",
                params![t.id, t.name, t.format, t.version, t.updated_ms as i64],
            )?;
            for v in vs {
                tx.execute(
                    "INSERT OR REPLACE INTO team_versions(team_id,version,json,note,created_ms) VALUES(?1,?2,?3,?4,?5)",
                    params![t.id, v.version, serde_json::to_string(&v.members)?, v.note, v.created_ms as i64],
                )?;
            }
        }
        for h in &b.history {
            tx.execute(
                "INSERT OR REPLACE INTO history(id,session_id,format,team_id,result,opponents,archetype,created_ms) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
                params![h.id, h.session_id, h.format, h.team_id, h.result, serde_json::to_string(&h.opponents)?, h.archetype, h.created_ms as i64],
            )?;
        }
        for (k, v) in &b.settings {
            tx.execute("INSERT OR REPLACE INTO settings(key,value) VALUES(?1,?2)", [k, v])?;
        }
        for r in &b.resources {
            tx.execute("INSERT OR REPLACE INTO resources(id,name,quantity,kind) VALUES(?1,?2,?3,?4)", params![r.id, r.name, r.quantity, r.kind])?;
        }
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::battle::tests::set;
    use crate::data::Ruleset;
    use crate::model::Stats;
    use crate::session::{SessionManager, TeamSnapshot};

    fn mon(sp: &str) -> InventoryMon {
        InventoryMon {
            id: String::new(),
            set: set(sp, "x", None, "serious", Stats::default(), &["protect"]),
            notes: "teste".into(),
            available: true,
            resources_needed: vec![],
        }
    }

    #[test]
    fn migrations_and_inventory() {
        let db = Db::open(":memory:").unwrap();
        assert_eq!(db.schema_version().unwrap(), MIGRATIONS.len() as u32);
        let a = db.inventory_upsert(&mon("garchomp")).unwrap();
        db.inventory_upsert(&mon("garchomp")).unwrap();
        db.inventory_upsert(&mon("incineroar")).unwrap();
        assert_eq!(db.inventory_list(&InventoryFilter { species: Some("Garchomp".into()), ..Default::default() }).unwrap().len(), 2);
        assert_eq!(db.inventory_duplicates().unwrap().len(), 1);
        assert!(db.inventory_delete(&a).unwrap());
        assert_eq!(db.inventory_list(&InventoryFilter::default()).unwrap().len(), 2);
    }

    #[test]
    fn team_versions_restore_and_session_isolation() {
        let mut db = Db::open(":memory:").unwrap();
        let t = db.team_save(None, "Rain", "doubles", &[set("pelipper", "drizzle", None, "bold", Stats::default(), &["hurricane"])], "inicial").unwrap();
        let mgr = SessionManager::new();
        let (s, _) = mgr.start(Ruleset::builtin_doubles(), "ds", "sha", TeamSnapshot::new(Some(t.id.clone()), t.version, &t.name, t.members.clone())).unwrap();
        db.session_save(&s).unwrap();
        let t2 = db
            .team_save(Some(&t.id), "Rain", "doubles", &[set("pelipper", "drizzle", None, "bold", Stats::default(), &["hurricane", "protect"])], "edição")
            .unwrap();
        assert_eq!(t2.version, 2);
        // Partida histórica preserva snapshot antigo
        assert_eq!(db.session_get(&s.id).unwrap().unwrap().team.sets[0].moves.len(), 1);
        let r = db.team_restore(&t.id, 1).unwrap();
        assert_eq!(r.version, 3);
        assert_eq!(r.members[0].moves.len(), 1);
        assert_eq!(db.team_versions(&t.id).unwrap().len(), 3);
        let d = db.team_duplicate(&t.id, "Rain B").unwrap();
        assert_ne!(d.id, t.id);
        assert!(db.session_recoverable().unwrap().is_some());
    }

    #[test]
    fn backup_roundtrip_and_invalid_import() {
        let mut db = Db::open(":memory:").unwrap();
        db.inventory_upsert(&mon("garchomp")).unwrap();
        db.team_save(None, "A", "singles", &[set("garchomp", "roughskin", None, "jolly", Stats::default(), &["earthquake"])], "").unwrap();
        db.setting_set("theme", "dark").unwrap();
        db.history_add(&HistoryEntry {
            id: "h1".into(),
            session_id: None,
            format: "singles".into(),
            team_id: None,
            result: "win".into(),
            opponents: vec!["incineroar".into()],
            archetype: None,
            created_ms: 1,
        })
        .unwrap();
        let json = serde_json::to_string(&db.export_backup().unwrap()).unwrap();
        let mut db2 = Db::open(":memory:").unwrap();
        db2.import_backup(&json).unwrap();
        assert_eq!(db2.team_list().unwrap().len(), 1);
        assert_eq!(db2.setting_get("theme").unwrap().as_deref(), Some("dark"));
        assert_eq!(db2.history_list(10).unwrap().len(), 1);
        assert!(db2.import_backup("{\"schema\": 99}").is_err());
        assert!(db2.import_backup("lixo").is_err());
        assert_eq!(db2.team_list().unwrap().len(), 1, "importação inválida não altera dados");
    }

    #[test]
    fn file_db_persists_across_reopen() {
        let dir = std::env::temp_dir().join(format!("sybero-test-{}", now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("t.db");
        {
            let db = Db::open(p.to_str().unwrap()).unwrap();
            db.setting_set("k", "v").unwrap();
        }
        let db = Db::open(p.to_str().unwrap()).unwrap();
        assert_eq!(db.setting_get("k").unwrap().as_deref(), Some("v"));
        drop(db);
        let _ = std::fs::remove_dir_all(dir);
    }
}
