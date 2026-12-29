use petrunner::door::{self, Knock, Stream};
use petrunner::words::{self, Reply};
use std::path::PathBuf;
use std::time::Duration;

const AGAIN: Duration = Duration::from_millis(500);
const WRITE: Duration = Duration::from_secs(2);

pub enum Event {
    There(Reply, Stream),
    Heard(Reply),
    Gone,
    Refused(String),
}

pub fn watch(folder: PathBuf, events: async_channel::Sender<Event>) {
    let _ = std::thread::Builder::new().name("door".into()).spawn(move || {
        let mut told = None;
        loop {
            match door::knock(&folder, words::OWN) {
                Ok(Some(Knock { mut lines, out, first })) => {
                    if out.set_write_timeout(Some(WRITE)).is_err() || events.send_blocking(Event::There(first, out)).is_err() { return; }
                    while let Ok(Some(line)) = words::line(&mut lines) {
                        if let Ok(reply) = serde_json::from_str(&line) && events.send_blocking(Event::Heard(reply)).is_err() { return; }
                    }
                }
                other => {
                    let why = other.err();
                    if told.as_ref() != Some(&why) {
                        let event = why.clone().map_or(Event::Gone, Event::Refused);
                        if events.send_blocking(event).is_err() { return; }
                        told = Some(why);
                    }
                    std::thread::sleep(AGAIN);
                    continue;
                }
            }
            if events.send_blocking(Event::Gone).is_err() { return; }
            told = Some(None);
            std::thread::sleep(AGAIN);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use petrunner::door::{Door, Event as AtDoor};
    use petrunner::words::{Change, Said};
    use std::io::Write;
    use std::sync::mpsc::channel;

    fn next(events: &async_channel::Receiver<Event>) -> Event {
        let begin = std::time::Instant::now();
        loop {
            if let Ok(event) = events.try_recv() { return event; }
            assert!(begin.elapsed() < Duration::from_secs(10), "nothing came");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn she_is_found_heard_told_and_missed() {
        let base = std::env::temp_dir().join(format!("pr-client-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let folder = base.join("petrunner");
        let (tell, events) = async_channel::bounded(8);
        watch(folder.clone(), tell);
        assert!(matches!(next(&events), Event::Gone), "nobody there yet");

        let door = Door::open(&folder).unwrap().unwrap();
        let (heard, hears) = channel();
        let replies = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
        let held = replies.clone();
        door.serve(move |event| {
            match event {
                AtDoor::Joined { reply, from, .. } => { assert_eq!(from, "petrunner"); reply.send(words::write(&Reply::No { why: "first".into() })).unwrap(); held.lock().unwrap().push(reply); }
                AtDoor::Said { said, .. } => { let _ = heard.send(said); }
                AtDoor::Left { .. } => {}
            }
            true
        }).unwrap();
        let Event::There(first, mut out) = next(&events) else { panic!("there") };
        assert_eq!(first, Reply::No { why: "first".into() });
        let said = Said::Set(Change { size: Some(300), ..Change::default() });
        out.write_all(words::write(&said).as_bytes()).unwrap();
        assert_eq!(hears.recv_timeout(Duration::from_secs(10)), Ok(said));
        replies.lock().unwrap()[0].send("not a line of hers\n".into()).unwrap();
        replies.lock().unwrap()[0].send(words::write(&Reply::No { why: "second".into() })).unwrap();
        assert!(matches!(next(&events), Event::Heard(Reply::No { why }) if why == "second"));

        replies.lock().unwrap().clear();
        assert!(matches!(next(&events), Event::Gone));
        assert!(matches!(next(&events), Event::There(..)));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
            replies.lock().unwrap().clear();
            assert!(matches!(next(&events), Event::Gone));
            assert!(matches!(next(&events), Event::Refused(why) if why.contains("refused")));
        }
        drop(door);
        std::fs::remove_dir_all(base).unwrap();
    }
}
