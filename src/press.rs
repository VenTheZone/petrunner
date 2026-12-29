use petrunner::door;
use serde::{Serialize, de::DeserializeOwned};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::{sleep, spawn};
use std::time::{Duration, Instant};
use zbus::blocking::{Connection, connection::Builder};
use zbus::zvariant::{DynamicType, OwnedObjectPath, OwnedValue, Structure, Type};

const LIMIT: Duration = Duration::from_secs(1);
const EACH: Duration = Duration::from_millis(250);
const SEARCH: Duration = Duration::from_millis(500);
const SETTLE: Duration = Duration::from_millis(100);
const NAMES: [&str; 4] = ["Start dictation", "Stop dictation", "Cancel transcription", "Cancel microphone request"];
const FRAME: u32 = 23;
const APPLICATION: u32 = 75;
const PAGE: u32 = 95;
const TOGGLE: u32 = 62;
const ACTIVE: u32 = 1;
const ENABLED: u32 = 8;
const SENSITIVE: u32 = 24;
const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";

const NO_SERVICE: &str = "the desktop's accessibility service is not running or did not answer in time, so I cannot reach Freebuff";
const OFF: &str = "the desktop's accessibility is switched off: switch it on, then restart Freebuff";
const UNSEEN: &str = "I cannot see Freebuff: if it is open, restart it, as it only shows itself when accessibility was on at its start";
const SLOW: &str = "no answer within a second, from Freebuff or from another program, so I pressed nothing";
pub const UNSURE: &str = "I pressed the button, but Freebuff did not confirm it: look before you try again";
const UNCLEAR: &str = "Freebuff's window shows more than one page, so I cannot tell which button is its own and pressed nothing";
const NO_BUTTON: &str = "I found no microphone button in Freebuff: if its window is minimised, open it and try again";
const SEVERAL: &str = "more than one Freebuff microphone button is there, so I pressed none";
pub const BUSY: &str = "Freebuff is still busy with the last recording, so I pressed nothing";
pub const TRANSCRIBING: &str = "Freebuff is still busy writing down the last recording, so I pressed nothing";
const GREY: &str = "Freebuff's microphone button is greyed out, so I pressed nothing";
const NOT_TAKEN: &str = "Freebuff did not take the press";

type Node = (String, OwnedObjectPath);

fn ask<R: DeserializeOwned + Type>(bus: &Connection, at: &Node, interface: &str, method: &str, body: &(impl Serialize + DynamicType)) -> zbus::Result<R> {
    bus.call_method(Some(at.0.as_str()), &at.1, Some(interface), method, body)?.body().deserialize()
}

fn property(bus: &Connection, at: &Node, interface: &str, name: &str) -> Option<OwnedValue> {
    ask(bus, at, "org.freedesktop.DBus.Properties", "Get", &(interface, name)).ok()
}

fn name(bus: &Connection, at: &Node) -> String {
    property(bus, at, ACCESSIBLE, "Name").and_then(|v| String::try_from(v).ok()).unwrap_or_default()
}

fn children(bus: &Connection, at: &Node) -> Vec<Node> {
    own(at, ask(bus, at, ACCESSIBLE, "GetChildren", &()))
}

fn own(of: &Node, nodes: zbus::Result<Vec<Node>>) -> Vec<Node> {
    nodes.unwrap_or_default().into_iter().filter(|node| node.0 == of.0).collect()
}

fn has(bus: &Connection, at: &Node, state: u32) -> bool {
    let words: Vec<u32> = ask(bus, at, ACCESSIBLE, "GetState", &()).unwrap_or_default();
    words.get(state as usize / 32).is_some_and(|word| word & (1 << (state % 32)) != 0)
}

fn of_role(bus: &Connection, under: &Node, role: u32) -> Vec<Node> {
    let mut roles = vec![0i32; 4];
    roles[role as usize / 32] = 1i32 << (role % 32);
    let rule = (vec![0i32; 2], 1i32, HashMap::<&str, &str>::new(), 1i32, roles, 2i32, Vec::<&str>::new(), 1i32, false);
    own(under, ask(bus, under, "org.a11y.atspi.Collection", "GetMatches", &(rule, 1u32, 0i32, true)))
}

fn scroll_to(bus: &Connection, at: &Node) {
    let _ = ask::<bool>(bus, at, "org.a11y.atspi.Component", "ScrollTo", &6u32);
}

fn pages_above(bus: &Connection, node: &Node) -> Option<usize> {
    let (mut at, mut pages) = (node.clone(), 0);
    for _ in 0..100 {
        let parent = property(bus, &at, ACCESSIBLE, "Parent").and_then(|v| Structure::try_from(v).ok()).and_then(|s| Node::try_from(s).ok());
        at = parent.filter(|parent| parent.0 == node.0)?;
        match ask::<u32>(bus, &at, ACCESSIBLE, "GetRole", &()) {
            Ok(PAGE) => pages += 1,
            Ok(FRAME | APPLICATION) => return Some(pages),
            Ok(_) => {}
            Err(_) => return None,
        }
    }
    None
}

