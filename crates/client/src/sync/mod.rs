//! Keeping a map's state the same on the user's PCs, through a store of named objects (`model::Cloud`).
//!
//! Each PC writes one object per map, `m-<key>.<device>.json`, holding all it knows (the others' merged in), and only
//! it writes it; it reads the others' and merges them in. So two PCs never write the same object, and what one has
//! that the store lacks comes back with its next round. No GPUI: where a map's state lives while it is held is the
//! caller's, who merges through the closure it gives `cycle`.

mod cursor;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use model::{Cloud, Failure, Object, Ref};
use sha2::{Digest, Sha256};

pub use self::cursor::Cursor;
use self::cursor::Skipped;
use crate::{
    map::state::{Replica, Unread},
    storage::{Stored, hex},
};

/// The most a document may weigh to be read: it is bytes of a file another PC wrote.
const MAX_DOCUMENT: u64 = 32 << 20;
/// What a skipped document was read by: a newer build may read what this one cannot.
const BUILD: &str = env!("CARGO_PKG_VERSION");

/// What a round did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Maps that took in documents.
    pub merged: usize,
    /// Documents this PC wrote.
    pub pushed: usize,
    /// Documents of a newer format than this build reads: left as they are.
    pub newer: usize,
    pub damaged: usize,
    /// Maps whose merge failed here; the round went on.
    pub failed: usize,
    /// What the store holds of the maps' documents, in bytes, as this round leaves it.
    pub stored: u64,
}

/// Where a round is: the map it is at, of those it goes through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub done: usize,
    pub of: usize,
}

/// A map's name in the store: the same on every PC, whatever the folder is called.
pub fn key(map: &Ref) -> String {
    hex(&Sha256::digest(map.to_string().as_bytes())[..16])
}

fn object_name(key: &str, device: &str) -> String {
    format!("m-{key}.{device}.json")
}

/// The map's key and the PC that wrote it.
fn parse_name(name: &str) -> Option<(&str, &str)> {
    let (key, device) = name.strip_prefix("m-")?.strip_suffix(".json")?.split_once('.')?;
    let hexed = |text: &str, len: usize| text.len() == len && text.bytes().all(|byte| byte.is_ascii_hexdigit());
    (hexed(key, 32) && hexed(device, 8)).then_some((key, device))
}

/// What a map's documents in the store gave this round.
#[derive(Default)]
struct Pulled {
    /// Their objects, and what they say.
    objects: Vec<Object>,
    replicas: Vec<Replica>,
    /// This PC's own document is of a newer format: it is not written over.
    own_newer: bool,
}

/// One round: every document of every map here or in the store, merged by `merge` (given the map, the documents new
/// since the last round and where the round is, it answers what this PC then holds of it), and this PC's own written when
/// it changed. `local` names the maps this PC has something of. A store that cannot be reached ends the round.
pub async fn cycle(
    cloud: &dyn Cloud,
    cursor: &mut Stored<Cursor>,
    local: &[Ref],
    mut merge: impl AsyncFnMut(Ref, Vec<Replica>, Step) -> anyhow::Result<Replica>,
) -> Result<Report, Failure> {
    let listing = cloud.list().await?;
    let device = cursor.device.clone();
    let mut maps: BTreeMap<String, Option<Ref>> = local.iter().map(|id| (key(id), Some(id.clone()))).collect();
    let mut report = Report::default();
    for (key, object) in listing.iter().filter_map(|object| Some((parse_name(&object.name)?.0, object))) {
        maps.entry(key.to_owned()).or_default();
        report.stored += object.size;
    }
    let of = maps.len();
    for (done, (key, known)) in maps.into_iter().enumerate() {
        let Pulled { objects, replicas, own_newer } = pull(cloud, &listing, &key, &device, cursor, &mut report).await?;
        // A map only the store has is named by what it says of itself.
        let Some(id) = known.or_else(|| replicas.iter().find_map(Replica::map)) else { continue };
        let taken = !replicas.is_empty();
        let ours = match merge(id, replicas, Step { done, of }).await {
            Ok(ours) => ours,
            Err(e) => {
                log::warn!("a map's documents not merged: {e:#}");
                report.failed += 1;
                continue;
            }
        };
        // Written to disk by now: these are taken in for good.
        cursor.edit(|cursor| cursor.seen.extend(objects.into_iter().map(|object| (object.handle, object.checksum))));
        report.merged += usize::from(taken);
        if !own_newer {
            push(cloud, &listing, &key, &device, cursor, &ours, &mut report).await?;
        }
    }
    Ok(report)
}

