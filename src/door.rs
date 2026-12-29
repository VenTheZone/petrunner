use crate::words::{self, Reply, Said};
use std::fs::{self, File};
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::time::{Duration, Instant};

const MOST: usize = 32;
const HELLO: Duration = Duration::from_secs(5);

#[cfg(unix)]
mod sys {
    use super::wrong;
    use std::fs::{self, File};
    use std::io::{self, Read, Write};
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};

    pub type Stream = UnixStream;
    pub type Listener = UnixListener;
    pub const LEFT: &[&str] = &["door", "key", "key.new"];

    pub fn me() -> u32 {
        unsafe { libc::geteuid() }
    }

    pub fn folder() -> PathBuf {
        let set = |name| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
        if let Some(runtime) = set("XDG_RUNTIME_DIR") { return runtime.join("petrunner"); }
        #[cfg(target_os = "macos")]
        return set("HOME").unwrap_or_else(|| "/var/empty".into()).join(".petrunner");
        #[cfg(not(target_os = "macos"))]
        PathBuf::from(format!("/run/user/{}/petrunner", me()))
    }

    pub fn check(folder: &Path, user: u32) -> Result<(), String> {
        let m = fs::symlink_metadata(folder).map_err(wrong("the door folder"))?;
        if m.is_dir() && m.uid() == user && m.mode() & 0o077 == 0 { Ok(()) } else { Err(format!("the door folder is refused, it is not yours alone: {}", folder.display())) }
    }

    pub fn mine(folder: &Path) -> Result<(), String> { check(folder, me()) }
    pub fn make(folder: &Path) -> Result<(), String> {
        match fs::DirBuilder::new().mode(0o700).create(folder) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => Err(wrong("the door folder")(e)),
            _ => mine(folder),
        }
    }
    pub fn private(options: &mut fs::OpenOptions) -> &mut fs::OpenOptions { options.mode(0o600) }
    pub fn random(into: &mut [u8]) -> io::Result<()> { File::open("/dev/urandom")?.read_exact(into) }
    pub fn listen(folder: &Path, key: &[u8; 32]) -> Result<Listener, String> {
        let new = folder.join("key.new");
        private(File::options().write(true).create_new(true)).open(&new).and_then(|mut f| f.write_all(key)).and_then(|()| fs::rename(&new, folder.join("key"))).map_err(wrong("the key"))?;
        UnixListener::bind(folder.join("door")).map_err(wrong("the door"))
    }
    pub fn end(stream: &Stream) { let _ = stream.shutdown(std::net::Shutdown::Both); }
    pub fn connect(folder: &Path) -> Option<(Stream, Vec<u8>)> {
        let stream = UnixStream::connect(folder.join("door")).ok()?;
        Some((stream, fs::read(folder.join("key")).ok()?))
    }
}
#[cfg(windows)]
#[path = "door_windows.rs"]
mod sys;

use sys::Listener;
pub use sys::{Stream, folder};
#[cfg(unix)]
pub use sys::{check, me};

fn wrong(what: &str) -> impl Fn(std::io::Error) -> String + '_ { move |e| format!("{what}: {}", e.kind()) }

fn hex(bytes: &[u8]) -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() }

pub enum Event {
    Joined { id: u64, from: String, reply: SyncSender<String> },
    Said { id: u64, said: Said },
    Left { id: u64 },
}

pub struct Door { folder: PathBuf, listener: Listener, key: [u8; 32], _lock: File }

