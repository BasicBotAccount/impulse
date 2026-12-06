use std::{
    fs,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use futures::{FutureExt, executor::block_on, future::BoxFuture};
use model::{Cloud, Failure, FailureKind, Object, Point, Ref};
use sha2::{Digest, Sha256};

use super::*;
use crate::{
    map::state::{PinEdit, Saved, merge_files, tests::id},
    storage::Paths,
};

type Held = Vec<(Object, Vec<u8>)>;

/// A store in memory: names repeat, as in the real one.
#[derive(Clone, Default)]
struct Fake {
    objects: Arc<Mutex<Held>>,
    offline: Arc<Mutex<bool>>,
    puts: Arc<AtomicUsize>,
    gets: Arc<AtomicUsize>,
    made: Arc<AtomicUsize>,
}

impl Fake {
    fn answer<T: Send + 'static>(&self, work: impl FnOnce(&mut Held) -> T) -> BoxFuture<'static, Result<T, Failure>> {
        let result = match *self.offline.lock().unwrap() {
            true => Err(Failure::new(FailureKind::Offline)),
            false => Ok(work(&mut self.objects.lock().unwrap())),
        };
        async move { result }.boxed()
    }
}

impl Cloud for Fake {
    fn list(&self) -> BoxFuture<'static, Result<Vec<Object>, Failure>> {
        self.answer(|objects| objects.iter().map(|(object, _)| object.clone()).collect())
    }

    fn get(&self, handle: &str) -> BoxFuture<'static, Result<Vec<u8>, Failure>> {
        self.gets.fetch_add(1, Ordering::Relaxed);
        let handle = handle.to_owned();
        let found = self.answer(move |objects| objects.iter().find(|(object, _)| object.handle == handle).map(|(_, bytes)| bytes.clone()));
        async move { found.await?.ok_or_else(|| Failure::new(FailureKind::NotFound)) }.boxed()
    }

    fn put(&self, name: &str, bytes: Vec<u8>, replace: Option<&str>) -> BoxFuture<'static, Result<Object, Failure>> {
        self.puts.fetch_add(1, Ordering::Relaxed);
        let (name, replace) = (name.to_owned(), replace.map(str::to_owned));
        let made = self.made.fetch_add(1, Ordering::Relaxed) + 1;
        self.answer(move |objects| {
            let checksum = hex(&Sha256::digest(&bytes));
            let handle = replace.unwrap_or_else(|| format!("h{made}"));
            let object = Object { handle: handle.clone(), name, size: bytes.len() as u64, checksum };
            match objects.iter_mut().find(|(kept, _)| kept.handle == handle) {
                Some(kept) => *kept = (object.clone(), bytes),
                None => objects.push((object.clone(), bytes)),
            }
            object
        })
    }

    fn delete(&self, handle: &str) -> BoxFuture<'static, Result<(), Failure>> {
        let handle = handle.to_owned();
        self.answer(move |objects| objects.retain(|(object, _)| object.handle != handle))
    }

    fn quota(&self) -> BoxFuture<'static, Result<Option<u64>, Failure>> {
        self.answer(|_| None)
    }
}

/// A PC: its own data folder and cursor.
struct Pc {
    dir: std::path::PathBuf,
    paths: Paths,
    cursor: Stored<Cursor>,
    /// What the store held of the documents when the last round ended.
    stored: u64,
    /// The steps the last round reported.
    steps: Vec<Step>,
}

impl Pc {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("impulse-sync-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let paths = Paths::new(dir.clone());
        let cursor = Cursor::open(&paths, "me");
        Self { dir, paths, cursor, stored: 0, steps: Vec::new() }
    }

