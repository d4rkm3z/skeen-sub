use crate::generate::{
    Input, MAX_NODES, Request, Result, candidate_bytes, parse, read, read_source, valid_id,
};
use crate::source::{Failure, download};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{self, DirBuilder, File, OpenOptions, TryLockError};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const INDEX: &str = "index.json";
const CONFIG: &str = "config.json";
const PREFIX: &str = "skeen-sub-gen-";
const INDEX_PREFIX: &str = ".skeen-sub-index-";
const NAME_LENGTH: usize = 12;
const CHECK_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct SourceState {
    accepted_at_unix: u64,
    stale: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    failure: Option<Failure>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Generation {
    name: String,
    sources: BTreeMap<String, SourceState>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Index {
    version: u8,
    current: Option<Generation>,
    previous: Option<Generation>,
}

struct Store<'a> {
    root: &'a Path,
    index: Index,
    _lock: File,
}

impl<'a> Store<'a> {
    fn open(root: &'a Path, create: bool) -> Result<Self> {
        if create {
            match DirBuilder::new().mode(0o700).create(root) {
                Ok(()) => sync_directory(
                    root.parent()
                        .filter(|path| !path.as_os_str().is_empty())
                        .unwrap_or_else(|| Path::new(".")),
                )
                .map_err(|_| "Could not sync state parent directory.")?,
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(_) => return Err("Could not create state directory."),
            }
        }
        private_directory(root)?;
        let lock_path = root.join("lock");
        if lock_path.symlink_metadata().is_ok() {
            private_file(&lock_path)?;
        }
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(lock_path)
            .map_err(|_| "Could not open state lock.")?;
        lock.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => "State is busy.",
            TryLockError::Error(_) => "Could not lock state.",
        })?;
        let path = root.join(INDEX);
        let index = match path.symlink_metadata() {
            Ok(_) => {
                private_file(&path)?;
                serde_json::from_slice(&read(&path)?).map_err(|_| "State index is invalid.")?
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Index {
                version: 1,
                current: None,
                previous: None,
            },
            Err(_) => return Err("Could not read state index."),
        };
        let store = Self {
            root,
            index,
            _lock: lock,
        };
        store.validate_index()?;
        Ok(store)
    }

    fn validate_index(&self) -> Result<()> {
        let index = &self.index;
        if index.version != 1
            || index.current.is_none() && index.previous.is_some()
            || index
                .current
                .as_ref()
                .zip(index.previous.as_ref())
                .is_some_and(|(current, previous)| current.name == previous.name)
        {
            return Err("State index is invalid.");
        }
        for generation in index.current.iter().chain(index.previous.iter()) {
            if !generation_name(&generation.name)
                || generation.sources.is_empty()
                || generation.sources.len() > 16
                || !generation.sources.keys().all(|id| valid_id(id))
            {
                return Err("State index is invalid.");
            }
            let directory = self.root.join(&generation.name);
            private_directory(&directory)?;
            private_file(&directory.join(CONFIG))?;
            for id in generation.sources.keys() {
                private_file(&directory.join(feed_name(id)))?;
            }
        }
        Ok(())
    }

    fn save(&self) -> Result<()> {
        let mut staged = tempfile::Builder::new()
            .prefix(INDEX_PREFIX)
            .rand_bytes(NAME_LENGTH)
            .tempfile_in(self.root)
            .map_err(|_| "Could not stage state index.")?;
        serde_json::to_writer(&mut staged, &self.index)
            .map_err(|_| "Could not write state index.")?;
        staged
            .as_file()
            .sync_all()
            .map_err(|_| "Could not sync state index.")?;
        staged
            .persist(self.root.join(INDEX))
            .map_err(|_| "Could not replace state index.")?;
        sync_directory(self.root).map_err(|_| "State index replaced, but directory sync failed.")
    }

    fn prune(&self) -> Result<()> {
        let entries = fs::read_dir(self.root).map_err(|_| "Could not list state directory.")?;
        for entry in entries {
            let entry = entry.map_err(|_| "Could not list state directory.")?;
            let file_name = entry.file_name();
            let Some(name) = file_name.to_str() else {
                continue;
            };
            if reserved_name(name, INDEX_PREFIX) {
                if entry.file_type().is_ok_and(|kind| kind.is_file()) {
                    fs::remove_file(entry.path())
                        .map_err(|_| "Could not remove orphan state index.")?;
                }
                continue;
            }
            if !generation_name(name) {
                continue;
            }
            if self
                .index
                .current
                .iter()
                .chain(self.index.previous.iter())
                .any(|item| item.name == name)
            {
                continue;
            }
            let kind = entry
                .file_type()
                .map_err(|_| "Could not inspect orphan generation.")?;
            if kind.is_dir() {
                fs::remove_dir_all(entry.path())
                    .map_err(|_| "Could not remove orphan generation.")?;
            }
        }
        Ok(())
    }
}

