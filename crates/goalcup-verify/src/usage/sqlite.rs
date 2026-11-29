//! Session database copies (Crush, Goose: `hints::ThreadDb`) read back out of the record. A copy
//! is a `set` of the database, `-wal` and `-shm` snapshot streams (PRD-01 section 4); the newest
//! set that opens after the WAL checksum repair is read, and only session ids and parent ids leave
//! this file.
//! Vendor page: the SQLite file format page, "WAL format" (header, frame header, checksum).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use rusqlite::config::DbConfig;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags, Row};
use serde_json::Value;
use twox_hash::XxHash3_64;

use super::hints;

/// One file of a copy: its bytes (`None` after a hole) and the size its stream named.
#[derive(Default)]
struct Stream {
    bytes: Option<Vec<u8>>,
    size: Option<u64>,
}

#[derive(Default)]
struct Pair {
    db: Option<Stream>,
    wal: Option<Stream>,
}

/// The database streams of an entry, by copy `set` (boot, n). No `Debug`: file bytes (PRD-17 VR2).
#[derive(Default)]
pub(super) struct Sets {
    /// (boot, sid) to its set and whether it is the `-wal`.
    streams: HashMap<(u64, u64), ((u64, u64), bool)>,
    copies: BTreeMap<(u64, u64), Pair>,
}

impl Sets {
    /// A snapshot stream of a database file; `-shm` and a stream with no `set` are not kept.
    pub(super) fn open(&mut self, key: (u64, u64), meta: &Value) {
        let set = meta["set"].as_str().and_then(|s| s.split_once('.'));
        let set = set.and_then(|(b, n)| Some((b.parse().ok()?, n.parse().ok()?)));
        let name = meta["path"]
            .as_str()
            .and_then(|p| p.rsplit(['/', ':']).next());
        let wal = name.is_some_and(|n| n.ends_with("-wal"));
        let Some(set) = set.filter(|_| wal || name.is_some_and(|n| n.ends_with(".db"))) else {
            return;
        };
        let f = Stream {
            bytes: Some(Vec::new()),
            size: meta["size"].as_u64(),
        };
        let pair = self.copies.entry(set).or_default();
        *(if wal { &mut pair.wal } else { &mut pair.db }) = Some(f);
        self.streams.insert(key, (set, wal));
    }

    fn file(&mut self, key: (u64, u64)) -> Option<&mut Stream> {
        let (set, wal) = *self.streams.get(&key)?;
        let pair = self.copies.get_mut(&set)?;
        (if wal { &mut pair.wal } else { &mut pair.db }).as_mut()
    }

    /// A piece at file offset `off`; one that is not the next breaks the file, and its set.
    pub(super) fn data(&mut self, key: (u64, u64), off: u64, bytes: &[u8]) {
        if let Some(f) = self.file(key) {
            match &mut f.bytes {
                Some(b) if off == b.len() as u64 => b.extend_from_slice(bytes),
                other => *other = None,
            }
        }
    }

    pub(super) fn gap(&mut self, key: (u64, u64)) {
        if let Some(f) = self.file(key) {
            f.bytes = None;
        }
    }

    /// Session id to parent id, as the wire names them, from the newest set that opens; empty
    /// when none does. Only rows with a parent are kept.
    pub(super) fn links(self, spec: &hints::ThreadDb) -> BTreeMap<String, String> {
        let one = |p: &Pair| {
            let (db, wal) = bytes(p)?;
            query(db, &wal, |c| links(c, spec))
        };
        (self.copies.values().rev().find_map(one)).unwrap_or_default()
    }
}

/// The bytes of a file kept whole: no hole, and the size its stream named.
fn whole(f: &Stream) -> Option<&[u8]> {
    (f.bytes.as_deref()).filter(|b| f.size.is_none_or(|s| s == b.len() as u64))
}

/// A copy's database bytes and its repaired WAL (empty when none was copied).
fn bytes(p: &Pair) -> Option<(&[u8], Vec<u8>)> {
    let db = whole(p.db.as_ref()?)?;
    let wal = p
        .wal
        .as_ref()
        .map_or(Some(Vec::new()), |f| repair(whole(f)?))?;
    Some((db, wal))
}

/// What `f` reads from a database and WAL, opened read-only from a private copy.
fn query<T>(db: &[u8], wal: &[u8], f: impl FnOnce(&Connection) -> Option<T>) -> Option<T> {
    // A random name made with `create_new` semantics, so no one can plant it first. Mode 0700
    // (tempfile's default is 0777 less the umask): the copy holds every session of the shared
    // home while it is open.
    let mut b = tempfile::Builder::new();
    b.prefix("goalcup-sqlite-");
    #[cfg(unix)]
    b.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700));
    let dir = b.tempdir().ok()?;
    // Removed on return and on a panic in `f`, after the connection (dropped inside the closure).
    open(dir.path(), db, wal).and_then(|c| f(&c))
}

/// The copy opened read-only, its schema untrusted: a view or trigger the record's author wrote
/// may not reach a function or virtual table SQLite does not call innocuous.
fn open(dir: &Path, db: &[u8], wal: &[u8]) -> Option<Connection> {
    let path = dir.join("state.db");
    std::fs::write(&path, db).ok()?;
    if !wal.is_empty() {
        std::fs::write(dir.join("state.db-wal"), wal).ok()?;
    }
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let c = Connection::open_with_flags(&path, flags).ok()?;
    c.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)
        .ok()?;
    c.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=1")
        .ok()?;
    Some(c)
}

