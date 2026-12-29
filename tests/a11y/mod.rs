#![allow(dead_code)]
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use zbus::blocking::{Connection, connection::Builder};
use zbus::zvariant::OwnedObjectPath;

pub const FRAME: u32 = 23;
pub const PAGE: u32 = 95;
pub const TOGGLE: u32 = 62;
pub const INNER: u32 = 28;
pub const ACTIVE: u32 = 1;
pub const USABLE: [u32; 2] = [8, 24];

pub type Node = (String, OwnedObjectPath);
#[derive(Default, Clone)]
pub struct Item { pub role: u32, pub real: String, pub told: String, pub states: Vec<u32>, parent: usize, children: Vec<usize>, pub pressed: u32, pub slow: u64, pub slow_press: u64, pub under: Option<Node> }

fn wait(millis: u64) { std::thread::sleep(Duration::from_millis(millis)); }
type Tree = Arc<Mutex<Vec<Item>>>;

pub fn path(i: usize) -> OwnedObjectPath {
    let end = if i == 0 { "root".to_string() } else { i.to_string() };
    OwnedObjectPath::try_from(format!("/org/a11y/atspi/accessible/{end}")).unwrap()
}

#[derive(Clone)]
struct Object { tree: Tree, bus: String, at: usize }
impl Object {
    fn item(&self) -> Item { self.tree.lock().unwrap()[self.at].clone() }
    fn node(&self, i: usize) -> Node { (self.bus.clone(), path(i)) }
}

struct Accessible(Object);
#[zbus::interface(name = "org.a11y.atspi.Accessible")]
impl Accessible {
    fn get_children(&self) -> Vec<Node> { self.0.item().children.iter().map(|&i| self.0.node(i)).collect() }
    fn get_role(&self) -> u32 { self.0.item().role }
    fn get_state(&self) -> Vec<u32> {
        wait(self.0.item().slow);
        let mut words = vec![0u32; 2];
        for state in self.0.item().states { words[state as usize / 32] |= 1 << (state % 32); }
        words
    }
    fn get_relation_set(&self) -> Vec<(u32, Vec<Node>)> { wait(self.0.item().slow); vec![] }
    #[zbus(property)]
    fn name(&self) -> String { if self.0.at == 0 { wait(self.0.item().slow); } self.0.item().told }
    #[zbus(property)]
    fn child_count(&self) -> i32 { self.0.item().children.len() as i32 }
    #[zbus(property)]
    fn parent(&self) -> Node { self.0.item().under.unwrap_or_else(|| self.0.node(self.0.item().parent)) }
}

type Rule = (Vec<i32>, i32, HashMap<String, String>, i32, Vec<i32>, i32, Vec<String>, i32, bool);
struct Collection(Object);
#[zbus::interface(name = "org.a11y.atspi.Collection")]
impl Collection {
    fn get_matches(&self, rule: Rule, _sort: u32, _count: i32, _traverse: bool) -> Vec<Node> {
        let tree = self.0.tree.lock().unwrap();
        let (mut ahead, mut found) = (tree[self.0.at].children.clone(), vec![]);
        while let Some(i) = ahead.pop() {
            let role = tree[i].role as usize;
            if rule.4[role / 32] & (1 << (role % 32)) != 0 { found.push(self.0.node(i)); }
            ahead.extend(&tree[i].children);
        }
        found
    }
}

struct Component(Object);
#[zbus::interface(name = "org.a11y.atspi.Component")]
impl Component {
    fn scroll_to(&self, _kind: u32) -> bool {
        wait(self.0.item().slow);
        let item = &mut self.0.tree.lock().unwrap()[self.0.at];
        item.told = item.real.clone();
        true
    }
}

struct Action(Object);
#[zbus::interface(name = "org.a11y.atspi.Action")]
impl Action {
    fn do_action(&self, _index: i32) -> bool {
        {
            let item = &mut self.0.tree.lock().unwrap()[self.0.at];
            item.pressed += 1;
            let next = match item.real.as_str() { "Start dictation" => Some("Stop dictation"), "Stop dictation" => Some("Start dictation"), _ => None };
            if let Some(next) = next { (item.real, item.told) = (next.into(), next.into()); }
        }
        wait(self.0.item().slow_press);
        true
    }
}

pub struct App { pub tree: Tree, _bus: Connection, pub name: String }
impl App {
    pub fn window_page(&self, window: usize, button: &str) {
        let mut tree = self.tree.lock().unwrap();
        let frame = tree.iter().enumerate().filter(|(_, i)| i.role == FRAME).nth(window).unwrap().0;
        let first = tree.len();
        let page = add(&mut tree, frame, PAGE, "");
        if !button.is_empty() { add(&mut tree, page, TOGGLE, button); }
        for at in first..tree.len() {
            serve(&self._bus, Object { tree: self.tree.clone(), bus: self.name.clone(), at });
        }
    }
    pub fn pressed(&self) -> Vec<u32> { self.tree.lock().unwrap().iter().filter(|i| i.role == TOGGLE).map(|i| i.pressed).collect() }
    pub fn change(&self, role: u32, n: usize, change: impl FnOnce(&mut Item)) { change(self.tree.lock().unwrap().iter_mut().filter(|i| i.role == role).nth(n).unwrap()) }
}