fn generation_name(name: &str) -> bool {
    reserved_name(name, PREFIX)
}

fn reserved_name(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix).is_some_and(|suffix| {
        suffix.len() == NAME_LENGTH && suffix.bytes().all(|byte| byte.is_ascii_alphanumeric())
    })
}

fn private_directory(path: &Path) -> Result<()> {
    let metadata = path
        .symlink_metadata()
        .map_err(|_| "State directory is missing.")?;
    if !metadata.is_dir() || metadata.permissions().mode() & 0o077 != 0 {
        return Err("State directory must be private and cannot be a symbolic link.");
    }
    Ok(())
}

fn private_file(path: &Path) -> Result<()> {
    let metadata = path
        .symlink_metadata()
        .map_err(|_| "State file is missing.")?;
    if !metadata.is_file() || metadata.permissions().mode() & 0o077 != 0 {
        return Err("State file must be private and cannot be a symbolic link.");
    }
    Ok(())
}

fn sync_directory(path: &Path) -> io::Result<()> {
    File::open(path)?.sync_all()
}

fn feed_name(id: &str) -> String {
    format!("{id}.feed")
}

fn write_private(path: &Path, data: &[u8]) -> Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(|_| "Could not stage generation file.")?;
    file.write_all(data)
        .and_then(|()| file.sync_all())
        .map_err(|_| "Could not sync generation file.")
}

fn matches_file(path: &Path, expected: &[u8]) -> Result<bool> {
    let file = File::open(path).map_err(|_| "Could not read accepted generation.")?;
    let mut data = Vec::new();
    file.take(expected.len() as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|_| "Could not read accepted generation.")?;
    Ok(data == expected)
}

fn validate(checker: &Path, config: &Path) -> Result<()> {
    validate_with_timeout(checker, config, CHECK_TIMEOUT)
}

fn validate_with_timeout(checker: &Path, config: &Path, timeout: Duration) -> Result<()> {
    let mut child = Command::new(checker)
        .args(["check", "-c"])
        .arg(config)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Could not start sing-box check.")?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return if status.success() {
                    Ok(())
                } else {
                    Err("sing-box check rejected the candidate.")
                };
            }
            Ok(None) if start.elapsed() < timeout => thread::sleep(Duration::from_millis(20)),
            state => {
                let _ = child.kill();
                let _ = child.wait();
                return if state.is_err() {
                    Err("Could not wait for sing-box check.")
                } else {
                    Err("sing-box check timed out.")
                };
            }
        }
    }
}

pub(crate) fn update(args: &[OsString]) -> Result<Value> {
    let [root, checker, template, group, inputs @ ..] = args else {
        return Err("Invalid update arguments. Run 'skeen-sub --help' for usage.");
    };
    let request = Request::new(Path::new(template), group, inputs)?;
    let mut store = Store::open(Path::new(root), true)?;
    store.prune()?;
    refresh(&mut store, Path::new(checker), &request)
}