impl Door {
    pub fn open(folder: &Path) -> Result<Option<Door>, String> {
        sys::make(folder)?;
        let mut lock = sys::private(File::options().write(true).create(true).truncate(false)).open(folder.join("lock")).map_err(wrong("the lock"))?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(fs::TryLockError::WouldBlock) => return Ok(None),
            Err(fs::TryLockError::Error(e)) => return Err(wrong("the lock")(e)),
        }
        lock.set_len(0).and_then(|()| write!(lock, "{}", std::process::id())).map_err(wrong("the lock"))?;
        for old in sys::LEFT { let _ = fs::remove_file(folder.join(old)); }
        let mut key = [0; 32];
        sys::random(&mut key).map_err(wrong("no random numbers"))?;
        let listener = sys::listen(folder, &key)?;
        Ok(Some(Door { folder: folder.into(), listener, key, _lock: lock }))
    }
    pub fn serve(&self, hear: impl Fn(Event) -> bool + Clone + Send + 'static) -> Result<(), String> {
        let (listener, key) = (self.listener.try_clone().map_err(wrong("the door"))?, hex(&self.key));
        let open = Arc::new(AtomicUsize::new(0));
        std::thread::Builder::new().name("door".into()).spawn(move || {
            for (id, stream) in listener.incoming().enumerate() {
                let Ok(stream) = stream else { std::thread::sleep(Duration::from_millis(100)); continue };
                if open.fetch_add(1, Ordering::SeqCst) >= MOST { open.fetch_sub(1, Ordering::SeqCst); continue; }
                let (open, taken, key, hear) = (open.clone(), open.clone(), key.clone(), hear.clone());
                let attending = std::thread::Builder::new().name("caller".into()).spawn(move || {
                    attend(id as u64, stream, &key, hear);
                    open.fetch_sub(1, Ordering::SeqCst);
                });
                if attending.is_err() { taken.fetch_sub(1, Ordering::SeqCst); }
            }
        }).map_err(wrong("the door"))?;
        Ok(())
    }
}

impl Drop for Door {
    fn drop(&mut self) { for file in sys::LEFT { let _ = fs::remove_file(self.folder.join(file)); } }
}

struct Until(Stream, Option<Instant>);
impl Read for Until {
    fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
        if let Some(end) = self.1 {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() { return Err(std::io::ErrorKind::TimedOut.into()); }
            self.0.set_read_timeout(Some(left))?;
        }
        self.0.read(into)
    }
}

fn attend(id: u64, stream: Stream, key: &str, hear: impl Fn(Event) -> bool) {
    let Ok(mut out) = stream.try_clone() else { return };
    let mut lines = BufReader::new(Until(stream, Some(Instant::now() + HELLO)));
    let Ok(Some(first)) = words::line(&mut lines) else { return };
    let Ok(Some(Said::Hello { v: 1, from, key: said, .. })) = words::read(&first) else { return };
    if said != key || !(from == words::OWN || words::harness(&from)) { return; }
    let stream = lines.get_mut();
    stream.1 = None;
    if stream.0.set_read_timeout(None).and_then(|()| out.set_write_timeout(Some(HELLO))).is_err() { return; }
    let (reply, to_send) = sync_channel::<String>(64);
    let writing = std::thread::Builder::new().name("reply".into()).spawn(move || {
        for line in to_send { if out.write_all(line.as_bytes()).is_err() { break; } }
        sys::end(&out);
    });
    if writing.is_err() || !hear(Event::Joined { id, from, reply }) { return; }
    while let Ok(Some(line)) = words::line(&mut lines) {
        match words::read(&line) {
            Ok(Some(said)) => if !hear(Event::Said { id, said }) { return },
            Ok(None) => {}
            Err(()) => break,
        }
    }
    sys::end(&lines.get_ref().0);
    hear(Event::Left { id });
}

pub struct Knock { pub lines: BufReader<Stream>, pub out: Stream, pub first: Reply }

pub fn knock(folder: &Path, from: &str) -> Result<Option<Knock>, String> { knock_saying(folder, from, "") }