    /// A round over the maps this PC has, merged into its files.
    fn round(&mut self, cloud: &Fake) -> Result<Report, Failure> {
        let paths = self.paths.clone();
        let local: Vec<Ref> = crate::map::state::known(&paths).into_iter().map(|known| known.id).collect();
        let steps = std::cell::RefCell::new(Vec::new());
        let mut report = block_on(cycle(cloud, &mut self.cursor, &local, async |id, replicas, step| {
            steps.borrow_mut().push(step);
            merge_files(&paths, &id, &replicas)
        }))?;
        // The sizes are the store's business: the reports are compared without them.
        self.stored = std::mem::take(&mut report.stored);
        self.steps = steps.into_inner();
        Ok(report)
    }

    fn state(&self, map: &Ref) -> Saved {
        Saved::load(&self.paths, map, &crate::map::state::tests::map())
    }

    fn bytes(&self, map: &Ref) -> Vec<u8> {
        self.state(map).replica(map).bytes()
    }
}

impl Drop for Pc {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn two_pcs_that_take_rounds_end_with_the_same_map_whoever_made_what() {
    let (cloud, m) = (Fake::default(), id("m"));
    let (mut a, mut b) = (Pc::new("a"), Pc::new("b"));
    let mut saved = a.state(&m);
    saved.toggle_found("p");
    let spring = saved.add_pin(Point { x: 0.1, y: 0.2 }, None, "Spring".to_owned(), None);
    saved.flush();

    assert_eq!(a.round(&cloud).unwrap(), Report { pushed: 1, ..Report::default() });
    let held: u64 = block_on(cloud.list()).unwrap().iter().map(|object| object.size).sum();
    assert!(a.stored > 0 && a.stored == held, "the round says how much the store holds");
    assert_eq!(a.steps, [Step { done: 0, of: 1 }]);
    // B has nothing of the map: it learns it from the store.
    assert_eq!(b.round(&cloud).unwrap(), Report { merged: 1, pushed: 1, ..Report::default() });
    assert!(b.state(&m).found("p") && b.state(&m).my_pins().any(|pin| pin.name == "Spring"));

    let mut saved = b.state(&m);
    saved.toggle_found("q");
    sleep_a_little();
    saved.edit_pin(&spring, PinEdit::Name("Spring 2".to_owned()));
    saved.flush();
    b.round(&cloud).unwrap();
    a.round(&cloud).unwrap();
    assert_eq!(a.bytes(&m), b.bytes(&m));
    assert!(a.state(&m).found("q") && a.state(&m).my_pins().any(|pin| pin.name == "Spring 2"));

