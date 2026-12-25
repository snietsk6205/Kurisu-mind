//! Long-term storage. SQLite in WAL mode with full sync: once a write returns, neither
//! `kill -9` nor a power cut can take it back, and nothing is ever half-written.

use crate::embed::{from_blob, to_blob};
use crate::mood::{Impact, Mood};
use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, Row, params};
use std::collections::HashMap;
use std::path::Path;

pub struct Store {
    db: Connection,
}

#[derive(Debug, Clone)]
pub struct Message {
    pub id: i64,
    pub at: i64,
    pub hers: bool,
    pub text: String,
    pub impact: Impact,
    pub kind: String,
}

#[derive(Debug, Clone, Default)]
pub struct Fact {
    pub id: i64,
    pub topic: String,
    pub text: String,
    pub quote: String,
    pub learned: i64,
    pub importance: f64,
    pub emotion: f64,
    pub superseded_by: Option<i64>,
    pub superseded_at: Option<i64>,
    pub vec: Vec<f32>,
}

#[derive(Debug, Clone, Default)]
pub struct Episode {
    pub id: i64,
    pub at: i64,
    pub gist: String,
    pub feeling: String,
    pub valence: f64,
    pub arousal: f64,
    pub importance: f64,
    pub faded: bool,
    pub vec: Vec<f32>,
}

#[derive(Debug, Clone)]
pub struct SelfMemory {
    pub id: i64,
    pub origin: String,
    pub text: String,
    pub private: bool,
    pub vec: Vec<f32>,
}

/// Something from her own life: a paper she read, a notebook page, a diary entry, a dream,
/// a bet, or news she'd like to tell.
#[derive(Debug, Clone, Default)]
pub struct Item {
    pub id: i64,
    pub at: i64,
    pub kind: String,
    pub title: String,
    pub text: String,
    pub source: String,
    pub private: bool,
    pub told: bool,
    pub vec: Vec<f32>,
}

/// What she thinks about something, and what she thought before.
#[derive(Debug, Clone, Default)]
pub struct View {
    pub id: i64,
    pub topic: String,
    pub text: String,
    pub because: String,
    pub at: i64,
    pub replaced_by: Option<i64>,
}

/// Which kind of memory an access or a link points at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Fact,
    Episode,
}

impl Kind {
    fn key(self) -> &'static str {
        match self {
            Kind::Fact => "fact",
            Kind::Episode => "episode",
        }
    }
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS messages(
  id INTEGER PRIMARY KEY, at INTEGER NOT NULL, hers INTEGER NOT NULL, text TEXT NOT NULL,
  impact TEXT NOT NULL DEFAULT '{}', kind TEXT NOT NULL DEFAULT '',
  digested INTEGER NOT NULL DEFAULT 0, slept INTEGER NOT NULL DEFAULT 0);
CREATE INDEX IF NOT EXISTS messages_todo ON messages(digested, slept);
CREATE TABLE IF NOT EXISTS facts(
  id INTEGER PRIMARY KEY, topic TEXT NOT NULL, text TEXT NOT NULL, quote TEXT NOT NULL,
  message INTEGER REFERENCES messages(id), learned INTEGER NOT NULL,
  importance REAL NOT NULL, emotion REAL NOT NULL,
  superseded_by INTEGER REFERENCES facts(id), superseded_at INTEGER, vec BLOB NOT NULL);
CREATE TABLE IF NOT EXISTS episodes(
  id INTEGER PRIMARY KEY, at INTEGER NOT NULL, gist TEXT NOT NULL, feeling TEXT NOT NULL,
  valence REAL NOT NULL, arousal REAL NOT NULL, importance REAL NOT NULL,
  faded INTEGER NOT NULL DEFAULT 0, vec BLOB NOT NULL);
CREATE TABLE IF NOT EXISTS self_memory(
  id INTEGER PRIMARY KEY, origin TEXT NOT NULL, text TEXT NOT NULL UNIQUE,
  private INTEGER NOT NULL DEFAULT 0, at INTEGER NOT NULL, vec BLOB NOT NULL);
