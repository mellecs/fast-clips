//! Biblioteca de clips en SQLite.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, Row, params};
use serde::Serialize;

use crate::{cloud::Online, connection::random_token, language, media, t};

#[derive(Debug, Clone, Serialize)]
pub struct Clip {
    pub id: i64,
    #[serde(skip)]
    pub path: PathBuf,
    pub title: String,
    pub game: Option<String>,
    /// Segundos desde 1970.
    pub created_at: i64,
    pub duration: f64,
    pub favorite: bool,
    #[serde(skip)]
    pub token: String,
    #[serde(skip)]
    pub shared: bool,
    /// Enlace público, si está subido a internet.
    pub online: Option<String>,
    /// Dónde está el archivo subido, para poder borrarlo.
    #[serde(skip)]
    pub object: Option<String>,
}

pub struct NewClip<'a> {
    pub path: &'a Path,
    pub game: Option<&'a str>,
    pub created_at: i64,
    pub duration: f64,
}

pub struct Library {
    db: Mutex<Connection>,
}

const COLUMNS: &str =
    "id, path, title, game, created_at, duration, favorite, token, shared, online, object";
const MAX_TEXT: usize = 120;

impl Library {
    pub fn default_path() -> Result<PathBuf> {
        let dirs = directories::ProjectDirs::from("", "", "fast-clip").with_context(|| {
            t!(
                "no se encuentra la carpeta personal del usuario",
                "your home folder was not found"
            )
        })?;
        fs::create_dir_all(dirs.data_dir())?;
        Ok(dirs.data_dir().join("library.db"))
    }

    pub fn open(path: &Path) -> Result<Self> {
        Self::init(
            Connection::open(path)
                .with_context(|| t!("no se puede abrir {}", "cannot open {}", path.display()))?,
        )
    }

    fn init(db: Connection) -> Result<Self> {
        let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        ensure!(
            version <= 2,
            t!(
                "la biblioteca es de una versión más nueva de fast-clip",
                "the library belongs to a newer version of fastclips"
            )
        );
        if version == 0 {
            db.execute_batch(
                "BEGIN;
                 CREATE TABLE clips (
                     id INTEGER PRIMARY KEY AUTOINCREMENT,
                     path TEXT NOT NULL UNIQUE,
                     title TEXT NOT NULL,
                     game TEXT,
                     created_at INTEGER NOT NULL,
                     duration REAL NOT NULL,
                     favorite INTEGER NOT NULL DEFAULT 0,
                     token TEXT NOT NULL UNIQUE,
                     shared INTEGER NOT NULL DEFAULT 0,
                     deleted_at INTEGER
                 );
                 CREATE INDEX clips_by_date ON clips (created_at DESC);
                 PRAGMA user_version = 1;
                 COMMIT;",
            )?;
        }
        if version < 2 {
            db.execute_batch(
                "BEGIN;
                 ALTER TABLE clips ADD COLUMN online TEXT;
                 ALTER TABLE clips ADD COLUMN object TEXT;
                 PRAGMA user_version = 2;
                 COMMIT;",
            )?;
        }
        Ok(Self { db: Mutex::new(db) })
    }

    fn db(&self) -> MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn add(&self, clip: &NewClip) -> Result<i64> {
        let path = clip.path.to_str().with_context(|| {
            t!(
                "ruta con caracteres no válidos",
                "path with invalid characters"
            )
        })?;
        let time = chrono::DateTime::from_timestamp(clip.created_at, 0)
            .with_context(|| t!("fecha no válida", "invalid date"))?;
        let title = time
            .with_timezone(&chrono::Local)
            .format("%H:%M")
            .to_string();
        let title = language::clip_title(&title);
        let db = self.db();
        db.execute(
            "INSERT INTO clips (path, title, game, created_at, duration, token) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![path, title, clip.game.map(clean).filter(|g| !g.is_empty()), clip.created_at, clip.duration, random_token()],
        )?;
        Ok(db.last_insert_rowid())
    }

    /// Clips sin borrar cuyo archivo sigue existiendo, del más nuevo al más antiguo.
    pub fn list(&self) -> Result<Vec<Clip>> {
        let clips = self.query("deleted_at IS NULL ORDER BY created_at DESC, id DESC", [])?;
        Ok(clips.into_iter().filter(|c| c.path.exists()).collect())
    }

    pub fn get(&self, id: i64) -> Result<Option<Clip>> {
        Ok(self.query("id = ?1 AND deleted_at IS NULL", [id])?.pop())
    }

    pub fn shared(&self, token: &str) -> Result<Option<Clip>> {
        Ok(self
            .query("token = ?1 AND shared = 1 AND deleted_at IS NULL", [token])?
            .pop())
    }

    fn query(&self, filter: &str, params: impl rusqlite::Params) -> Result<Vec<Clip>> {
        let db = self.db();
        let mut statement = db.prepare(&format!("SELECT {COLUMNS} FROM clips WHERE {filter}"))?;
        Ok(statement
            .query_map(params, read)?
            .collect::<Result<_, _>>()?)
    }