    // A wrote after taking B in: B reads that once, and has nothing to add. Then nothing is read or written again.
    assert_eq!(b.round(&cloud).unwrap(), Report { merged: 1, ..Report::default() });
    let puts = cloud.puts.load(Ordering::Relaxed);
    assert_eq!(a.round(&cloud).unwrap(), Report::default());
    assert_eq!(b.round(&cloud).unwrap(), Report::default());
    assert_eq!(cloud.puts.load(Ordering::Relaxed), puts);
}

#[test]
fn a_delete_travels_and_a_store_out_of_reach_ends_the_round_leaving_the_state() {
    let (cloud, m) = (Fake::default(), id("m"));
    let (mut a, mut b) = (Pc::new("del-a"), Pc::new("del-b"));
    let mut saved = a.state(&m);
    let pin = saved.add_pin(Point { x: 0.1, y: 0.2 }, None, "Spring".to_owned(), None);
    saved.flush();
    a.round(&cloud).unwrap();
    b.round(&cloud).unwrap();
    assert_eq!(b.state(&m).my_pins().count(), 1);

    sleep_a_little();
    let mut saved = a.state(&m);
    saved.delete_pin(&pin);
    saved.flush();
    *cloud.offline.lock().unwrap() = true;
    assert_eq!(a.round(&cloud).unwrap_err().kind, FailureKind::Offline);
    *cloud.offline.lock().unwrap() = false;
    a.round(&cloud).unwrap();
    b.round(&cloud).unwrap();
    assert_eq!(b.state(&m).my_pins().count(), 0);
    assert_eq!(a.bytes(&m), b.bytes(&m));
}

#[test]
fn a_document_of_a_newer_format_is_left_and_a_lost_cursor_only_costs_a_round() {
    let (cloud, m) = (Fake::default(), id("m"));
    let (mut a, mut b) = (Pc::new("lost-a"), Pc::new("lost-b"));
    let mut saved = a.state(&m);
    saved.toggle_found("p");
    saved.flush();
    a.round(&cloud).unwrap();
    // Another PC, of a newer build, wrote a document this one cannot read.
    let newer = format!(r#"{{"v":2,"map":"{m}"}}"#);
    let name = object_name(&key(&m), "0123abcd");
    block_on(cloud.put(&name, newer.clone().into_bytes(), None)).unwrap();
    assert_eq!(a.round(&cloud).unwrap().newer, 1);
    assert!(cloud.objects.lock().unwrap().iter().any(|(object, bytes)| object.name == name && *bytes == newer.as_bytes()));

    // Read once: the same bytes are not fetched again by a build that still cannot read them.
    let gets = cloud.gets.load(Ordering::Relaxed);
    assert_eq!(a.round(&cloud).unwrap().newer, 1);
    assert_eq!(cloud.gets.load(Ordering::Relaxed), gets);

    b.round(&cloud).unwrap();
    assert!(b.state(&m).found("p"));
    // A's cursor is gone: it is a new PC to the store, and its old document is just another PC's.
    fs::remove_file(a.paths.sync()).unwrap();
    a.cursor = Cursor::open(&a.paths, "me");
    a.round(&cloud).unwrap();
    assert_eq!(a.bytes(&m), b.bytes(&m));
    assert!(a.state(&m).found("p"));
}

fn sleep_a_little() {
    std::thread::sleep(std::time::Duration::from_millis(3));
}

#[test]
fn names_say_the_map_and_the_pc_and_nothing_else_is_ours() {
    let name = object_name(&key(&id("m")), "0123abcd");
    assert_eq!(parse_name(&name), Some((key(&id("m")).as_str(), "0123abcd")));
    assert_eq!([parse_name("m-x.y.json"), parse_name("notes.json"), parse_name(&name.replace(".json", ".bak"))], [None, None, None]);
    assert_ne!(key(&id("a")), key(&id("b")));
}

#[test]
fn a_newer_build_s_document_of_this_pc_is_not_written_over_and_a_repeated_one_is_merged_first() {
    let (cloud, m) = (Fake::default(), id("m"));
    let mut a = Pc::new("own-a");
    let mut saved = a.state(&m);
    saved.toggle_found("p");
    saved.flush();
    let own = object_name(&key(&m), a.cursor.device());
    // This PC's own document, of a newer format (this build is older than the one that wrote it).
    block_on(cloud.put(&own, format!(r#"{{"v":2,"map":"{m}"}}"#).into_bytes(), None)).unwrap();
    let mut saved = a.state(&m);
    saved.toggle_found("q");
    saved.flush();
    assert_eq!(a.round(&cloud).unwrap(), Report { newer: 1, ..Report::default() });
    assert_eq!(cloud.puts.load(Ordering::Relaxed), 1, "only the test's own write");

    // A document of this PC written twice: what the second holds is merged before one stays.
    let (cloud, mut b) = (Fake::default(), Pc::new("own-b"));
    let mut saved = b.state(&m);
    saved.toggle_found("p");
    saved.flush();
    b.round(&cloud).unwrap();
    let own = object_name(&key(&m), b.cursor.device());
    let other = Pc::new("own-c");
    let mut saved = other.state(&m);
    saved.toggle_found("z");
    saved.flush();
    let extra = other.state(&m).replica(&m).bytes();
    block_on(cloud.put(&own, extra, None)).unwrap();
    saved = b.state(&m);
    saved.toggle_found("r");
    saved.flush();
    b.round(&cloud).unwrap();
    assert_eq!(cloud.objects.lock().unwrap().iter().filter(|(object, _)| object.name == own).count(), 1);
    assert!(b.state(&m).found("z") && b.state(&m).found("r") && b.state(&m).found("p"));
}