/// The column names of a table; `None` when it is missing.
fn columns(c: &Connection, table: &str) -> Option<HashSet<String>> {
    let st = c.prepare(&format!("SELECT * FROM {table} LIMIT 0")).ok()?;
    let have = st.column_names().map(String::from).collect();
    Some(have)
}

/// The (id, parent) rows of a thread database by `spec`'s columns alone, with a parent, each
/// kept only as [`hints::id`] allows, then named as the wire names it. A missing parent column
/// reads as no parent.
fn links(c: &Connection, spec: &hints::ThreadDb) -> Option<BTreeMap<String, String>> {
    let have = columns(c, spec.table)?;
    let col = |k: &'static str| have.contains(k).then_some(k);
    let sql = format!(
        "SELECT {}, {} FROM {}",
        col(spec.id)?,
        col(spec.parent).unwrap_or("NULL"),
        spec.table
    );
    let named = |s: String| {
        let s = hints::id(&s)?;
        Some(if spec.hash {
            format!("{:016x}", XxHash3_64::oneshot(s.as_bytes()))
        } else {
            s
        })
    };
    let got = all(c, &sql, |r| Ok((text(r, 0)?, text(r, 1)?)))?;
    let pair = |(i, p): (Option<String>, Option<String>)| Some((named(i?)?, named(p?)?));
    Some(got.into_iter().filter_map(pair).collect())
}

fn all<T>(c: &Connection, sql: &str, f: impl FnMut(&Row) -> rusqlite::Result<T>) -> Option<Vec<T>> {
    let mut st = c.prepare(sql).ok()?;
    let got = st
        .query_map([], f)
        .ok()?
        .collect::<Result<Vec<T>, _>>()
        .ok()?;
    Some(got)
}

fn text(r: &Row, i: usize) -> rusqlite::Result<Option<String>> {
    Ok(match r.get_ref(i)? {
        ValueRef::Text(b) => std::str::from_utf8(b).ok().map(str::to_string),
        _ => None,
    })
}

/// The WAL with its header checksum and every valid frame's cumulative checksum recomputed
/// (SQLite file format, WAL format): a mask keeps lengths, so only the checksums break. Frames
/// whose salts differ from the header's are stale and left alone; a partial last frame is cut.
/// `None` when the header is not a WAL header (magic or page size masked).
fn repair(w: &[u8]) -> Option<Vec<u8>> {
    if w.is_empty() {
        return Some(Vec::new());
    }
    let h = w.get(..32)?;
    let hw = |i: usize| word(&h[i..], true);
    // The words are summed big-endian for magic 0x377f0683, little-endian for 0x377f0682.
    let big = match hw(0) {
        0x377f_0682 => false,
        0x377f_0683 => true,
        _ => return None,
    };
    let ps = usize::try_from(hw(8))
        .ok()
        .filter(|p| (512..=65536).contains(p) && p.is_power_of_two())?;
    let frame = 24 + ps;
    let n = (w.len() - 32) / frame;
    let mut out = w[..32 + n * frame].to_vec();
    let mut s = sum((0, 0), &w[..24], big);
    out[24..28].copy_from_slice(&s.0.to_be_bytes());
    out[28..32].copy_from_slice(&s.1.to_be_bytes());
    for f in (0..n).map(|i| 32 + i * frame) {
        if w[f + 8..f + 16] != w[16..24] {
            continue;
        }
        s = sum(sum(s, &w[f..f + 8], big), &w[f + 24..f + frame], big);
        out[f + 16..f + 20].copy_from_slice(&s.0.to_be_bytes());
        out[f + 20..f + 24].copy_from_slice(&s.1.to_be_bytes());
    }
    Some(out)
}

/// The first four bytes of `x` as a word; 0 when there are fewer (the callers pass at least four).
fn word(x: &[u8], big: bool) -> u32 {
    x.first_chunk().map_or(0, |&b| {
        if big {
            u32::from_be_bytes(b)
        } else {
            u32::from_le_bytes(b)
        }
    })
}

/// The WAL checksum over a multiple of 8 bytes, continuing from `(a, b)`.
fn sum((mut a, mut b): (u32, u32), d: &[u8], big: bool) -> (u32, u32) {
    for c in d.as_chunks::<8>().0 {
        a = a.wrapping_add(word(&c[..4], big)).wrapping_add(b);
        b = b.wrapping_add(word(&c[4..], big)).wrapping_add(a);
    }
    (a, b)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_copy_dir_is_unpredictable_private_and_removed() {
        // An empty file is an empty database; the closure sees the copy while it is open.
        let copy = || {
            super::query(&[], &[], |c| {
                let dir = std::path::Path::new(c.path()?).parent()?.to_owned();
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let mode = std::fs::metadata(&dir).ok()?.permissions().mode();
                    assert_eq!(mode & 0o777, 0o700);
                }
                Some(dir)
            })
            .unwrap()
        };
        let (a, b) = (copy(), copy());
        assert_ne!(a, b);
        for d in [&a, &b] {
            let name = d.file_name().unwrap().to_str().unwrap();
            let rand = name.strip_prefix("goalcup-sqlite-").unwrap();
            assert!(rand.len() >= 6, "{name}");
            assert!(!d.exists());
        }
    }
}
