//! Sending files between machines over the link.
//!
//! A file goes as `FileOffer`, then base64 `FileChunk`s, then `FileDone`.
//! The receiver acknowledges what it has written; the sender keeps at most a
//! few chunks in flight so keyboard and mouse events never queue behind a
//! large file. Received files go to `Downloads\DeskBridge`.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine;

use crate::protocol::{Message, FILE_CHUNK_BYTES};

/// Chunks the sender may have in flight before waiting for an ack.
const WINDOW_CHUNKS: u64 = 4;
/// Give up when the receiver stops acknowledging.
const ACK_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, PartialEq)]
pub enum TransferState {
    Running,
    Done,
    Failed(String),
}

/// Progress of one file, for the UI.
#[derive(Debug, Clone)]
pub struct Progress {
    pub id: u64,
    /// Fingerprint of the other machine.
    pub peer: String,
    pub name: String,
    pub incoming: bool,
    pub done: u64,
    pub total: u64,
    pub state: TransferState,
    /// Where a received file was saved.
    pub path: Option<PathBuf>,
}

/// A file to send: where it is, and its name on the other side.
#[derive(Debug, Clone)]
pub struct Item {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
}

/// Expands files and folders into the files to send. Folder contents keep
/// their relative paths (`folder/sub/file.txt`).
pub fn expand(paths: &[PathBuf]) -> Vec<Item> {
    fn walk(path: &Path, name: String, out: &mut Vec<Item>) {
        let Ok(meta) = fs::metadata(path) else { return };
        if meta.is_dir() {
            let Ok(entries) = fs::read_dir(path) else {
                return;
            };
            let mut entries: Vec<_> = entries.flatten().collect();
            entries.sort_by_key(|e| e.file_name());
            for e in entries {
                let child = format!("{name}/{}", e.file_name().to_string_lossy());
                walk(&e.path(), child, out);
            }
        } else if meta.is_file() {
            out.push(Item {
                path: path.to_path_buf(),
                name,
                size: meta.len(),
            });
        }
    }
    let mut out = Vec::new();
    for p in paths {
        if let Some(n) = p.file_name() {
            walk(p, n.to_string_lossy().into_owned(), &mut out);
        }
    }
    out
}

/// Requests from Explorer's "Send to" menu: a second copy of DeskBridge
/// writes one here and exits; the running copy picks it up.
#[derive(Debug, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct Queued {
    pub fingerprint: String,
    pub paths: Vec<PathBuf>,
}

pub fn outbox() -> PathBuf {
    crate::identity::data_dir().join("outbox")
}

pub fn queue(dir: &Path, q: &Queued) -> anyhow::Result<()> {
    fs::create_dir_all(dir)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let tmp = dir.join(format!("{stamp}-{}.tmp", std::process::id()));
    fs::write(&tmp, serde_json::to_vec(q)?)?;
    // Renamed into place so the reader never sees half a file.
    fs::rename(&tmp, tmp.with_extension("json"))?;
    Ok(())
}

/// Takes (and deletes) every queued request, oldest first.
pub fn take_queued(dir: &Path) -> Vec<Queued> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect();
    files.sort();
    files
        .into_iter()
        .filter_map(|p| {
            let q = fs::read(&p)
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok());
            let _ = fs::remove_file(&p);
            q
        })
        .collect()
}

pub fn total_size(items: &[Item]) -> u64 {
    items.iter().map(|i| i.size).sum()
}

/// Where received files go.
pub fn inbox() -> PathBuf {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    home.join("Downloads").join("DeskBridge")
}

/// Makes one path component safe for Windows file systems.
fn clean_component(s: &str) -> Option<String> {
    let cleaned: String = s
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '\\' | '|' | '?' | '*' => '_',
            c if (c as u32) < 32 => '_',
            c => c,
        })
        .collect();
    let cleaned = cleaned.trim_end_matches(['.', ' ']).trim().to_string();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        None
    } else {
        Some(cleaned)
    }
}

/// Splits a received name (`a/b/c.txt`) into safe components.
pub fn clean_name(name: &str) -> Vec<String> {
    name.split(['/', '\\'])
        .filter_map(clean_component)
        .collect()
}

