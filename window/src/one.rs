use petrunner::door;
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::thread;
use std::time::Duration;

fn shown(socket: &Path) -> bool {
    for _ in 0..100 {
        let Ok(mut there) = UnixStream::connect(socket) else { return false };
        let _ = there.write_all(b"show\n").and_then(|()| there.set_read_timeout(Some(Duration::from_secs(5))));
        match there.read(&mut [0]) {
            Ok(1) => return true,
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => return true,
            _ => thread::sleep(Duration::from_millis(50)),
        }
    }
    false
}

pub fn first(folder: &Path) -> Result<Option<async_channel::Receiver<UnixStream>>, String> {
    let wrong = |e: std::io::Error| format!("the window's socket: {}", e.kind());
    match fs::DirBuilder::new().mode(0o700).create(folder) { Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(wrong(e)), _ => door::check(folder, door::me())? }
    let lock = fs::File::create(folder.join("window.lock")).and_then(|f| f.lock().map(|()| f)).map_err(wrong)?;
    let socket = folder.join("window.sock");
    if shown(&socket) { return Ok(None); }
    let _ = fs::remove_file(&socket);
    let listener = UnixListener::bind(&socket).map_err(wrong)?;
    let (tell, told) = async_channel::bounded(1);
    thread::spawn(move || for mut from in listener.incoming().flatten() {
        let mut word = [0; 5];
        if from.set_read_timeout(Some(Duration::from_secs(1))).and_then(|()| from.read_exact(&mut word)).is_ok() && &word == b"show\n" { let _ = tell.try_send(from); }
    });
    drop(lock);
    Ok(Some(told))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_second_start_shows_the_first() {
        let base = std::env::temp_dir().join(format!("pr-one-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let folder = base.join("petrunner");
        let told = first(&folder).unwrap().expect("nobody there");
        let window = thread::spawn(move || told.recv_blocking().unwrap().write_all(b"1").unwrap());
        assert!(first(&folder).unwrap().is_none());
        window.join().unwrap();
        UnixStream::connect(folder.join("window.sock")).unwrap().write_all(b"quit\n").unwrap();
        fs::remove_dir_all(&base).unwrap();
        fs::create_dir_all(&base).unwrap();
        fs::DirBuilder::new().mode(0o700).create(&folder).unwrap();
        drop(UnixListener::bind(folder.join("window.sock")).unwrap());
        assert!(first(&folder).unwrap().is_some());
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(first(&folder).is_err());
        fs::remove_dir_all(&base).unwrap();
    }
}