fn connect(to: zbus::Result<Builder<'_>>) -> Result<Connection, &'static str> {
    to.and_then(|b| b.method_timeout(EACH).build()).map_err(|_| NO_SERVICE)
}

pub const START: &str = NAMES[0];
pub const STOP: &str = NAMES[1];

fn press(deadline: Instant, sent: &AtomicBool, wanted: Option<&str>) -> Result<&'static str, &'static str> {
    let session = connect(Builder::session())?;
    let a11y: Node = ("org.a11y.Bus".into(), OwnedObjectPath::try_from("/org/a11y/bus").map_err(|_| NO_SERVICE)?);
    let address: String = ask(&session, &a11y, "org.a11y.Bus", "GetAddress", &()).map_err(|_| NO_SERVICE)?;
    let bus = connect(Builder::address(address.as_str()))?;
    let root: Node = ("org.a11y.atspi.Registry".into(), OwnedObjectPath::try_from("/org/a11y/atspi/accessible/root").map_err(|_| NO_SERVICE)?);
    let daemon: Node = ("org.freedesktop.DBus".into(), OwnedObjectPath::try_from("/org/freedesktop/DBus").map_err(|_| NO_SERVICE)?);
    let apps: Vec<Node> = ask::<Vec<Node>>(&bus, &root, ACCESSIBLE, "GetChildren", &()).map_err(|_| NO_SERVICE)?.into_iter()
        .filter(|app| ask::<u32>(&bus, &daemon, "org.freedesktop.DBus", "GetConnectionUnixUser", &(app.0.as_str())).is_ok_and(|user| user == door::me()))
        .filter(|app| name(&bus, app).eq_ignore_ascii_case("freebuff"))
        .collect();
    if apps.is_empty() {
        let on = property(&session, &a11y, "org.a11y.Status", "IsEnabled").and_then(|v| bool::try_from(v).ok());
        return Err(if on == Some(false) { OFF } else { UNSEEN });
    }
    let frames: Vec<Node> = apps.iter().flat_map(|app| children(&bus, app)).collect();
    for frame in &frames {
        let _ = bus.call_method(Some(frame.0.as_str()), &frame.1, Some(ACCESSIBLE), "GetRelationSet", &());
    }
    let until = Instant::now() + SEARCH;
    let mut found = loop {
        let mut found: Vec<(&Node, Node)> = vec![];
        let mut built = true;
        for frame in &frames {
            let mut filled = false;
            for page in of_role(&bus, frame, PAGE) {
                if property(&bus, &page, ACCESSIBLE, "ChildCount").and_then(|v| i32::try_from(v).ok()).is_some_and(|n| n > 0) { filled = true; }
                else { scroll_to(&bus, &page); }
            }
            built &= filled;
            for button in of_role(&bus, frame, TOGGLE) {
                if NAMES.contains(&name(&bus, &button).as_str()) && pages_above(&bus, &button) == Some(1) { found.push((frame, button)); }
            }
        }
        if built || Instant::now() >= until { break found; }
        sleep(Duration::from_millis(20));
    };
    for (_, button) in &found {
        scroll_to(&bus, button);
    }
    sleep(SETTLE);
    if found.len() > 1 { found.retain(|(frame, _)| has(&bus, frame, ACTIVE)); if found.len() != 1 { return Err(SEVERAL); } }
    let (frame, button) = found.pop().ok_or(NO_BUTTON)?;
    if of_role(&bus, frame, PAGE).iter().filter(|page| pages_above(&bus, page) == Some(0)).count() != 1 { return Err(UNCLEAR); }
    let now = name(&bus, &button);
    let what = match NAMES.iter().position(|n| *n == now) { Some(i @ 0..2) => NAMES[i], Some(2) => return Err(TRANSCRIBING), Some(_) => return Err(BUSY), None => return Err(NO_BUTTON) };
    if wanted.is_some_and(|wanted| wanted != what) { return Ok(what); }
    if !(has(&bus, &button, ENABLED) && has(&bus, &button, SENSITIVE)) { return Err(GREY); }
    if Instant::now() >= deadline { return Err(SLOW); }
    sent.store(true, Ordering::SeqCst);
    match ask::<bool>(&bus, &button, "org.a11y.atspi.Action", "DoAction", &0i32) { Ok(true) => Ok(what), Ok(false) => Err(NOT_TAKEN), Err(_) => Err(UNSURE) }
}

pub fn mic(wanted: Option<&'static str>) -> Result<&'static str, &'static str> {
    let (tell, told) = mpsc::channel();
    let deadline = Instant::now() + LIMIT - SETTLE;
    let sent = Arc::new(AtomicBool::new(false));
    let pressing = sent.clone();
    spawn(move || tell.send(press(deadline, &pressing, wanted)));
    told.recv_timeout(LIMIT).unwrap_or_else(|_| Err(if sent.load(Ordering::SeqCst) { UNSURE } else { SLOW }))
}
