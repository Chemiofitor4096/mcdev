//! Only the local service writes this database. Paths and byte streams stay outside SQLite.
use crate::{project::Project, supervisor::Launch, verify::Verification};
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Serialize, de::DeserializeOwned};
use std::path::Path;

pub trait Record: Serialize + DeserializeOwned {
    const KIND: &'static str;
    fn index(&self) -> (&str, &str, u64);
}
impl Record for Project {
    const KIND: &'static str = "project";
    fn index(&self) -> (&str, &str, u64) {
        (&self.id, &self.id, self.added_at)
    }
}
impl Record for Launch {
    const KIND: &'static str = "launch";
    fn index(&self) -> (&str, &str, u64) {
        (&self.id, &self.project_id, self.started_at)
    }
}
impl Record for Verification {
    const KIND: &'static str = "verification";
    fn index(&self) -> (&str, &str, u64) {
        (&self.id, &self.project_id, self.updated_at)
    }
}

pub struct Store(Connection);
impl Store {
    pub fn open(home: &Path) -> Result<Self> {
        let db = Connection::open(home.join("mcdev.sqlite3"))?;
        db.execute_batch("PRAGMA journal_mode=WAL;
        PRAGMA synchronous=FULL;
        CREATE TABLE IF NOT EXISTS records(
            kind TEXT NOT NULL, id TEXT PRIMARY KEY, project TEXT NOT NULL, ts INTEGER NOT NULL, data TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS recent ON records(kind,project,ts DESC);")?;
        Ok(Self(db))
    }
    pub fn get<T: Record>(&self, id: &str) -> Result<Option<T>> {
        let text: Option<String> = self
            .0
            .query_row(
                "SELECT data FROM records WHERE kind=?1 AND id=?2",
                params![T::KIND, id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(text.map(|s| serde_json::from_str(&s)).transpose()?)
    }
    pub fn save<T: Record>(&self, value: &T) -> Result<()> {
        let (key, project, ts) = value.index();
        self.0.execute(
            "INSERT INTO records(kind,id,project,ts,data) VALUES(?1,?2,?3,?4,?5)
          ON CONFLICT(id) DO UPDATE SET data=excluded.data,ts=excluded.ts",
            params![T::KIND, key, project, ts, serde_json::to_string(value)?],
        )?;
        Ok(())
    }
    pub fn save_all<T: Record>(&self, all: &[T]) -> Result<()> {
        let tx = self.0.unchecked_transaction()?;
        for v in all {
            self.save(v)?
        }
        tx.commit()?;
        Ok(())
    }
    pub fn list<T: Record>(&self, project: Option<&str>, limit: usize) -> Result<Vec<T>> {
        let mut stmt=self.0.prepare("SELECT data FROM records WHERE kind=?1 AND (?2 IS NULL OR project=?2) ORDER BY ts DESC,rowid DESC LIMIT ?3")?;
        let mut out = vec![];
        for row in stmt.query_map(params![T::KIND, project, limit as i64], |row| {
            row.get::<_, String>(0)
        })? {
            out.push(serde_json::from_str(&row?)?);
        }
        Ok(out)
    }
    pub fn active(&self) -> Result<Vec<Launch>> {
        let mut stmt=self.0.prepare("SELECT data FROM records WHERE kind='launch' AND json_extract(data,'$.endedAt') IS NULL")?;
        let mut out = vec![];
        for row in stmt.query_map([], |row| row.get::<_, String>(0))? {
            out.push(serde_json::from_str(&row?)?)
        }
        Ok(out)
    }
    pub fn forget_project(&self, id: &str) -> Result<()> {
        self.0
            .execute("DELETE FROM records WHERE kind='project' AND id=?1", [id])?;
        Ok(())
    }
}
