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
    fn snippets_survive_reopening_the_database() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("snippets.db");

        Store::open(&path).unwrap().insert("kept", "body").unwrap();

        let snippets = Store::open(&path).unwrap().list().unwrap();
        assert_eq!(snippets.len(), 1);
        assert_eq!(snippets[0].title, "kept");
    }
}