/// The documents of the map `key`, this PC's included (an older build's, or a repeated one, may hold what it lacks),
/// that changed since they were last merged.
async fn pull(
    cloud: &dyn Cloud,
    listing: &[Object],
    key: &str,
    device: &str,
    cursor: &mut Stored<Cursor>,
    report: &mut Report,
) -> Result<Pulled, Failure> {
    let mut pulled = Pulled::default();
    let mut skipped = Vec::new();
    for object in listing.iter().filter(|object| parse_name(&object.name).is_some_and(|(of, _)| of == key)) {
        if cursor.seen.get(&object.handle) == Some(&object.checksum) {
            continue;
        }
        let own = parse_name(&object.name).is_some_and(|(_, by)| by == device);
        let skip = Skipped { checksum: object.checksum.clone(), build: BUILD.to_owned(), newer: false };
        let rejected = match cursor.skipped.get(&object.handle) {
            Some(before) if before.checksum == skip.checksum && before.build == skip.build => Some(before.newer),
            _ if object.size > MAX_DOCUMENT => Some(false),
            _ => match Replica::parse(&cloud.get(&object.handle).await?) {
                Ok(replica) if replica.map().is_some_and(|map| self::key(&map) == key) => {
                    pulled.objects.push(object.clone());
                    pulled.replicas.push(replica);
                    None
                }
                Ok(_) => Some(false),
                Err(Unread::Newer) => Some(true),
                Err(Unread::Damaged(why)) => {
                    log::warn!("a document of the store not read: {why}");
                    Some(false)
                }
            },
        };
        let Some(newer) = rejected else { continue };
        match newer {
            true => report.newer += 1,
            false => report.damaged += 1,
        }
        pulled.own_newer |= own && newer;
        skipped.push((object.handle.clone(), Skipped { newer, ..skip }));
    }
    if !skipped.is_empty() {
        cursor.edit(|cursor| cursor.skipped.extend(skipped));
    }
    Ok(pulled)
}

/// This PC's document of the map `key`, written unless the store already has these bytes from it.
async fn push(
    cloud: &dyn Cloud,
    listing: &[Object],
    key: &str,
    device: &str,
    cursor: &mut Stored<Cursor>,
    ours: &Replica,
    report: &mut Report,
) -> Result<(), Failure> {
    let name = object_name(key, device);
    let own: Vec<&Object> = listing.iter().filter(|object| object.name == name).collect();
    let bytes = ours.bytes();
    let digest = hex(&Sha256::digest(&bytes));
    if !own.is_empty() && cursor.pushed.get(key) == Some(&digest) {
        return Ok(());
    }
    let written = cloud.put(&name, bytes, own.first().map(|object| object.handle.as_str())).await?;
    // A name made twice, by a write whose answer was lost: their documents were merged, one stays.
    let mut replaced = own.first().map_or(0, |object| object.size);
    for extra in own.iter().skip(1) {
        match cloud.delete(&extra.handle).await {
            Ok(()) => replaced += extra.size,
            Err(e) => log::warn!("a repeated object of the store not removed: {e}"),
        }
    }
    report.pushed += 1;
    report.stored = report.stored.saturating_sub(replaced) + written.size;
    // What was just written is not read back as another PC's.
    cursor.edit(|cursor| {
        cursor.pushed.insert(key.to_owned(), digest);
        cursor.seen.insert(written.handle.clone(), written.checksum.clone());
    });
    Ok(())
}