    pub fn rename(&self, id: i64, title: &str, game: Option<&str>) -> Result<()> {
        let title = clean(title);
        ensure!(
            !title.is_empty(),
            t!(
                "el título no puede estar vacío",
                "the title cannot be empty"
            )
        );
        let game = game.map(clean).filter(|g| !g.is_empty());
        self.change(
            "UPDATE clips SET title = ?2, game = ?3 WHERE id = ?1",
            params![id, title, game],
        )
    }

    pub fn set_favorite(&self, id: i64, on: bool) -> Result<()> {
        self.change(
            "UPDATE clips SET favorite = ?2 WHERE id = ?1",
            params![id, on],
        )
    }

    pub fn share(&self, id: i64) -> Result<()> {
        self.change("UPDATE clips SET shared = 1 WHERE id = ?1", [id])
    }

    /// Apunta dónde está subido, también si se borró mientras subía: así se
    /// retira de internet con el resto.
    pub fn set_online(&self, id: i64, online: Option<&Online>) -> Result<()> {
        self.change(
            "UPDATE clips SET online = ?2, object = ?3 WHERE id = ?1",
            params![id, online.map(|o| &o.url), online.map(|o| &o.object)],
        )
    }

    /// Lo oculta; el archivo se retira después, para poder deshacer.
    pub fn delete(&self, id: i64) -> Result<()> {
        self.change(
            "UPDATE clips SET deleted_at = ?2 WHERE id = ?1",
            params![id, now()],
        )
    }

    pub fn restore(&self, id: i64) -> Result<()> {
        self.change("UPDATE clips SET deleted_at = NULL WHERE id = ?1", [id])
    }

    fn change(&self, sql: &str, params: impl rusqlite::Params) -> Result<()> {
        ensure!(
            self.db().execute(sql, params)? == 1,
            t!("ese clip ya no existe", "that clip no longer exists")
        );
        Ok(())
    }

    /// Retira los clips borrados hace más de `age` segundos. Si `trash` falla con
    /// uno, ese se conserva para volver a intentarlo y se sigue con los demás.
    pub fn purge(&self, age: i64, trash: impl Fn(&Clip) -> Result<()>) -> Result<()> {
        let mut failed = Ok(());
        for clip in self.query("deleted_at <= ?1", [now() - age])? {
            if let Err(e) = trash(&clip) {
                failed = Err(e);
                continue;
            }
            self.db().execute(
                "DELETE FROM clips WHERE id = ?1 AND deleted_at IS NOT NULL",
                [clip.id],
            )?;
        }
        failed
    }

    /// Añade los .mp4 de la carpeta que aún no estén. Devuelve cuántos.
    pub fn import(&self, dir: &Path) -> Result<usize> {
        let known: HashSet<PathBuf> = self.query("1", [])?.into_iter().map(|c| c.path).collect();
        let mut added = 0;
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            if path.extension().is_none_or(|e| e != "mp4") || known.contains(&path) {
                continue;
            }
            // Solo clips propios: la carpeta puede tener también otros vídeos.
            let Some(created_at) = date_in_name(&path) else {
                continue;
            };
            // Un archivo dañado no debe impedir importar los demás.
            let Ok(duration) = media::duration(&path) else {
                continue;
            };
            added += usize::from(
                self.add(&NewClip {
                    path: &path,
                    game: None,
                    created_at,
                    duration,
                })
                .is_ok(),
            );
        }
        Ok(added)
    }
}

/// Fecha de los nombres que pone fast-clip: `Clip_2026-12-23_17-05-54.mp4`.
fn date_in_name(path: &Path) -> Option<i64> {
    let stamp = path
        .file_stem()?
        .to_str()?
        .strip_prefix("Clip_")?
        .get(..19)?;
    let time = chrono::NaiveDateTime::parse_from_str(stamp, "%Y-%m-%d_%H-%M-%S").ok()?;
    Some(
        time.and_local_timezone(chrono::Local)
            .earliest()?
            .timestamp(),
    )
}

fn read(row: &Row) -> rusqlite::Result<Clip> {
    Ok(Clip {
        id: row.get(0)?,
        path: PathBuf::from(row.get::<_, String>(1)?),
        title: language::localized_title(row.get(2)?),
        game: row.get(3)?,
        created_at: row.get(4)?,
        duration: row.get(5)?,
        favorite: row.get(6)?,
        token: row.get(7)?,
        shared: row.get(8)?,
        online: row.get(9)?,
        object: row.get(10)?,
    })
}

fn clean(text: &str) -> String {
    let text: String = text
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_TEXT)
        .collect();
    text.trim().to_owned()
}

