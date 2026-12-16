use std::path::Path;

use rusqlite::Connection;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snippet {
    pub id: i64,
    pub title: String,
    pub body: String,
}

pub struct Store {
    conn: Connection,
}

impl Store {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        Self::init(Connection::open(path)?)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> rusqlite::Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> rusqlite::Result<Self> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS snippets (
                id    INTEGER PRIMARY KEY,
                title TEXT NOT NULL,
                body  TEXT NOT NULL
            );",
        )?;
        Ok(Self { conn })
    }

    pub fn insert(&self, title: &str, body: &str) -> rusqlite::Result<i64> {
        self.conn.execute(
            "INSERT INTO snippets (title, body) VALUES (?1, ?2)",
            (title, body),
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Updates a snippet; fails with `QueryReturnedNoRows` if it no longer exists.
    pub fn update(&self, id: i64, title: &str, body: &str) -> rusqlite::Result<()> {
        let changed = self.conn.execute(
            "UPDATE snippets SET title = ?1, body = ?2 WHERE id = ?3",
            (title, body, id),
        )?;
        if changed == 0 {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        Ok(())
    }

    pub fn delete(&self, id: i64) -> rusqlite::Result<()> {
        self.conn
            .execute("DELETE FROM snippets WHERE id = ?1", [id])?;
        Ok(())
    }

    /// All snippets, ordered by title (case-insensitive) and then creation order.
    pub fn list(&self) -> rusqlite::Result<Vec<Snippet>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, title, body FROM snippets ORDER BY title COLLATE NOCASE, id")?;
        stmt.query_map([], |row| {
            Ok(Snippet {
                id: row.get(0)?,
                title: row.get(1)?,
                body: row.get(2)?,
            })
        })?
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_inserted_snippets_ordered_by_title() {
        let store = Store::open_in_memory().unwrap();
        let b = store.insert("beta", "two\nlines").unwrap();
        let a = store.insert("Alpha", "one").unwrap();

        let snippets = store.list().unwrap();
        assert_eq!(
            snippets.iter().map(|s| s.id).collect::<Vec<_>>(),
            vec![a, b]
        );
        assert_eq!(snippets[1].body, "two\nlines");
    }

    #[test]
    fn updates_and_deletes_snippets() {
        let store = Store::open_in_memory().unwrap();
        let id = store.insert("old", "old body").unwrap();
        let other = store.insert("other", "x").unwrap();

        store.update(id, "new", "new\nbody").unwrap();
        let snippets = store.list().unwrap();
        assert_eq!(snippets[0].title, "new");
        assert_eq!(snippets[0].body, "new\nbody");

        store.delete(id).unwrap();
        let remaining = store.list().unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].id, other);

        assert!(store.update(id, "gone", "").is_err());
    }

    #[test]
    fn snippets_survive_reopening_the_database() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("snippets.db");

        Store::open(&path).unwrap().insert("kept", "body").unwrap();

        let snippets = Store::open(&path).unwrap().list().unwrap();
        assert_eq!(snippets.len(), 1);
        assert_eq!(snippets[0].title, "kept");
    }
}