pub fn knock_saying(folder: &Path, from: &str, after: &str) -> Result<Option<Knock>, String> {
    if matches!(fs::symlink_metadata(folder), Err(e) if e.kind() == std::io::ErrorKind::NotFound) { return Ok(None); }
    sys::mine(folder)?;
    let Some((mut out, key)) = sys::connect(folder) else { return Ok(None) };
    let hello = Said::Hello { v: 1, from: from.into(), app: env!("CARGO_PKG_VERSION").into(), key: hex(&key) };
    if out.write_all((words::write(&hello) + after).as_bytes()).and_then(|()| out.set_read_timeout(Some(HELLO))).is_err() { return Ok(None); }
    let mut lines = BufReader::new(out.try_clone().map_err(wrong("the door"))?);
    let Ok(Some(first)) = words::line(&mut lines) else { return Ok(None) };
    let first = serde_json::from_str(&first).map_err(|_| "her answer cannot be understood".to_string())?;
    out.set_read_timeout(None).map_err(wrong("the door"))?;
    Ok(Some(Knock { lines, out, first }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    #[cfg(unix)]
    use std::os::unix::net::UnixStream;
    use std::sync::Barrier;
    use std::sync::mpsc::{Receiver, channel};

    fn place(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("pr-door-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder.join("petrunner")
    }
    fn gone(door: &Path) { fs::remove_dir_all(door.parent().unwrap()).unwrap(); }
    #[cfg(unix)]
    fn mode(path: &Path) -> u32 { fs::metadata(path).unwrap().permissions().mode() & 0o777 }
    #[cfg(unix)]
    fn key_of(door: &Path) -> Vec<u8> { fs::read(door.join("key")).unwrap() }
    #[cfg(unix)]
    fn connect(door: &Path) -> Stream { UnixStream::connect(door.join("door")).unwrap() }
    #[cfg(windows)]
    fn key_of(door: &Path) -> Vec<u8> { sys::test::read(door).1 }
    #[cfg(windows)]
    fn connect(door: &Path) -> Stream { Stream::connect(("127.0.0.1", sys::test::read(door).0)).unwrap() }

    #[cfg(unix)]
    #[test]
    fn only_a_private_folder_of_ones_own() {
        let door = place("folder");
        let held = Door::open(&door).unwrap().expect("free");
        assert_eq!(mode(&door), 0o700);
        assert!(check(&door, me()).is_ok());
        assert!(check(&door, me() + 1).is_err(), "of another user");
        drop(held);
        for open in [0o701, 0o710, 0o750, 0o707] {
            fs::set_permissions(&door, fs::Permissions::from_mode(open)).unwrap();
            assert!(check(&door, me()).is_err() && Door::open(&door).is_err() && knock(&door, "claude").is_err(), "{open:o}");
        }
        fs::remove_dir_all(&door).unwrap();
        let other = door.with_file_name("elsewhere");
        fs::DirBuilder::new().mode(0o700).create(&other).unwrap();
        std::os::unix::fs::symlink(&other, &door).unwrap();
        assert!(Door::open(&door).is_err(), "a link to a folder");
        fs::remove_file(&door).unwrap();
        fs::write(&door, "").unwrap();
        assert!(Door::open(&door).is_err(), "a file");
        gone(&door);
    }

    #[cfg(windows)]
    #[test]
    fn only_a_private_folder_of_ones_own() {
        let door = place("folder");
        let held = Door::open(&door).unwrap().expect("free");
        assert!(sys::mine(&door).is_ok());
        drop(held);
        let me = sys::test::name().unwrap();
        let other = door.with_file_name("world");
        sys::test::create(&other, &format!("O:{me}D:P(A;OICI;FA;;;{me})(A;OICI;FA;;;WD)")).unwrap();
        assert!(sys::mine(&other).is_err() && Door::open(&other).is_err() && knock(&other, "claude").is_err());
        assert_eq!(fs::read_dir(&other).unwrap().count(), 0, "nothing is put into it");
        fs::remove_dir_all(&door).unwrap();
        let other = door.with_file_name("elsewhere");
        sys::make(&other).unwrap();
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&door).arg(&other).output().is_ok_and(|out| out.status.success());
        if made {
            assert!(Door::open(&door).is_err(), "a junction to a folder");
            fs::remove_dir(&door).unwrap();
        } else {
            eprintln!("NOT TESTED: no junction could be made here");
        }
        fs::write(&door, "").unwrap();
        assert!(Door::open(&door).is_err(), "a file");
        gone(&door);
    }

    #[cfg(windows)]
    #[test]
    fn which_rights_are_the_users_alone() {
        let me = sys::test::name().unwrap();
        let alone = |rights: String| sys::test::judged(&rights);
        for good in [format!("O:{me}D:P(A;OICI;FA;;;{me})(A;OICI;FA;;;SY)"), format!("O:{me}D:(A;;FA;;;{me})(A;;FA;;;BA)(D;;FA;;;WD)")] { assert!(alone(good.clone()), "{good}"); }
        for (bad, why) in [("(A;;FR;;;WD)", "everyone may read"), ("(A;;FR;;;BU)", "the users of this computer"), ("(A;;FA;;;AU)", "all who are logged in"), ("(A;OICIIO;FA;;;CO)", "whoever makes a file")] {
            assert!(!alone(format!("O:{me}D:P(A;OICI;FA;;;{me}){bad}")), "{why}");
        }
        assert!(!alone(format!("O:{me}")), "no list at all, which lets everybody in");
        assert!(!alone(format!("O:SYD:P(A;OICI;FA;;;{me})")), "the system's, not the user's");
    }

    #[cfg(windows)]
    #[test]
    fn a_left_over_port_is_not_knocked_at() {
        let door = place("left");
        let held = Door::open(&door).unwrap().unwrap();
        let stranger = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut left = stranger.local_addr().unwrap().port().to_le_bytes().to_vec();
        left.extend(key_of(&door));
        drop(held);
        fs::write(door.join("door"), &left).unwrap();
        fs::write(door.join("door.new"), "half").unwrap();
        assert!(knock(&door, "claude").unwrap().is_none());
        stranger.set_nonblocking(true).unwrap();
        assert!(stranger.accept().is_err(), "it was not even connected to");
        let held = Door::open(&door).unwrap().expect("what was left does not hold her up");
        assert!(!door.join("door.new").exists());
        assert_ne!(sys::test::read(&door).0, 0);
        drop(held);
        gone(&door);
    }

    #[test]
    fn a_new_key_at_each_start() {
        let door = place("key");
        let held = Door::open(&door).unwrap().unwrap();
        let first = key_of(&door);
        assert_eq!(first.len(), 32);
        #[cfg(unix)]
        assert_eq!(mode(&door.join("key")), 0o600);
        drop(held);
        assert!(!door.join("key").exists() && !door.join("door").exists(), "nothing is left to knock at");
        let held = Door::open(&door).unwrap().unwrap();
        assert_ne!(key_of(&door), first);
        drop(held);
        gone(&door);
    }

    #[test]
    fn of_twenty_at_once_one_gets_it() {
        let door = place("twenty");
        let all = Arc::new(Barrier::new(20));
        let threads: Vec<_> = (0..20).map(|_| { let (door, all) = (door.clone(), all.clone()); std::thread::spawn(move || { all.wait(); Door::open(&door).unwrap() }) }).collect();
        let held: Vec<Door> = threads.into_iter().filter_map(|t| t.join().unwrap()).collect();
        assert_eq!(held.len(), 1);
        assert!(Door::open(&door).unwrap().is_none(), "while it is held");
        drop(held);
        assert!(Door::open(&door).unwrap().is_some());
        gone(&door);
    }

    fn served(name: &str) -> (PathBuf, Door, Receiver<Event>) {
        let door = place(name);
        let held = Door::open(&door).unwrap().unwrap();
        let (heard, hears) = channel();
        held.serve(move |event| {
            let event = match event { Event::Joined { id, from, reply } => { reply.send(words::write(&Reply::Want { state: true, text: false })).unwrap(); Event::Joined { id, from, reply } } other => other };
            heard.send(event).is_ok()
        }).unwrap();
        (door, held, hears)
    }
    fn next(hears: &Receiver<Event>) -> Event { hears.recv_timeout(Duration::from_secs(10)).expect("something at the door") }
    fn all_of(stream: &mut Stream) -> Vec<u8> {
        stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let mut all = vec![];
        match stream.read_to_end(&mut all) { Err(e) if e.kind() != std::io::ErrorKind::ConnectionReset => panic!("not closed: {e}"), _ => all }
    }

    #[test]
    fn with_the_key_a_link_is_heard() {
        let (door, held, hears) = served("heard");
        let mut knock = knock(&door, "claude").unwrap().expect("she is there");
        assert_eq!(knock.first, Reply::Want { state: true, text: false });
        let Event::Joined { id, from, reply } = next(&hears) else { panic!("joined") };
        assert_eq!(from, "claude");
        knock.out.write_all(b"{\"t\":\"dance\"}\n{\"t\":\"typed\",\"s\":\"a1\"}\n").unwrap();
        let Event::Said { id: who, said } = next(&hears) else { panic!("said") };
        assert_eq!((who, said), (id, Said::Typed { s: "a1".into() }));
        drop(reply);
        assert_eq!(all_of(knock.lines.get_mut()), b"", "she closes by dropping her end");
        assert!(matches!(next(&hears), Event::Left { id: who } if who == id));
        drop(held);
        gone(&door);
    }

    #[test]
    fn without_the_key_nothing_comes_back() {
        let (door, held, hears) = served("key-wrong");
        let right: String = key_of(&door).iter().map(|b| format!("{b:02x}")).collect();
        let wrong = "0".repeat(64);
        for first in [
            format!("{{\"t\":\"hello\",\"v\":1,\"from\":\"claude\",\"key\":\"{wrong}\"}}"),
            format!("{{\"t\":\"hello\",\"v\":1,\"from\":\"claude\",\"key\":\"{}\"}}", &right[..63]),
            "{\"t\":\"hello\",\"v\":1,\"from\":\"claude\"}".into(),
            format!("{{\"t\":\"hello\",\"v\":2,\"from\":\"claude\",\"key\":\"{right}\"}}"),
            format!("{{\"t\":\"hello\",\"v\":1,\"from\":\"Not A Name\",\"key\":\"{right}\"}}"),
            "{\"t\":\"quit\"}".into(),
            "GET / HTTP/1.1".into(),
            "x".repeat(words::LINE + 10),
        ] {
            let mut stream = connect(&door);
            let _ = stream.write_all(format!("{first}\n{{\"t\":\"quit\"}}\n").as_bytes());
            assert_eq!(all_of(&mut stream), b"", "{}", &first[..first.len().min(60)]);
        }
        assert!(hears.try_recv().is_err(), "none of them got in");
        drop(held);
        gone(&door);
    }

    #[test]
    fn silence_is_not_waited_for_long() {
        let (door, held, hears) = served("silent");
        let mut stream = connect(&door);
        let begin = Instant::now();
        let mut slow = stream.try_clone().unwrap();
        std::thread::spawn(move || { while slow.write_all(b"{").is_ok() { std::thread::sleep(Duration::from_millis(500)); } });
        assert_eq!(all_of(&mut stream), b"");
        assert!(begin.elapsed() < HELLO + Duration::from_secs(2), "{:?}", begin.elapsed());
        assert!(hears.try_recv().is_err());
        drop(held);
        gone(&door);
    }

    #[test]
    fn a_broken_or_cut_off_line_ends_the_link() {
        let (door, held, hears) = served("broken");
        for (sent, stays_open) in [(format!("{}\n", "x".repeat(words::LINE + 1)), true), ("{\"t\":\"open\"}\n".into(), true), ("{\"t\":\"typ".into(), false)] {
            let mut knock = knock(&door, "claude").unwrap().unwrap();
            let Event::Joined { id, reply, .. } = next(&hears) else { panic!("joined") };
            let _ = knock.out.write_all(sent.as_bytes());
            if !stays_open { knock.out.shutdown(std::net::Shutdown::Write).unwrap(); }
            assert!(matches!(next(&hears), Event::Left { id: who } if who == id), "nothing of it is heard");
            drop(reply);
        }
        drop(held);
        gone(&door);
    }

    #[test]
    fn not_more_than_so_many_at_once() {
        let (door, held, hears) = served("many");
        let kept: Vec<_> = (0..MOST).map(|_| (knock(&door, "claude").unwrap().unwrap(), next(&hears))).collect();
        assert!(knock(&door, "claude").unwrap().is_none(), "one too many is shut out");
        drop(kept);
        for _ in 0..MOST { assert!(matches!(next(&hears), Event::Left { .. })); }
        assert!(knock(&door, "claude").unwrap().is_some());
        drop(held);
        gone(&door);
    }
}