/// `name`, or `name (2)`, `name (3)`... whichever does not exist in `dir`.
fn unique(dir: &Path, name: &str) -> String {
    if !dir.join(name).exists() {
        return name.to_string();
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    (2..)
        .map(|n| format!("{stem} ({n}){ext}"))
        .find(|n| !dir.join(n).exists())
        .expect("some name is free")
}

pub type SendFn = Arc<dyn Fn(Message) + Send + Sync>;
pub type Report = Arc<dyn Fn(Progress) + Send + Sync>;

struct Outgoing {
    peer: String,
    acked: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
}

struct Incoming {
    peer: String,
    batch: u64,
    name: String,
    size: u64,
    received: u64,
    part: PathBuf,
    target: PathBuf,
    file: File,
}

struct Batch {
    total: u32,
    finished: u32,
    /// Top-level items saved, for the log.
    roots: Vec<PathBuf>,
    /// First name component as sent -> as saved (renamed on clashes).
    renames: HashMap<String, String>,
}

/// All transfers of this machine, owned by the controller thread.
pub struct Transfers {
    next_id: u64,
    out: HashMap<u64, Outgoing>,
    inc: HashMap<(String, u64), Incoming>,
    batches: HashMap<(String, u64), Batch>,
    report: Report,
    /// Where received files go.
    inbox: PathBuf,
}

impl Transfers {
    pub fn new(report: Report, inbox: PathBuf) -> Self {
        // Ids only need to be unique per sender; start from the clock so a
        // restart does not reuse ids a receiver may still hold.
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(1);
        Transfers {
            next_id: seed << 8,
            out: HashMap::new(),
            inc: HashMap::new(),
            batches: HashMap::new(),
            report,
            inbox,
        }
    }

    /// Starts sending `items` to `peer` on a background thread.
    pub fn send(&mut self, peer: &str, items: Vec<Item>, send: SendFn) {
        if items.is_empty() {
            return;
        }
        let batch = self.next_id;
        let batch_total = items.len() as u32;
        let mut jobs = Vec::new();
        for item in items {
            self.next_id += 1;
            let id = self.next_id;
            let acked = Arc::new(AtomicU64::new(0));
            let cancel = Arc::new(AtomicBool::new(false));
            self.out.insert(
                id,
                Outgoing {
                    peer: peer.to_string(),
                    acked: acked.clone(),
                    cancel: cancel.clone(),
                },
            );
            jobs.push((id, item, acked, cancel));
        }
        self.next_id += 1;
        let report = self.report.clone();
        let peer = peer.to_string();
        thread::Builder::new()
            .name("deskbridge-send".into())
            .spawn(move || {
                for (id, item, acked, cancel) in jobs {
                    let p = |done, state| Progress {
                        id,
                        peer: peer.clone(),
                        name: item.name.clone(),
                        incoming: false,
                        done,
                        total: item.size,
                        state,
                        path: Some(item.path.clone()),
                    };
                    send(Message::FileOffer {
                        id,
                        batch,
                        batch_total,
                        name: item.name.clone(),
                        size: item.size,
                        paste: false,
                    });
                    match send_one(id, &item, &send, &acked, &cancel, &|done| {
                        report(p(done, TransferState::Running))
                    }) {
                        Ok(()) => report(p(item.size, TransferState::Done)),
                        Err(e) => {
                            send(Message::FileCancel {
                                id,
                                reason: e.clone(),
                            });
                            report(p(acked.load(Ordering::SeqCst), TransferState::Failed(e)));
                        }
                    }
                }
            })
            .expect("spawning a file sender");
    }

    pub fn cancel(&mut self, id: u64, send_to: impl Fn(&str, Message)) {
        if let Some(o) = self.out.get(&id) {
            o.cancel.store(true, Ordering::SeqCst);
            return;
        }
        let key = self.inc.keys().find(|(_, i)| *i == id).cloned();
        if let Some(key) = key {
            send_to(
                &key.0,
                Message::FileCancel {
                    id,
                    reason: "cancelled by the receiver".into(),
                },
            );
            self.fail_incoming(&key, "cancelled".into());
        }
    }

    /// The link to `peer` dropped: everything with it fails.
    pub fn peer_lost(&mut self, peer: &str) {
        for o in self.out.values().filter(|o| o.peer == peer) {
            o.cancel.store(true, Ordering::SeqCst);
        }
        self.out.retain(|_, o| o.peer != peer);
        let keys: Vec<_> = self.inc.keys().filter(|k| k.0 == peer).cloned().collect();
        for k in keys {
            self.fail_incoming(&k, "connection lost".into());
        }
        self.batches.retain(|k, _| k.0 != peer);
    }

    fn fail_incoming(&mut self, key: &(String, u64), reason: String) {
        if let Some(i) = self.inc.remove(key) {
            drop(i.file);
            let _ = fs::remove_file(&i.part);
            (self.report)(Progress {
                id: key.1,
                peer: key.0.clone(),
                name: i.name,
                incoming: true,
                done: i.received,
                total: i.size,
                state: TransferState::Failed(reason),
                path: None,
            });
            self.batch_step(&(key.0.clone(), i.batch));
        }
    }

    /// Handles a file message from `peer`. When the last file of a batch is
    /// in, returns the top-level files and folders saved.
    pub fn on_message(
        &mut self,
        peer: &str,
        msg: Message,
        mut reply: impl FnMut(Message),
    ) -> Option<Vec<PathBuf>> {
        match msg {
            Message::FileAck { id, received } => {
                if let Some(o) = self.out.get(&id) {
                    o.acked.store(received, Ordering::SeqCst);
                }
            }
            Message::FileCancel { id, reason } => {
                if let Some(o) = self.out.remove(&id) {
                    o.cancel.store(true, Ordering::SeqCst);
                }
                self.fail_incoming(&(peer.to_string(), id), reason);
            }
            Message::FileOffer {
                id,
                batch,
                batch_total,
                name,
                size,
                ..
            } => {
                let key = (peer.to_string(), id);
                let bkey = (peer.to_string(), batch);
                let b = self.batches.entry(bkey.clone()).or_insert(Batch {
                    total: batch_total,
                    finished: 0,
                    roots: Vec::new(),
                    renames: HashMap::new(),
                });
                match open_incoming(&self.inbox, &name, b) {
                    Ok((part, target, file)) => {
                        self.inc.insert(
                            key,
                            Incoming {
                                peer: peer.to_string(),
                                batch,
                                name,
                                size,
                                received: 0,
                                part,
                                target,
                                file,
                            },
                        );
                    }
                    Err(e) => {
                        let reason = format!("cannot save {name}: {e:#}");
                        reply(Message::FileCancel {
                            id,
                            reason: reason.clone(),
                        });
                        (self.report)(Progress {
                            id,
                            peer: peer.to_string(),
                            name,
                            incoming: true,
                            done: 0,
                            total: size,
                            state: TransferState::Failed(reason),
                            path: None,
                        });
                        return self.batch_step(&bkey);
                    }
                }
            }
            Message::FileChunk { id, offset, data } => {
                let key = (peer.to_string(), id);
                let i = self.inc.get_mut(&key)?;
                let result = base64::engine::general_purpose::STANDARD
                    .decode(data.as_bytes())
                    .map_err(anyhow::Error::from)
                    .and_then(|bytes| {
                        anyhow::ensure!(offset == i.received, "chunk out of order");
                        anyhow::ensure!(
                            i.received + bytes.len() as u64 <= i.size,
                            "more data than announced"
                        );
                        i.file.write_all(&bytes)?;
                        i.received += bytes.len() as u64;
                        Ok(())
                    });
                match result {
                    Ok(()) => {
                        reply(Message::FileAck {
                            id,
                            received: i.received,
                        });
                        (self.report)(Progress {
                            id,
                            peer: i.peer.clone(),
                            name: i.name.clone(),
                            incoming: true,
                            done: i.received,
                            total: i.size,
                            state: TransferState::Running,
                            path: None,
                        });
                    }
                    Err(e) => {
                        let reason = format!("{e:#}");
                        reply(Message::FileCancel {
                            id,
                            reason: reason.clone(),
                        });
                        self.fail_incoming(&key, reason);
                    }
                }
            }
            Message::FileDone { id } => {
                let key = (peer.to_string(), id);
                let i = self.inc.remove(&key)?;
                let Incoming {
                    peer: from,
                    batch,
                    name,
                    size,
                    received,
                    part,
                    target,
                    file,
                } = i;
                let result = file.sync_all().map_err(anyhow::Error::from).and_then(|_| {
                    drop(file);
                    anyhow::ensure!(received == size, "file ended early");
                    fs::rename(&part, &target)?;
                    Ok(())
                });
                let state = match &result {
                    Ok(()) => TransferState::Done,
                    Err(e) => {
                        let _ = fs::remove_file(&part);
                        TransferState::Failed(format!("{e:#}"))
                    }
                };
                (self.report)(Progress {
                    id,
                    peer: from.clone(),
                    name,
                    incoming: true,
                    done: received,
                    total: size,
                    state,
                    path: result.is_ok().then_some(target),
                });
                return self.batch_step(&(from, batch));
            }
            _ => {}
        }
        None
    }

    /// Counts a finished file of a batch; returns what was saved when the
    /// batch is complete.
    fn batch_step(&mut self, key: &(String, u64)) -> Option<Vec<PathBuf>> {
        let b = self.batches.get_mut(key)?;
        b.finished += 1;
        if b.finished < b.total {
            return None;
        }
        let b = self.batches.remove(key)?;
        let roots: Vec<PathBuf> = b.roots.into_iter().filter(|p| p.exists()).collect();
        (!roots.is_empty()).then_some(roots)
    }
}

/// Creates the `.part` file for a received name inside the inbox.
fn open_incoming(
    dir: &Path,
    name: &str,
    b: &mut Batch,
) -> anyhow::Result<(PathBuf, PathBuf, File)> {
    let mut parts = clean_name(name);
    anyhow::ensure!(!parts.is_empty(), "empty file name");
    fs::create_dir_all(dir)?;
    // The first component is renamed once per batch on a clash, so all
    // files of a copied folder end up in the same (renamed) folder.
    let first = parts[0].clone();
    let saved_first = match b.renames.get(&first) {
        Some(s) => s.clone(),
        None => {
            let s = unique(dir, &first);
            b.renames.insert(first, s.clone());
            b.roots.push(dir.join(&s));
            s
        }
    };
    parts[0] = saved_first;
    let mut target = dir.to_path_buf();
    for p in &parts {
        target.push(p);
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut part = target.clone().into_os_string();
    part.push(".part");
    let part = PathBuf::from(part);
    let file = File::create(&part)?;
    Ok((part, target, file))
}

fn send_one(
    id: u64,
    item: &Item,
    send: &SendFn,
    acked: &AtomicU64,
    cancel: &AtomicBool,
    progress: &dyn Fn(u64),
) -> Result<(), String> {
    let mut f = File::open(&item.path).map_err(|e| format!("cannot open: {e}"))?;
    let mut buf = vec![0u8; FILE_CHUNK_BYTES];
    let mut offset = 0u64;
    let window = WINDOW_CHUNKS * FILE_CHUNK_BYTES as u64;
    let mut last_report = Instant::now();
    loop {
        // Wait for room in the window.
        let mut waited = Instant::now();
        let mut last_acked = acked.load(Ordering::SeqCst);
        while offset - acked.load(Ordering::SeqCst).min(offset) > window {
            if cancel.load(Ordering::SeqCst) {
                return Err("cancelled".into());
            }
            let a = acked.load(Ordering::SeqCst);
            if a != last_acked {
                last_acked = a;
                waited = Instant::now();
            }
            if waited.elapsed() > ACK_TIMEOUT {
                return Err("the other machine stopped responding".into());
            }
            thread::sleep(Duration::from_millis(3));
        }
        if cancel.load(Ordering::SeqCst) {
            return Err("cancelled".into());
        }
        let n = f.read(&mut buf).map_err(|e| format!("read failed: {e}"))?;
        if n == 0 {
            break;
        }
        send(Message::FileChunk {
            id,
            offset,
            data: base64::engine::general_purpose::STANDARD.encode(&buf[..n]),
        });
        offset += n as u64;
        if last_report.elapsed() > Duration::from_millis(200) {
            progress(acked.load(Ordering::SeqCst));
            last_report = Instant::now();
        }
    }
    if offset != item.size {
        return Err("the file changed while it was being sent".into());
    }
    send(Message::FileDone { id });
    // Wait for the last ack so "done" means received.
    let start = Instant::now();
    while acked.load(Ordering::SeqCst) < offset {
        if cancel.load(Ordering::SeqCst) {
            return Err("cancelled".into());
        }
        if start.elapsed() > ACK_TIMEOUT {
            return Err("the other machine stopped responding".into());
        }
        thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn queued_requests_are_taken_once_in_order() {
        let dir = std::env::temp_dir().join(format!("db-outbox-{}", std::process::id()));
        let a = Queued {
            fingerprint: "AA".into(),
            paths: vec!["C:\\x.txt".into()],
        };
        let b = Queued {
            fingerprint: "BB".into(),
            paths: vec![],
        };
        queue(&dir, &a).unwrap();
        std::thread::sleep(Duration::from_millis(5));
        queue(&dir, &b).unwrap();
        fs::write(dir.join("junk.json"), "not json").unwrap();
        assert_eq!(take_queued(&dir), vec![a, b]);
        assert!(take_queued(&dir).is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn names_are_cleaned() {
        assert_eq!(clean_name("a/b/c.txt"), vec!["a", "b", "c.txt"]);
        assert_eq!(clean_name("../../evil.txt"), vec!["evil.txt"]);
        assert_eq!(clean_name("C:\\x\\y.txt"), vec!["C_", "x", "y.txt"]);
        assert_eq!(clean_name("we?ird*.txt"), vec!["we_ird_.txt"]);
        assert!(clean_name("..").is_empty());
    }

    #[test]
    fn unique_names() {
        let dir = std::env::temp_dir().join(format!("db-uniq-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a.txt"), "x").unwrap();
        fs::write(dir.join("a (2).txt"), "x").unwrap();
        assert_eq!(unique(&dir, "a.txt"), "a (3).txt");
        assert_eq!(unique(&dir, "b.txt"), "b.txt");
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Sends a folder from one `Transfers` to another through channels.
    #[test]
    fn round_trip_folder() {
        let base = std::env::temp_dir().join(format!("db-files-{}", std::process::id()));
        let src = base.join("src").join("folder");
        fs::create_dir_all(src.join("sub")).unwrap();
        let big: Vec<u8> = (0..(FILE_CHUNK_BYTES * 9 + 123)).map(|i| i as u8).collect();
        fs::write(src.join("big.bin"), &big).unwrap();
        fs::write(src.join("sub").join("small.txt"), "hello").unwrap();
        let inbox_dir = base.join("inbox");

        let items = expand(std::slice::from_ref(&src));
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "folder/big.bin");
        assert_eq!(items[1].name, "folder/sub/small.txt");

        let (to_b, from_a) = std::sync::mpsc::channel::<Message>();
        let progress = Arc::new(Mutex::new(Vec::<Progress>::new()));
        let p2 = progress.clone();
        let report: Report = Arc::new(move |p| p2.lock().unwrap().push(p));
        let mut a = Transfers::new(report.clone(), base.join("unused"));
        let mut b = Transfers::new(report, inbox_dir.clone());
        let to_b = Mutex::new(to_b);
        a.send(
            "B",
            items,
            Arc::new(move |m| {
                let _ = to_b.lock().unwrap().send(m);
            }),
        );
        let mut saved = None;
        let deadline = Instant::now() + Duration::from_secs(20);
        while saved.is_none() && Instant::now() < deadline {
            let Ok(m) = from_a.recv_timeout(Duration::from_millis(100)) else {
                continue;
            };
            let mut replies = Vec::new();
            saved = b.on_message("A", m, |r| replies.push(r));
            for r in replies {
                a.on_message("B", r, |_| {});
            }
        }
        let roots = saved.expect("batch completed");
        let dest = inbox_dir.join("folder");
        assert_eq!(roots, vec![dest.clone()]);
        assert_eq!(fs::read(dest.join("big.bin")).unwrap(), big);
        assert_eq!(
            fs::read_to_string(dest.join("sub/small.txt")).unwrap(),
            "hello"
        );
        fs::remove_dir_all(&base).unwrap();
    }
}
