use petrunner::door::{self, Door, Event};
use petrunner::words::{self, Reply};
use std::io::Sink;
use std::path::Path;
use std::thread;
use std::time::Duration;
use windows_sys::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};

pub fn first(folder: &Path) -> Result<Option<async_channel::Receiver<Sink>>, String> {
    let own = folder.with_file_name("window");
    for _ in 0..100 {
        if let Some(door) = Door::open(&own)? {
            let (tell, told) = async_channel::bounded(1);
            door.serve(move |event| {
                if let Event::Joined { reply, .. } = event {
                    let _ = reply.try_send(words::write(&Reply::No { why: "shown".into() }));
                    let _ = tell.try_send(std::io::sink());
                }
                true
            })?;
            std::mem::forget(door);
            return Ok(Some(told));
        }
        unsafe { AllowSetForegroundWindow(ASFW_ANY) };
        if door::knock(&own, words::OWN)?.is_some() { return Ok(None); }
        thread::sleep(Duration::from_millis(50));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_second_start_shows_the_first() {
        let base = std::env::temp_dir().join(format!("pr-one-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let folder = base.join("door");
        let told = first(&folder).unwrap().expect("nobody there");
        assert!(told.try_recv().is_err());
        assert!(first(&folder).unwrap().is_none());
        told.recv_blocking().unwrap();
        let _ = std::fs::remove_dir_all(&base);
    }
}