fn seconds(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

pub fn now() -> i64 {
    seconds(SystemTime::now())
}

/// Convierte un título en un nombre de archivo válido también en Windows.
pub fn file_name(title: &str) -> String {
    let name: String = title
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    let name = name.trim_matches([' ', '.']);
    if name.is_empty() {
        "clip".into()
    } else {
        name.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Los clips deben existir en disco: este archivo sirve como tal.
    const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml");
    const OTHER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/lib.rs");

    fn library() -> Library {
        Library::init(Connection::open_in_memory().unwrap()).unwrap()
    }

    fn add(library: &Library, path: &str, created_at: i64) -> i64 {
        library
            .add(&NewClip {
                path: Path::new(path),
                game: Some("Juego"),
                created_at,
                duration: 30.0,
            })
            .unwrap()
    }

    #[test]
    fn lists_newest_first_and_hides_missing_files() {
        let library = library();
        let old = add(&library, FILE, 100);
        let new = add(&library, OTHER, 200);
        add(&library, "/no/existe.mp4", 300);
        let ids: Vec<_> = library.list().unwrap().iter().map(|c| c.id).collect();
        assert_eq!(ids, [new, old]);
    }

    #[test]
    fn only_shared_clips_are_reachable_by_token() {
        let library = library();
        let id = add(&library, FILE, 1);
        let token = library.get(id).unwrap().unwrap().token;
        assert!(library.shared(&token).unwrap().is_none());
        library.share(id).unwrap();
        assert_eq!(library.shared(&token).unwrap().unwrap().id, id);
        library.delete(id).unwrap();
        assert!(library.shared(&token).unwrap().is_none());
    }

    #[test]
    fn delete_can_be_undone_until_purged() {
        let library = library();
        let id = add(&library, FILE, 1);
        library.delete(id).unwrap();
        assert!(library.list().unwrap().is_empty());
        library.purge(60, |_| panic!("demasiado pronto")).unwrap();
        library.restore(id).unwrap();
        assert_eq!(library.list().unwrap().len(), 1);

        library.delete(id).unwrap();
        assert!(
            library
                .purge(0, |_| anyhow::bail!("papelera llena"))
                .is_err()
        );
        library.restore(id).unwrap();
        library.delete(id).unwrap();
        library.purge(0, |_| Ok(())).unwrap();
        assert!(library.restore(id).is_err());
    }

    #[test]
    fn remembers_what_is_online() {
        let library = library();
        let id = add(&library, FILE, 1);
        let online = Online {
            url: "https://ver/x.mp4".into(),
            object: "https://s3/clips/x.mp4".into(),
        };
        library.set_online(id, Some(&online)).unwrap();
        let clip = library.get(id).unwrap().unwrap();
        assert_eq!(clip.online.as_deref(), Some("https://ver/x.mp4"));
        assert_eq!(clip.object.as_deref(), Some("https://s3/clips/x.mp4"));
        library.set_online(id, None).unwrap();
        assert!(library.get(id).unwrap().unwrap().online.is_none());
    }

    #[test]
    fn upgrades_a_library_without_losing_clips() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE clips (id INTEGER PRIMARY KEY AUTOINCREMENT, path TEXT NOT NULL UNIQUE,
                 title TEXT NOT NULL, game TEXT, created_at INTEGER NOT NULL, duration REAL NOT NULL,
                 favorite INTEGER NOT NULL DEFAULT 0, token TEXT NOT NULL UNIQUE,
                 shared INTEGER NOT NULL DEFAULT 0, deleted_at INTEGER);
             INSERT INTO clips (path, title, created_at, duration, favorite, token)
                 VALUES ('/a.mp4', 'Ace', 5, 30.0, 1, 'x');
             PRAGMA user_version = 1;",
        )
        .unwrap();
        let clip = Library::init(db).unwrap().get(1).unwrap().unwrap();
        assert_eq!((clip.title.as_str(), clip.favorite), ("Ace", true));
        assert!(clip.online.is_none());
    }

    #[test]
    fn rename_cleans_text() {
        let library = library();
        let id = add(&library, FILE, 1);
        library.rename(id, "  Ace\n en Mirage ", Some(" ")).unwrap();
        let clip = library.get(id).unwrap().unwrap();
        assert_eq!((clip.title.as_str(), clip.game), ("Ace en Mirage", None));
        assert!(library.rename(id, " ", None).is_err());
        assert!(library.rename(99, "x", None).is_err());
    }

    #[test]
    fn reads_the_date_in_our_names() {
        let plain = date_in_name(Path::new("/v/Clip_2026-12-23_17-05-54.mp4"));
        assert!(plain.is_some());
        assert_eq!(
            date_in_name(Path::new("/v/Clip_2026-12-23_17-05-54_2.mp4")),
            plain
        );
        assert_eq!(date_in_name(Path::new("/v/vacaciones.mp4")), None);
    }

    #[test]
    fn file_names_are_safe() {
        assert_eq!(file_name("../a:b?"), "-a-b-");
        assert_eq!(file_name("..."), "clip");
    }
}
