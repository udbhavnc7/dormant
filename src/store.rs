use crate::{Project, scan};
use anyhow::{Context, Result, bail};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub struct Store {
    pub db: Connection,
    pub home: PathBuf,
}

impl Store {
    pub fn open() -> Result<Self> {
        let home = if let Some(p) = std::env::var_os("DORMANT_DATA_DIR") {
            PathBuf::from(p)
        } else {
            directories::ProjectDirs::from("", "", "dormant")
                .context("No OS data directory")?
                .data_local_dir()
                .to_owned()
        };
        Self::at(home)
    }
    pub fn at(home: PathBuf) -> Result<Self> {
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&home)?;
        let home = home.canonicalize()?;
        #[cfg(windows)]
        {
            scan::validate_root(&home)
                .context("DORMANT state requires a dedicated non-system directory")?;
            let directory = crate::fs_guard::Dir::open(&home)?;
            if !directory.exists("dormant.sqlite3")? && !directory.entries()?.is_empty() {
                bail!(
                    "State root is not empty and has no DORMANT database; choose a dedicated directory"
                );
            }
            directory.protect()?;
        }
        let db = Connection::open(home.join("dormant.sqlite3"))?;
        db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;
            CREATE TABLE IF NOT EXISTS projects(id TEXT PRIMARY KEY, root TEXT UNIQUE NOT NULL, file_identity TEXT NOT NULL, adapter TEXT NOT NULL DEFAULT 'npm', state TEXT NOT NULL DEFAULT 'awake', last_seen TEXT DEFAULT CURRENT_TIMESTAMP);
            CREATE TABLE IF NOT EXISTS snapshots(id TEXT PRIMARY KEY, project_id TEXT REFERENCES projects(id), state TEXT NOT NULL, manifest_digest TEXT, toolchain TEXT, created_at TEXT DEFAULT CURRENT_TIMESTAMP);
            CREATE TABLE IF NOT EXISTS items(snapshot_id TEXT REFERENCES snapshots(id), relative_path TEXT, private_path TEXT, tree_digest TEXT, bytes INTEGER, phase TEXT);
            CREATE TABLE IF NOT EXISTS operations(id INTEGER PRIMARY KEY, project_id TEXT REFERENCES projects(id), snapshot_id TEXT REFERENCES snapshots(id), kind TEXT, intent TEXT, result TEXT, time TEXT DEFAULT CURRENT_TIMESTAMP);
            CREATE TABLE IF NOT EXISTS rehearsals(snapshot_id TEXT REFERENCES snapshots(id), evidence_digest TEXT, verified_at TEXT, result TEXT);
            CREATE TABLE IF NOT EXISTS snapshot_records(snapshot_id TEXT PRIMARY KEY REFERENCES snapshots(id), document TEXT NOT NULL);
            CREATE UNIQUE INDEX IF NOT EXISTS one_active_snapshot ON snapshots(project_id) WHERE state != 'awake';")?;
        Ok(Self { db, home })
    }
    pub fn add(&self, path: &Path) -> Result<Project> {
        let root = scan::validate_root(path)?;
        if self.home.starts_with(&root) || root.starts_with(&self.home) {
            bail!("Application state must stay outside registered projects");
        }
        for p in self.projects()? {
            if p.root != root && (p.root.starts_with(&root) || root.starts_with(&p.root)) {
                bail!("Registered project roots cannot overlap; choose one explicit root");
            }
        }
        scan::manifests(&root).context("Not a supported single-package npm project")?;
        let identity = scan::identity(&root)?;
        let text = root
            .to_str()
            .context("Non-UTF-8 project roots are unsupported")?;
        self.db.execute(
            "INSERT OR IGNORE INTO projects(id,root,file_identity) VALUES (?1,?2,?3)",
            params![
                format!("p{}", uuid::Uuid::new_v4().simple()),
                text,
                identity
            ],
        )?;
        self.resolve(text)
    }
    pub fn projects(&self) -> Result<Vec<Project>> {
        let mut q = self
            .db
            .prepare("SELECT id, root, file_identity, state FROM projects ORDER BY root")?;
        let rows = q.query_map([], |r| {
            Ok(Project {
                id: r.get(0)?,
                root: PathBuf::from(r.get::<_, String>(1)?),
                identity: r.get(2)?,
                state: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }
    pub fn resolve(&self, name: &str) -> Result<Project> {
        let canonical = Path::new(name).canonicalize().ok();
        let projects = self.projects()?;
        if let Some(exact) = projects
            .iter()
            .find(|p| p.id == name || canonical.as_ref() == Some(&p.root))
        {
            return Ok(exact.clone());
        }
        let matches: Vec<_> = projects
            .into_iter()
            .filter(|p| p.id.starts_with(name) || p.root.file_name().is_some_and(|s| s == name))
            .collect();
        match matches.as_slice() {
            [p] => Ok(p.clone()),
            [] => bail!("No registered project matches {name}"),
            many => bail!(
                "Ambiguous project: {}",
                many.iter()
                    .map(|p| format!("{} {}", p.id, p.root.display()))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    }
    pub fn history(&self, project: Option<&str>) -> Result<Vec<serde_json::Value>> {
        let mut query = self.db.prepare("SELECT kind, intent, result, time FROM operations WHERE (?1 IS NULL OR project_id = ?1) ORDER BY id DESC LIMIT 100")?;
        let rows = query.query_map([project], |r| Ok(serde_json::json!({"kind":r.get::<_,String>(0)?,"intent":r.get::<_,String>(1)?,"result":r.get::<_,Option<String>>(2)?,"time":r.get::<_,String>(3)?})))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    #[serde(skip)]
    pub color_depth: u16,
    #[serde(skip)]
    pub no_color: bool,
    pub version: u8,
    pub theme: String,
    pub splash: String,
    pub motion: String,
    pub glyphs: String,
    pub art: bool,
    pub high_contrast: bool,
    pub fps: u16,
    pub seed: u64,
}
impl Default for Appearance {
    fn default() -> Self {
        Self {
            color_depth: 24,
            no_color: false,
            version: 1,
            theme: "sakura".into(),
            splash: "first-launch".into(),
            motion: "full".into(),
            glyphs: "auto".into(),
            art: true,
            high_contrast: false,
            fps: 24,
            seed: 331,
        }
    }
}
pub struct Config {
    pub appearance: Appearance,
    path: PathBuf,
    original: Option<String>,
    pub warning: Option<String>,
}
impl Config {
    pub fn load() -> Result<Self> {
        let base = std::env::var_os("DORMANT_CONFIG_DIR")
            .map(PathBuf::from)
            .unwrap_or(
                directories::BaseDirs::new()
                    .context("No config directory")?
                    .config_dir()
                    .join("dormant"),
            );
        Self::at(base.join("appearance.toml"))
    }
    pub fn at(path: PathBuf) -> Result<Self> {
        let original = match fs::read_to_string(&path) {
            Ok(s) => Some(s),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        let (appearance, warning) = match original.as_deref().map(toml::from_str::<Appearance>) {
            Some(Ok(mut a)) => {
                a.fps = a.fps.clamp(1, 24);
                let warning = if !crate::scenes::IDS.contains(&a.theme.as_str()) {
                    a.theme = "sakura".into();
                    Some("Saved theme unavailable; using Sakura for this session".into())
                } else {
                    None
                };
                (a, warning)
            }
            Some(Err(e)) => (
                Appearance::default(),
                Some(format!("Invalid appearance config: {e}")),
            ),
            None => (Appearance::default(), None),
        };
        Ok(Self {
            appearance,
            path,
            original,
            warning,
        })
    }
    pub fn save(&mut self) -> Result<()> {
        fn current(path: &Path) -> Result<Option<String>> {
            match fs::read_to_string(path) {
                Ok(s) => Ok(Some(s)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(e.into()),
            }
        }
        let observed = current(&self.path)?;
        if observed != self.original {
            bail!("Config changed in another process; choice is session only");
        }
        let mut value = if let Some(s) = &self.original {
            toml::from_str::<toml::Value>(s)
                .context("Invalid existing config; refusing to replace it")?
        } else {
            toml::Value::Table(Default::default())
        };
        let update = toml::Value::try_from(&self.appearance)?;
        for (key, val) in update.as_table().context("Invalid appearance")? {
            value
                .as_table_mut()
                .context("Invalid config table")?
                .insert(key.clone(), val.clone());
        }
        let text = toml::to_string_pretty(&value)?;
        let parent = self.path.parent().context("No config parent")?;
        fs::create_dir_all(parent)?;
        use fs2::FileExt;
        let lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(parent.join(".appearance.lock"))?;
        lock.try_lock_exclusive()
            .context("Appearance is being saved in another process")?;
        let mut temp = tempfile::NamedTempFile::new_in(parent)?;
        use std::io::Write;
        temp.write_all(text.as_bytes())?;
        temp.as_file().sync_all()?;
        if current(&self.path)? != self.original {
            bail!("Concurrent config edit; Session only");
        }
        temp.persist(&self.path)?;
        self.original = Some(text);
        Ok(())
    }
    pub fn saved_theme(&self) -> String {
        self.original
            .as_deref()
            .and_then(|s| toml::from_str::<Appearance>(s).ok())
            .map(|a| a.theme)
            .unwrap_or_else(|| "sakura".into())
    }
}