fn refresh(store: &mut Store<'_>, checker: &Path, request: &Request<'_>) -> Result<Value> {
    let clock = now()?;
    let mut sources = BTreeMap::new();
    let mut feeds = Vec::new();
    let mut nodes = Vec::new();
    let mut fresh = false;
    let mut same_feeds = store
        .index
        .current
        .as_ref()
        .filter(|generation| generation.sources.len() == request.sources.len())
        .is_some();
    let mut count = 0;
    for (id, input) in &request.sources {
        let cached = store.index.current.as_ref().and_then(|generation| {
            generation
                .sources
                .get(*id)
                .map(|state| (stored_feed(store.root, generation, id), state))
        });
        let fresh_data = match input {
            Input::File(path) => read(path).map_err(|_| Failure::LocalFile),
            Input::Https(path) => download(path, request.ca),
        }
        .and_then(|body| {
            let parsed = parse(id, &body, MAX_NODES).map_err(|_| Failure::InvalidFeed)?;
            Ok((body, parsed))
        });
        let ((body, parsed), source_state) = match fresh_data {
            Ok(data) => {
                if same_feeds {
                    same_feeds = match &cached {
                        Some((path, _)) => {
                            matches_file(path, &data.0)?
                                || read_source(id, path).is_ok_and(|(_, old)| old == data.1)
                        }
                        None => false,
                    };
                }
                fresh = true;
                (
                    data,
                    SourceState {
                        accepted_at_unix: clock,
                        stale: false,
                        failure: None,
                    },
                )
            }
            Err(failure) => {
                let (path, state) =
                    cached.ok_or("A source failed and has no accepted snapshot.")?;
                let data =
                    read_source(id, &path).map_err(|_| "Accepted source snapshot is invalid.")?;
                (
                    data,
                    SourceState {
                        accepted_at_unix: state.accepted_at_unix,
                        stale: true,
                        failure: Some(failure),
                    },
                )
            }
        };
        count += parsed.len();
        if count > MAX_NODES {
            return Err("Too many proxy nodes.");
        }
        sources.insert((*id).to_owned(), source_state);
        feeds.push((*id, body));
        nodes.push(parsed);
    }
    if !fresh {
        let current = store
            .index
            .current
            .as_mut()
            .expect("cache requires a generation");
        // Keep the accepted generation and only mark the attempted sources stale.
        for (id, stale) in sources {
            *current
                .sources
                .get_mut(&id)
                .expect("cache requires an accepted source") = stale;
        }
        store.save()?;
        return Ok(report(&store.index, "kept", clock));
    }
    let bytes = candidate_bytes(&request.render(nodes)?)?;
    if let Some(current) = &mut store.index.current
        && same_feeds
        && matches_file(&store.root.join(&current.name).join(CONFIG), &bytes)?
    {
        current.sources = sources;
        store.save()?;
        return Ok(report(&store.index, "unchanged", clock));
    }
    let scratch = tempfile::Builder::new()
        .prefix(PREFIX)
        .rand_bytes(NAME_LENGTH)
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in(store.root)
        .map_err(|_| "Could not stage generation directory.")?;
    let config = scratch.path().join(CONFIG);
    write_private(&config, &bytes)?;
    validate(checker, &config)?;
    for (id, feed) in feeds {
        write_private(&scratch.path().join(feed_name(id)), &feed)?;
    }
    sync_directory(scratch.path()).map_err(|_| "Could not sync generation directory.")?;
    let name = scratch
        .path()
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| generation_name(name))
        .ok_or("Invalid staged generation name.")?
        .to_owned();
    let _persisted_path = scratch.keep();
    sync_directory(store.root).map_err(|_| "Could not sync state directory.")?;
    store.index.previous = store.index.current.replace(Generation { name, sources });
    store.save()?;
    let mut result = report(&store.index, "published", clock);
    if store.prune().is_err() {
        result["cleanup_pending"] = json!(true);
    }
    Ok(result)
}

fn stored_feed(root: &Path, generation: &Generation, id: &str) -> PathBuf {
    root.join(&generation.name).join(feed_name(id))
}

pub(crate) fn status(args: &[OsString]) -> Result<Value> {
    let [root] = args else {
        return Err("Expected one state directory.");
    };
    let store = Store::open(Path::new(root), false)?;
    Ok(report(&store.index, "status", now()?))
}

pub(crate) fn rollback(args: &[OsString]) -> Result<Value> {
    let [root, checker] = args else {
        return Err("Expected state directory and sing-box binary.");
    };
    let mut store = Store::open(Path::new(root), false)?;
    let previous = store
        .index
        .previous
        .as_ref()
        .ok_or("No previous accepted generation.")?;
    let clock = now()?;
    validate(
        Path::new(checker),
        &store.root.join(&previous.name).join(CONFIG),
    )?;
    std::mem::swap(&mut store.index.current, &mut store.index.previous);
    store.save()?;
    Ok(report(&store.index, "rolled_back", clock))
}

fn report(index: &Index, result: &str, clock: u64) -> Value {
    let Some(current) = &index.current else {
        return json!({"result": result, "config": null, "sources": {}});
    };
    let sources: BTreeMap<_, _> = current
        .sources
        .iter()
        .map(|(id, state)| {
            let mut item = json!({
                "status": if state.stale { "stale" } else { "fresh" },
                "age_seconds": clock.saturating_sub(state.accepted_at_unix),
                "accepted_at_unix": state.accepted_at_unix,
            });
            if let Some(failure) = state.failure {
                item["failure"] = json!(failure);
            }
            (id, item)
        })
        .collect();
    json!({"result": result, "config": format!("{}/{CONFIG}", current.name), "sources": sources})
}

fn now() -> Result<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|time| time.as_secs())
        .map_err(|_| "System time precedes the Unix epoch.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validator_timeout_kills_a_stalled_process() {
        let directory = tempfile::tempdir().unwrap();
        let checker = directory.path().join("checker");
        fs::write(&checker, "#!/bin/sh\nexec sleep 3\n").unwrap();
        fs::set_permissions(&checker, fs::Permissions::from_mode(0o700)).unwrap();
        let start = Instant::now();
        let timeout = Duration::from_millis(100);
        assert_eq!(
            validate_with_timeout(&checker, &directory.path().join("config"), timeout),
            Err("sing-box check timed out.")
        );
        assert!(start.elapsed() >= timeout);
        assert!(start.elapsed() < Duration::from_secs(3));
    }
}
