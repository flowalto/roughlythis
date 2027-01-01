//! The only module that writes. One `app.db` registry plus one `product.db` per
//! product, so records from two products can never meet in a query.

mod done;
mod ideas;
mod knowledge;
mod review;
mod roadmap;
mod strategy;

pub use done::*;
pub use ideas::*;
pub use knowledge::*;
pub use review::*;
pub use roadmap::*;
pub use strategy::*;

use crate::error::{Error, Result};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::Duration;

const APP_MIGRATIONS: &[&str] = &[include_str!("app.sql")];
const PRODUCT_MIGRATIONS: &[&str] = &[
    include_str!("product.sql"),
    include_str!("product_002.sql"),
    include_str!("product_003.sql"),
    include_str!("product_004.sql"),
    include_str!("product_005.sql"),
    include_str!("product_006.sql"),
    include_str!("product_007.sql"),
    include_str!("product_008.sql"),
];

pub struct Store {
    root: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductSummary {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: String,
    pub target_id: String,
    pub target_label: String,
    pub role: String,
    pub content: String,
    pub change: Option<serde_json::Value>,
    pub created_at: String,
}

pub fn new_id(prefix: &str) -> String {
    format!("{prefix}_{}", uuid::Uuid::new_v4().simple())
}

fn open(path: &Path, migrations: &[&str]) -> Result<Connection> {
    let mut db = Connection::open(path)?;
    db.busy_timeout(Duration::from_secs(5))?;
    db.pragma_update(None, "journal_mode", "WAL")?;
    db.pragma_update(None, "foreign_keys", true)?;
    let version: usize = db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))? as usize;
    if version > migrations.len() {
        return Err(Error::user("This data was written by a newer version of Roughly This."));
    }
    for (index, sql) in migrations.iter().enumerate().skip(version) {
        let tx = db.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", (index + 1) as i64)?;
        tx.commit()?;
    }
    Ok(db)
}

pub(crate) fn rows<T>(
    db: &Connection,
    sql: &str,
    args: impl rusqlite::Params,
    map: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
) -> Result<Vec<T>> {
    let mut statement = db.prepare_cached(sql)?;
    let found = statement.query_map(args, map)?.collect::<rusqlite::Result<Vec<T>>>()?;
    Ok(found)
}

/// Column holding JSON this app wrote itself.
pub(crate) fn json_col(row: &Row<'_>, column: &str) -> rusqlite::Result<serde_json::Value> {
    let text: String = row.get(column)?;
    Ok(serde_json::from_str(&text).unwrap_or(serde_json::Value::Null))
}

#[derive(Default)]
pub struct Decision<'a> {
    pub target: &'a str,
    pub revision: Option<i64>,
    pub authority: &'a str,
    pub action: &'a str,
    pub before: Option<String>,
    pub after: Option<String>,
    pub reason: &'a str,
}

pub(crate) fn log_decision(db: &Connection, d: Decision<'_>) -> Result<()> {
    db.execute(
        "INSERT INTO decisions (id,target_id,target_revision,authority,action,before,after,reason,created_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
        params![new_id("dec"), d.target, d.revision, d.authority, d.action, d.before, d.after, d.reason],
    )?;
    Ok(())
}