fn add(tree: &mut Vec<Item>, parent: usize, role: u32, name: &str) -> usize {
    let at = tree.len();
    let states = if role == TOGGLE { USABLE.to_vec() } else { vec![] };
    tree.push(Item { role, real: name.into(), told: name.into(), states, parent, ..Item::default() });
    if at != 0 { tree[parent].children.push(at); }
    at
}

fn serve(bus: &Connection, object: Object) {
    let at = path(object.at);
    bus.object_server().at(&at, Accessible(object.clone())).unwrap();
    bus.object_server().at(&at, Collection(object.clone())).unwrap();
    bus.object_server().at(&at, Component(object.clone())).unwrap();
    bus.object_server().at(&at, Action(object)).unwrap();
}

fn app(address: &str, name: &str, windows: usize, inner: bool) -> App {
    let mut items = vec![];
    add(&mut items, 0, 75, name);
    for n in 0..windows {
        let frame = add(&mut items, 0, FRAME, "Chat");
        let page = add(&mut items, frame, PAGE, "");
        add(&mut items, page, TOGGLE, "Start dictation");
        if inner && n == 0 {
            let inside = add(&mut items, page, INNER, "");
            let inside = add(&mut items, inside, PAGE, "");
            add(&mut items, inside, TOGGLE, "Start dictation");
        }
    }
    let count = items.len();
    let tree: Tree = Arc::new(Mutex::new(items));
    let bus = Builder::address(address).unwrap().build().unwrap();
    let unique = bus.unique_name().unwrap().to_string();
    for at in 0..count {
        serve(&bus, Object { tree: tree.clone(), bus: unique.clone(), at });
    }
    App { tree, _bus: bus, name: unique }
}

struct Address(String);
#[zbus::interface(name = "org.a11y.Bus")]
impl Address {
    fn get_address(&self) -> String { self.0.clone() }
}
struct Status(bool);
#[zbus::interface(name = "org.a11y.Status")]
impl Status {
    #[zbus(property)]
    fn is_enabled(&self) -> bool { self.0 }
}
struct Registry(Arc<Mutex<Vec<Node>>>);
#[zbus::interface(name = "org.a11y.atspi.Accessible")]
impl Registry {
    fn get_children(&self) -> Vec<Node> { self.0.lock().unwrap().clone() }
}

pub struct Bus { folder: PathBuf, daemon: Child, pub address: String, apps: Arc<Mutex<Vec<Node>>>, _served: [Connection; 2] }
impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}
impl Bus {
    pub fn open(name: &str, on: bool) -> Bus {
        let folder = std::env::temp_dir().join(format!("pr-mic-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let conf = folder.join("bus.conf");
        std::fs::write(&conf, format!("<busconfig><type>session</type><listen>unix:tmpdir={}</listen><auth>EXTERNAL</auth><policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/><allow eavesdrop=\"true\"/><allow own=\"*\"/></policy></busconfig>", folder.display())).unwrap();
        let mut daemon = Command::new("dbus-daemon").arg("--nofork").arg("--print-address=1").arg(format!("--config-file={}", conf.display())).stdout(Stdio::piped()).spawn().expect("dbus-daemon in PATH");
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().unwrap()).read_line(&mut address).unwrap();
        let address = address.trim().to_string();
        let apps = Arc::new(Mutex::new(vec![]));
        let at = |name: &str| Builder::address(address.as_str()).unwrap().name(name.to_string()).unwrap();
        let desktop = at("org.a11y.Bus").serve_at("/org/a11y/bus", Address(address.clone())).unwrap().serve_at("/org/a11y/bus", Status(on)).unwrap().build().unwrap();
        let registry = at("org.a11y.atspi.Registry").serve_at(path(0), Registry(apps.clone())).unwrap().build().unwrap();
        Bus { folder, daemon, address, apps, _served: [desktop, registry] }
    }
    pub fn gone(&self) { self.apps.lock().unwrap().clear(); }
    pub fn start(&self, name: &str, windows: usize, inner: bool) -> App {
        let app = app(&self.address, name, windows, inner);
        self.apps.lock().unwrap().push((app.name.clone(), path(0)));
        app
    }
    pub fn mic(&self) -> (Option<i32>, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_petrunner")).args(["mic", "freebuff"])
            .env_clear().env("DBUS_SESSION_BUS_ADDRESS", &self.address)
            .envs(std::env::var_os("LD_LIBRARY_PATH").map(|v| ("LD_LIBRARY_PATH", v)))
            .output().unwrap();
        (out.status.code(), String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned())
    }
}