CREATE TABLE IF NOT EXISTS accesses(kind TEXT NOT NULL, ref INTEGER NOT NULL, at INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS accesses_ref ON accesses(kind, ref);
CREATE TABLE IF NOT EXISTS mood(id INTEGER PRIMARY KEY CHECK(id = 1), json TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS thoughts(message INTEGER PRIMARY KEY, json TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS sleeps(id INTEGER PRIMARY KEY, at INTEGER NOT NULL, report TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS life(
  id INTEGER PRIMARY KEY, at INTEGER NOT NULL, kind TEXT NOT NULL, title TEXT NOT NULL, text TEXT NOT NULL,
  source TEXT NOT NULL, private INTEGER NOT NULL, told INTEGER NOT NULL DEFAULT 0, vec BLOB NOT NULL);
CREATE TABLE IF NOT EXISTS views(
  id INTEGER PRIMARY KEY, topic TEXT NOT NULL, text TEXT NOT NULL, because TEXT NOT NULL,
  at INTEGER NOT NULL, replaced_by INTEGER REFERENCES views(id));
CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
PRAGMA user_version = 1;
";

const FACT: &str = "id, topic, text, quote, learned, importance, emotion, superseded_by, superseded_at, vec";

fn fact(r: &Row) -> rusqlite::Result<Fact> {
    Ok(Fact {
        id: r.get(0)?,
        topic: r.get(1)?,
        text: r.get(2)?,
        quote: r.get(3)?,
        learned: r.get(4)?,
        importance: r.get(5)?,
        emotion: r.get(6)?,
        superseded_by: r.get(7)?,
        superseded_at: r.get(8)?,
        vec: from_blob(&r.get::<_, Vec<u8>>(9)?),
    })
}

const MESSAGE: &str = "id, at, hers, text, impact, kind";

fn message(r: &Row) -> rusqlite::Result<Message> {
    Ok(Message {
        id: r.get(0)?,
        at: r.get(1)?,
        hers: r.get(2)?,
        text: r.get(3)?,
        impact: serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or_default(),
        kind: r.get(5)?,
    })
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        Self::init(Connection::open(path).with_context(|| format!("can't open {}", path.display()))?)
    }

    #[cfg(test)]
    pub fn in_memory() -> Self {
        Self::init(Connection::open_in_memory().unwrap()).unwrap()
    }

    fn init(db: Connection) -> Result<Self> {
        db.busy_timeout(std::time::Duration::from_secs(10))?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "FULL")?;
        db.pragma_update(None, "foreign_keys", true)?;
        db.execute_batch(&format!("BEGIN; {SCHEMA} COMMIT;"))?;
        Ok(Self { db })
    }

    pub fn healthy(&self) -> Result<bool> {
        let s: String = self.db.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
        Ok(s == "ok")
    }

    fn rows<T>(&self, sql: &str, p: impl rusqlite::Params, f: fn(&Row) -> rusqlite::Result<T>) -> Result<Vec<T>> {
        Ok(self.db.prepare_cached(sql)?.query_map(p, f)?.collect::<rusqlite::Result<_>>()?)
    }

    // --- messages -----------------------------------------------------------------

    pub fn add_message(&self, at: i64, hers: bool, text: &str) -> Result<i64> {
        // Only what people tell her needs digesting into facts.
        self.db.execute("INSERT INTO messages(at, hers, text, digested) VALUES(?1, ?2, ?3, ?2)", params![at, hers, text])?;
        Ok(self.db.last_insert_rowid())
    }

    pub fn set_impact(&self, id: i64, kind: &str, i: &Impact) -> Result<()> {
        self.db.execute("UPDATE messages SET impact = ?2, kind = ?3 WHERE id = ?1", params![id, serde_json::to_string(i)?, kind])?;
        Ok(())
    }

    pub fn recent(&self, n: usize) -> Result<Vec<Message>> {
        let mut v = self.rows(&format!("SELECT {MESSAGE} FROM messages ORDER BY id DESC LIMIT ?1"), [n], message)?;
        v.reverse();
        Ok(v)
    }

    pub fn undigested(&self) -> Result<Vec<Message>> {
        self.rows(&format!("SELECT {MESSAGE} FROM messages WHERE digested = 0 ORDER BY id"), [], message)
    }

    pub fn awake(&self) -> Result<Vec<Message>> {
        self.rows(&format!("SELECT {MESSAGE} FROM messages WHERE slept = 0 ORDER BY id"), [], message)
    }

    pub fn counts(&self) -> Result<(i64, i64, i64)> {
        Ok(self.db.query_row(
            "SELECT (SELECT count(*) FROM messages), (SELECT count(*) FROM facts WHERE superseded_by IS NULL),
             (SELECT count(*) FROM episodes)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?)
    }

    // --- facts --------------------------------------------------------------------

    pub fn facts(&self) -> Result<Vec<Fact>> {
        self.rows(&format!("SELECT {FACT} FROM facts ORDER BY id"), [], fact)
    }

    /// Store what one message taught her. All of it lands, or none of it.
    pub fn learn(&mut self, message: i64, facts: &[(Fact, Option<i64>)], again: &[i64], at: i64) -> Result<Vec<i64>> {
        let tx = self.db.transaction()?;
        let mut ids = Vec::new();
        for (f, replaces) in facts {
            tx.execute(
                "INSERT INTO facts(topic, text, quote, message, learned, importance, emotion, vec) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
                params![f.topic, f.text, f.quote, message, f.learned, f.importance, f.emotion, to_blob(&f.vec)],
            )?;
            let id = tx.last_insert_rowid();
            tx.execute("INSERT INTO accesses VALUES('fact', ?1, ?2)", params![id, at])?;
            if let Some(old) = replaces {
                tx.execute(
                    "UPDATE facts SET superseded_by = ?1, superseded_at = ?2 WHERE id = ?3 AND superseded_by IS NULL",
                    params![id, f.learned, old],
                )?;
            }
            ids.push(id);
        }
        for id in again {
            tx.execute("INSERT INTO accesses VALUES('fact', ?1, ?2)", params![id, at])?;
        }
        tx.execute("UPDATE messages SET digested = 1 WHERE id = ?1", [message])?;
        tx.commit()?;
        Ok(ids)
    }

    /// Two facts turned out to say the same thing: keep the newer wording.
    pub fn merge(&self, old: i64, new: i64, at: i64) -> Result<()> {
        self.db.execute("UPDATE facts SET superseded_by = ?2, superseded_at = ?3 WHERE id = ?1", params![old, new, at])?;
        Ok(())
    }

    // --- episodes and sleep ---------------------------------------------------------

    pub fn episodes(&self) -> Result<Vec<Episode>> {
        self.rows("SELECT id, at, gist, feeling, valence, arousal, importance, faded, vec FROM episodes ORDER BY id", [], |r| {
            Ok(Episode {
                id: r.get(0)?,
                at: r.get(1)?,
                gist: r.get(2)?,
                feeling: r.get(3)?,
                valence: r.get(4)?,
                arousal: r.get(5)?,
                importance: r.get(6)?,
                faded: r.get(7)?,
                vec: from_blob(&r.get::<_, Vec<u8>>(8)?),
            })
        })
    }

    /// Turn a stretch of chat into one episode, and mark those messages as slept on.
    pub fn consolidate(&mut self, e: &Episode, from: i64, to: i64) -> Result<i64> {
        let tx = self.db.transaction()?;
        tx.execute(
            "INSERT INTO episodes(at, gist, feeling, valence, arousal, importance, vec) VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![e.at, e.gist, e.feeling, e.valence, e.arousal, e.importance, to_blob(&e.vec)],
        )?;
        let id = tx.last_insert_rowid();
        tx.execute("INSERT INTO accesses VALUES('episode', ?1, ?2)", params![id, e.at])?;
        tx.execute("UPDATE messages SET slept = 1 WHERE id BETWEEN ?1 AND ?2", params![from, to])?;
        tx.commit()?;
        Ok(id)
    }

    pub fn fade(&self, id: i64, faded: bool) -> Result<()> {
        self.db.execute("UPDATE episodes SET faded = ?2 WHERE id = ?1", params![id, faded])?;
        Ok(())
    }

    pub fn log_sleep(&self, at: i64, report: &str) -> Result<()> {
        self.db.execute("INSERT INTO sleeps(at, report) VALUES(?1, ?2)", params![at, report])?;
        Ok(())
    }

    pub fn last_sleep(&self) -> Result<Option<i64>> {
        Ok(self.db.query_row("SELECT max(at) FROM sleeps", [], |r| r.get(0))?)
    }

    // --- rehearsal --------------------------------------------------------------------

    pub fn touch(&self, kind: Kind, id: i64, at: i64) -> Result<()> {
        self.db.execute("INSERT INTO accesses VALUES(?1, ?2, ?3)", params![kind.key(), id, at])?;
        Ok(())
    }

    pub fn accesses(&self) -> Result<HashMap<(Kind, i64), Vec<i64>>> {
        let mut out: HashMap<_, Vec<i64>> = HashMap::new();
        for (k, id, at) in self.rows("SELECT kind, ref, at FROM accesses ORDER BY at", [], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?))
        })? {
            let kind = if k == "fact" { Kind::Fact } else { Kind::Episode };
            out.entry((kind, id)).or_default().push(at);
        }
        Ok(out)
    }

    // --- self, mood, thoughts, odds and ends ----------------------------------------------

    pub fn add_self(&self, origin: &str, text: &str, private: bool, at: i64, vec: &[f32]) -> Result<bool> {
        Ok(self.db.execute(
            "INSERT OR IGNORE INTO self_memory(origin, text, private, at, vec) VALUES(?1,?2,?3,?4,?5)",
            params![origin, text, private, at, to_blob(vec)],
        )? == 1)
    }

    pub fn retire_self(&self, origin: &str, keep: &[&str]) -> Result<()> {
        for m in self.selves()?.iter().filter(|m| m.origin == origin && !keep.contains(&m.text.as_str())) {
            self.db.execute("DELETE FROM self_memory WHERE id = ?1", [m.id])?;
        }
        Ok(())
    }

    pub fn selves(&self) -> Result<Vec<SelfMemory>> {
        self.rows("SELECT id, origin, text, private, vec FROM self_memory ORDER BY id", [], |r| {
            Ok(SelfMemory {
                id: r.get(0)?,
                origin: r.get(1)?,
                text: r.get(2)?,
                private: r.get(3)?,
                vec: from_blob(&r.get::<_, Vec<u8>>(4)?),
            })
        })
    }

    pub fn mood(&self) -> Result<Mood> {
        let s: Option<String> = self.db.query_row("SELECT json FROM mood WHERE id = 1", [], |r| r.get(0)).optional()?;
        Ok(s.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default())
    }

    pub fn save_mood(&self, m: &Mood) -> Result<()> {
        self.db.execute("INSERT OR REPLACE INTO mood(id, json) VALUES(1, ?1)", [serde_json::to_string(m)?])?;
        Ok(())
    }

    pub fn save_thought(&self, message: i64, json: &str) -> Result<()> {
        self.db.execute("INSERT OR REPLACE INTO thoughts VALUES(?1, ?2)", params![message, json])?;
        Ok(())
    }

    pub fn last_thought(&self) -> Result<Option<String>> {
        Ok(self.db.query_row("SELECT json FROM thoughts ORDER BY message DESC LIMIT 1", [], |r| r.get(0)).optional()?)
    }

    /// The last `n` things from her own life, oldest first.
    pub fn items(&self, n: usize) -> Result<Vec<Item>> {
        let mut v =
            self.rows("SELECT id, at, kind, title, text, source, private, told, vec FROM life ORDER BY id DESC LIMIT ?1", [n], |r| {
                Ok(Item {
                    id: r.get(0)?,
                    at: r.get(1)?,
                    kind: r.get(2)?,
                    title: r.get(3)?,
                    text: r.get(4)?,
                    source: r.get(5)?,
                    private: r.get(6)?,
                    told: r.get(7)?,
                    vec: from_blob(&r.get::<_, Vec<u8>>(8)?),
                })
            })?;
        v.reverse();
        Ok(v)
    }

    pub fn add_item(&self, i: &Item) -> Result<i64> {
        self.db.execute(
            "INSERT INTO life(at, kind, title, text, source, private, vec) VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![i.at, i.kind, i.title, i.text, i.source, i.private, to_blob(&i.vec)],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    pub fn tell(&self, id: i64) -> Result<()> {
        self.db.execute("UPDATE life SET told = 1 WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn views(&self) -> Result<Vec<View>> {
        self.rows("SELECT id, topic, text, because, at, replaced_by FROM views ORDER BY id", [], |r| {
            Ok(View { id: r.get(0)?, topic: r.get(1)?, text: r.get(2)?, because: r.get(3)?, at: r.get(4)?, replaced_by: r.get(5)? })
        })
    }

    /// A new view, and the one it replaces. The old one is kept.
    pub fn add_view(&mut self, v: &View, old: Option<i64>) -> Result<()> {
        let tx = self.db.transaction()?;
        tx.execute("INSERT INTO views(topic, text, because, at) VALUES(?1,?2,?3,?4)", params![v.topic, v.text, v.because, v.at])?;
        let id = tx.last_insert_rowid();
        if let Some(o) = old {
            tx.execute("UPDATE views SET replaced_by = ?1 WHERE id = ?2", params![id, o])?;
        }
        Ok(tx.commit()?)
    }

    pub fn meta(&self, key: &str) -> Result<Option<String>> {
        Ok(self.db.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0)).optional()?)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        self.db.execute("INSERT OR REPLACE INTO meta VALUES(?1, ?2)", params![key, value])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embed::embed;

    fn f(text: &str) -> Fact {
        Fact { topic: "pet".into(), text: text.into(), learned: 10, importance: 0.6, vec: embed(text), ..Fact::default() }
    }

    #[test]
    fn a_new_fact_replaces_the_old_and_keeps_it() {
        let mut s = Store::in_memory();
        let m = s.add_message(1, false, "my cat is Miso").unwrap();
        let old = s.learn(m, &[(f("Sam's cat is called Miso"), None)], &[], 1).unwrap()[0];
        let m = s.add_message(2, false, "she's called Taro now").unwrap();
        let new = s.learn(m, &[(f("Sam's cat is called Taro"), Some(old))], &[], 2).unwrap()[0];
        let all = s.facts().unwrap();
        assert_eq!(all.len(), 2, "nothing is deleted");
        assert_eq!(all[0].superseded_by, Some(new));
        assert_eq!(all[1].superseded_by, None);
        assert!(s.undigested().unwrap().is_empty());
    }

    #[test]
    fn a_failed_save_leaves_no_trace() {
        let mut s = Store::in_memory();
        let m = s.add_message(1, false, "x").unwrap();
        // The second fact points at a fact that breaks a constraint, so the first must vanish too.
        let bad = Fact { importance: f64::NAN, ..f("b") };
        assert!(s.learn(m, &[(f("a"), None), (bad, None)], &[], 1).is_err());
        assert!(s.facts().unwrap().is_empty());
        assert_eq!(s.undigested().unwrap().len(), 1, "the message is still waiting");
    }

    #[test]
    fn mood_survives_reopening() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("m.db");
        Store::open(&p).unwrap().save_mood(&Mood { hurt: 0.7, ..Mood::default() }).unwrap();
        let s = Store::open(&p).unwrap();
        assert_eq!(s.mood().unwrap().hurt, 0.7);
        assert!(s.healthy().unwrap());
    }
}