impl Store {
    pub fn new(root: impl Into<PathBuf>) -> Result<Self> {
        let root = root.into();
        std::fs::create_dir_all(root.join("products"))?;
        let store = Store { root };
        for product in store.products()? {
            store.recover_interrupted(&product.id)?;
        }
        Ok(store)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn app_db(&self) -> Result<Connection> {
        open(&self.root.join("app.db"), APP_MIGRATIONS)
    }

    /// Opens a registered product's database. Ids are checked against the registry,
    /// so an id can never be used to reach another path.
    pub fn product_db(&self, product_id: &str) -> Result<Connection> {
        let known: Option<i64> = self
            .app_db()?
            .query_row("SELECT 1 FROM products WHERE id=?1", [product_id], |r| r.get(0))
            .optional()?;
        if known.is_none() {
            return Err(Error::user("That product no longer exists."));
        }
        open(&self.root.join("products").join(product_id).join("product.db"), PRODUCT_MIGRATIONS)
    }

    /// Work that was in flight when the app closed did not finish. Say so rather
    /// than showing a spinner forever.
    fn recover_interrupted(&self, product_id: &str) -> Result<()> {
        let mut db = self.product_db(product_id)?;
        let tx = db.transaction()?;
        tx.execute(
            "UPDATE scans SET status='failed', error='Interrupted when the app closed', finished_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE status='running'",
            [],
        )?;
        tx.execute("UPDATE roadmap_items SET plan_status='failed', error='Drafting was interrupted when the app closed' WHERE plan_status='drafting'", [])?;
        tx.commit()?;
        Ok(())
    }

    pub fn products(&self) -> Result<Vec<ProductSummary>> {
        rows(&self.app_db()?, "SELECT id,name FROM products ORDER BY position", [], |r| {
            Ok(ProductSummary { id: r.get(0)?, name: r.get(1)? })
        })
    }

    pub fn create_product(&self, name: &str, description: &str) -> Result<ProductSummary> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::user("Give the product a name."));
        }
        let id = new_id("prd");
        let dir = self.root.join("products").join(&id);
        std::fs::create_dir_all(&dir)?;
        let db = open(&dir.join("product.db"), PRODUCT_MIGRATIONS)?;
        db.execute(
            "INSERT INTO product (id,name,description,created_at) VALUES (?1,?2,?3,strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
            params![id, name, description.trim()],
        )?;
        // Registered last: a crash above leaves an unlisted folder, not a broken product.
        self.app_db()?.execute(
            "INSERT INTO products (id,name,position,created_at)
             VALUES (?1,?2,(SELECT COALESCE(MAX(position),0)+1 FROM products),strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
            params![id, name],
        )?;
        Ok(ProductSummary { id, name: name.into() })
    }

    pub fn preference(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .app_db()?
            .query_row("SELECT value FROM preferences WHERE key=?1", [key], |r| r.get(0))
            .optional()?)
    }

    pub fn set_preference(&self, key: &str, value: Option<&str>) -> Result<()> {
        let db = self.app_db()?;
        match value {
            Some(value) => db.execute(
                "INSERT INTO preferences (key,value) VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                params![key, value],
            )?,
            None => db.execute("DELETE FROM preferences WHERE key=?1", [key])?,
        };
        Ok(())
    }

    pub fn messages(&self, product_id: &str, target_id: &str) -> Result<Vec<Message>> {
        rows(
            &self.product_db(product_id)?,
            "SELECT * FROM messages WHERE target_id=?1 ORDER BY created_at, rowid",
            [target_id],
            |r| {
                let change: Option<String> = r.get("change")?;
                Ok(Message {
                    id: r.get("id")?,
                    target_id: r.get("target_id")?,
                    target_label: r.get("target_label")?,
                    role: r.get("role")?,
                    content: r.get("content")?,
                    change: change.and_then(|c| serde_json::from_str(&c).ok()),
                    created_at: r.get("created_at")?,
                })
            },
        )
    }

    /// What the founder has said about a record, newest last.
    pub fn said(&self, product_id: &str, about: &str) -> Result<Vec<String>> {
        let messages = self.messages(product_id, about)?;
        let mut said: Vec<String> = messages.into_iter().filter(|m| m.role == "user").map(|m| m.content).rev().take(10).collect();
        said.reverse();
        Ok(said)
    }

    pub fn add_message(
        &self,
        product_id: &str,
        target: (&str, &str),
        role: &str,
        content: &str,
        change: Option<&serde_json::Value>,
    ) -> Result<()> {
        self.product_db(product_id)?.execute(
            "INSERT INTO messages (id,target_id,target_label,role,content,change,created_at)
             VALUES (?1,?2,?3,?4,?5,?6,strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
            params![new_id("msg"), target.0, target.1, role, content, change.map(|c| c.to_string())],
        )?;
        Ok(())
    }
}
