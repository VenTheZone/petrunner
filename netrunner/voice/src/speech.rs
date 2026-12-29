use crate::{Audio, Ear, Error, Light, Voice4};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

struct Rest<T> {
    load: Box<dyn Fn() -> Result<T, Error> + Send + Sync>,
    kept: Mutex<Kept<T>>,
}

struct Kept<T> {
    model: Option<T>,
    used: Instant,
}

impl<T> Rest<T> {
    fn new(load: impl Fn() -> Result<T, Error> + Send + Sync + 'static) -> Rest<T> {
        Rest { load: Box::new(load), kept: Mutex::new(Kept { model: None, used: Instant::now() }) }
    }

    fn lock(&self) -> MutexGuard<'_, Kept<T>> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn with<R>(&self, f: impl FnOnce(&mut T) -> Result<R, Error>) -> Result<R, Error> {
        let mut kept = self.lock();
        let model = match &mut kept.model {
            Some(model) => model,
            none => none.insert((self.load)()?),
        };
        let done = f(model);
        if matches!(done, Err(Error::Broken)) {
            kept.model = None;
        }
        kept.used = Instant::now();
        done
    }

    fn leave(mut kept: MutexGuard<'_, Kept<T>>) {
        if kept.model.take().is_some() {
            #[cfg(all(target_os = "linux", target_env = "gnu"))]
            unsafe {
                libc::malloc_trim(0);
            }
        }
    }

    fn rest(&self) {
        Rest::leave(self.lock());
    }

    fn rest_unused(&self, since: Duration) {
        if let Ok(kept) = self.kept.try_lock()
            && kept.used.elapsed() >= since
        {
            Rest::leave(kept);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Voice {
    Light,
    Voice4,
}

#[derive(Debug)]
pub struct Said {
    pub audio: Audio,
    pub voice: Voice,
    pub instead: Option<Error>,
}

pub struct Speech {
    ear: Rest<Ear>,
    light: Rest<Light>,
    voice4: Rest<Voice4>,
    light_rests: bool,
}

impl Speech {
    pub fn open(folder: &Path, voice4: Option<&Path>) -> Result<Speech, Error> {
        Ear::files(folder)?;
        Light::files(folder)?;
        let (ear, light, four) = (folder.to_owned(), folder.to_owned(), voice4.map(Path::to_owned));
        let speech = Speech {
            ear: Rest::new(move || Ear::load(&ear)),
            light: Rest::new(move || Light::load(&light)),
            voice4: Rest::new(move || Voice4::load(four.as_deref().ok_or_else(|| Error::Missing(PathBuf::new()))?)),
            light_rests: voice4.is_some(),
        };
        if voice4.is_none() {
            speech.light.with(|light| light.say_unraised("Ready.", None))?;
        }
        Ok(speech)
    }

    pub fn hear(&self, samples: &[f32]) -> Result<String, Error> {
        if Ear::is_too_short(samples) {
            return Ok(String::new());
        }
        self.ear.with(|ear| ear.hear(samples))
    }

    pub fn say(&self, text: &str, mood: Option<&str>, voice: Voice, raised: bool) -> Result<Said, Error> {
        self.say_until(text, mood, voice, raised, &Arc::default())
    }

    pub fn say_until(&self, text: &str, mood: Option<&str>, voice: Voice, raised: bool, stop: &Arc<AtomicBool>) -> Result<Said, Error> {
        let go_on = || if stop.load(Ordering::Relaxed) { Err(Error::Cancelled) } else { Ok(()) };
        go_on()?;
        let instead = match voice {
            Voice::Light => None,
            Voice::Voice4 => match self.voice4.with(|voice4| voice4.say_until(text, mood, stop)) {
                Ok(audio) => return Ok(Said { audio, voice, instead: None }),
                Err(why) => Some(why),
            },
        };
        go_on()?;
        let audio = self.light.with(|light| light.say_until(text, mood, raised, stop))?;
        Ok(Said { audio, voice: Voice::Light, instead })
    }

    pub fn rest(&self) {
        self.ear.rest();
        self.light.rest();
        self.voice4.rest();
    }

    pub fn rest_unused(&self, since: Duration) {
        self.ear.rest_unused(since);
        self.voice4.rest_unused(since);
        if self.light_rests {
            self.light.rest_unused(since);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

    struct Counted(Arc<AtomicUsize>);
    impl Drop for Counted {
        fn drop(&mut self) {
            self.0.fetch_sub(1, SeqCst);
        }
    }
    fn counted() -> (Rest<Counted>, Arc<AtomicUsize>, Arc<AtomicUsize>) {
        let (loads, alive) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let (l, a) = (loads.clone(), alive.clone());
        let rest = Rest::new(move || {
            l.fetch_add(1, SeqCst);
            a.fetch_add(1, SeqCst);
            Ok(Counted(a.clone()))
        });
        (rest, loads, alive)
    }

    #[test]
    fn a_model_is_loaded_when_needed_and_leaves_when_unused() {
        let (rest, loads, alive) = counted();
        let count = || (loads.load(SeqCst), alive.load(SeqCst));
        assert_eq!(count(), (0, 0));
        for _ in 0..3 {
            rest.with(|_| Ok(())).unwrap();
        }
        assert_eq!(count(), (1, 1));
        rest.rest_unused(Duration::from_secs(60));
        assert_eq!(count(), (1, 1), "it was used just now");
        rest.rest_unused(Duration::ZERO);
        assert_eq!(count(), (1, 0));
        rest.with(|_| Ok(())).unwrap();
        rest.rest();
        rest.rest();
        assert_eq!(count(), (2, 0));
    }

    #[test]
    fn a_broken_model_is_replaced_and_a_failed_load_tried_again() {
        let (rest, loads, alive) = counted();
        assert_eq!(rest.with(|_| Err::<(), _>(Error::RanOn)), Err(Error::RanOn));
        assert_eq!(alive.load(SeqCst), 1, "a line that ran on does not break it");
        assert_eq!(rest.with(|_| Err::<(), _>(Error::Broken)), Err(Error::Broken));
        assert_eq!(alive.load(SeqCst), 0);
        rest.with(|_| Ok(())).unwrap();
        assert_eq!((loads.load(SeqCst), alive.load(SeqCst)), (2, 1));

        let tries = AtomicUsize::new(0);
        let rest = Rest::new(move || if tries.fetch_add(1, SeqCst) == 0 { Err(Error::NoRoom) } else { Ok(()) });
        assert_eq!(rest.with(|()| Ok(())), Err(Error::NoRoom));
        assert_eq!(rest.with(|()| Ok(())), Ok(()));
    }

    #[test]
    fn resting_in_between_loses_no_request_and_never_two_at_once() {
        let (rest, _, alive) = counted();
        let (done, busy) = (AtomicUsize::new(0), AtomicUsize::new(0));
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    for _ in 0..500 {
                        rest.with(|_| {
                            assert_eq!(busy.fetch_add(1, SeqCst), 0);
                            done.fetch_add(1, SeqCst);
                            busy.fetch_sub(1, SeqCst);
                            Ok(())
                        })
                        .unwrap();
                    }
                });
            }
            s.spawn(|| (0..500).for_each(|_| rest.rest_unused(Duration::ZERO)));
            s.spawn(|| (0..500).for_each(|_| rest.rest()));
        });
        assert_eq!(done.load(SeqCst), 4000);
        assert!(alive.load(SeqCst) <= 1);
    }
}
