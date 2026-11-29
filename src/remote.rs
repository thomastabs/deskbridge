//! The phone remote: a small web page served on the local network, so a
//! phone can switch machines, change scenes, lock or wake machines.
//!
//! Off by default. Every request must carry the secret key from the address
//! (`?k=...`, shown as a QR code in Settings); anything else gets 403. It is
//! plain HTTP, meant for a home or office network only.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;

/// What the page shows; the app keeps it up to date.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct LiveState {
    pub this_pc: String,
    pub host: bool,
    /// Fingerprint of the machine with the keyboard (`None` = this PC).
    pub active: Option<String>,
    pub machines: Vec<RemoteMachine>,
    pub scenes: Vec<String>,
    pub active_scene: String,
    pub has_presets: bool,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct RemoteMachine {
    pub fingerprint: String,
    pub name: String,
    pub connected: bool,
    pub can_wake: bool,
}

pub type Live = Arc<Mutex<LiveState>>;

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Keyboard and mouse to a machine (`None` = this PC).
    Go(Option<String>),
    Back,
    Lock(String),
    Wake(String),
    Scene(String),
    Preset {
        night: bool,
    },
}

/// A new random key for the address.
pub fn new_key() -> String {
    let mut b = [0u8; 16];
    if getrandom::getrandom(&mut b).is_err() {
        // Extremely unlikely; fall back to the clock rather than no key.
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        b = t.to_le_bytes();
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Same length and same bytes, without stopping at the first difference.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                match u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or(""), 16) {
                    Ok(v) => {
                        out.push(v);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn param(query: &str, name: &str) -> Option<String> {
    query.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
        (k == name).then(|| decode(v))
    })
}

pub struct Response {
    pub status: u16,
    pub content_type: &'static str,
    pub body: String,
    pub action: Option<Action>,
}

fn respond(status: u16, content_type: &'static str, body: String) -> Response {
    Response {
        status,
        content_type,
        body,
        action: None,
    }
}

/// Answers one request line ("GET /path?query HTTP/1.1").
pub fn handle(request_line: &str, key: &str, live: &LiveState) -> Response {
    let mut parts = request_line.split_whitespace();
    let (Some(method), Some(target)) = (parts.next(), parts.next()) else {
        return respond(400, "text/plain", "bad request".into());
    };
    if method != "GET" && method != "POST" {
        return respond(405, "text/plain", "method not allowed".into());
    }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if path == "/favicon.ico" {
        return respond(404, "text/plain", String::new());
    }
    let given = param(query, "k").unwrap_or_default();
    if key.is_empty() || !same(&given, key) {
        return respond(403, "text/plain", "forbidden".into());
    }
    match path {
        "/" => respond(200, "text/html; charset=utf-8", PAGE.to_string()),
        "/state" => respond(
            200,
            "application/json",
            serde_json::to_string(live).unwrap_or_default(),
        ),
        "/do" => {
            let fp = || param(query, "m").unwrap_or_default();
            let known = |fp: &str| live.machines.iter().any(|m| m.fingerprint == fp);
            let action = match param(query, "a").as_deref() {
                Some("go") if known(&fp()) => Some(Action::Go(Some(fp()))),
                Some("home") => Some(Action::Go(None)),
                Some("back") => Some(Action::Back),
                Some("lock") if known(&fp()) => Some(Action::Lock(fp())),
                Some("wake") if known(&fp()) => Some(Action::Wake(fp())),
                Some("scene") => {
                    let name = param(query, "s").unwrap_or_default();
                    (name.is_empty() || live.scenes.contains(&name)).then_some(Action::Scene(name))
                }
                Some("day") => Some(Action::Preset { night: false }),
                Some("night") => Some(Action::Preset { night: true }),
                _ => None,
            };
            match action {
                Some(a) => Response {
                    status: 200,
                    content_type: "text/plain",
                    body: "ok".into(),
                    action: Some(a),
                },
                None => respond(400, "text/plain", "unknown action".into()),
            }
        }
        _ => respond(404, "text/plain", "not found".into()),
    }
}

/// A running remote; dropping it stops the server.
pub struct Remote {
    stop: Arc<AtomicBool>,
    pub port: u16,
}

impl Drop for Remote {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

pub fn start(
    port: u16,
    key: String,
    live: Live,
    act: impl Fn(Action) + Send + 'static,
) -> anyhow::Result<Remote> {
    let listener = TcpListener::bind(("0.0.0.0", port))?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    std::thread::Builder::new()
        .name("deskbridge-remote".into())
        .spawn(move || {
            while !stop2.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let state = live.lock().map(|s| s.clone()).unwrap_or_default();
                        if let Some(a) = serve(stream, &key, &state) {
                            act(a);
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(100));
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(500)),
                }
            }
        })?;
    Ok(Remote { stop, port })
}

fn serve(mut stream: TcpStream, key: &str, live: &LiveState) -> Option<Action> {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let mut buf = [0u8; 4096];
    let n = stream.read(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf[..n]);
    let line = text.lines().next().unwrap_or_default();
    let r = handle(line, key, live);
    let reason = match r.status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        _ => "Method Not Allowed",
    };
    let _ = write!(
        stream,
        "HTTP/1.1 {} {reason}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{}",
        r.status,
        r.content_type,
        r.body.len(),
        r.body
    );
    r.action
}

const PAGE: &str = r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>DeskBridge remote</title>
<style>
body{font-family:system-ui,sans-serif;background:#1b1b1b;color:#eee;margin:0;padding:16px;max-width:520px}
h1{font-size:20px;margin:0 0 4px}.sub{color:#999;font-size:13px;margin-bottom:16px}
button{display:block;width:100%;padding:16px;margin:8px 0;font-size:17px;border:0;border-radius:10px;background:#333;color:#eee}
button.on{background:#0b6aa2;color:#fff}button:disabled{opacity:.4}
.row{display:flex;gap:8px}.row button{flex:1}
h2{font-size:14px;color:#aaa;margin:18px 0 4px;font-weight:600}
.dot{display:inline-block;width:9px;height:9px;border-radius:50%;margin-right:8px;background:#666}.dot.ok{background:#3c3}
</style></head><body>
<h1>DeskBridge</h1><div class="sub" id="sub">Loading...</div>
<div id="app"></div>
<script>
const k=new URLSearchParams(location.search).get('k')||'';
async function act(q){await fetch('/do?k='+encodeURIComponent(k)+'&'+q,{method:'POST'});setTimeout(load,400)}
function b(label,q,on,dis){const e=document.createElement('button');e.textContent=label;if(on)e.className='on';if(dis)e.disabled=true;e.onclick=()=>act(q);return e}
function h(t){const e=document.createElement('h2');e.textContent=t;return e}
async function load(){
 let s;try{s=await (await fetch('/state?k='+encodeURIComponent(k))).json()}catch(e){document.getElementById('sub').textContent='Cannot reach DeskBridge';return}
 document.getElementById('sub').textContent='Keyboard and mouse on '+(s.active?(s.machines.find(m=>m.fingerprint==s.active)||{name:'?'}).name:s.this_pc);
 const a=document.getElementById('app');a.innerHTML='';
 if(s.host){a.append(h('Keyboard and mouse'));a.append(b(s.this_pc,'a=home',!s.active));
  for(const m of s.machines){const e=b(m.name,'a=go&m='+encodeURIComponent(m.fingerprint),s.active==m.fingerprint,!m.connected);const d=document.createElement('span');d.className='dot'+(m.connected?' ok':'');e.prepend(d);a.append(e)}
  a.append(b('Back to the previous machine','a=back'))}
 if(s.scenes.length){a.append(h('Monitors that follow'));a.append(b('Each monitor\'s own setting','a=scene&s=',!s.active_scene));for(const n of s.scenes)a.append(b(n,'a=scene&s='+encodeURIComponent(n),s.active_scene==n))}
 if(s.has_presets){a.append(h('Brightness'));const r=document.createElement('div');r.className='row';r.append(b('Day','a=day'));r.append(b('Night','a=night'));a.append(r)}
 if(s.machines.length){a.append(h('Machines'));for(const m of s.machines){const r=document.createElement('div');r.className='row';r.append(b('Lock '+m.name,'a=lock&m='+encodeURIComponent(m.fingerprint),false,!m.connected));if(m.can_wake)r.append(b('Wake '+m.name,'a=wake&m='+encodeURIComponent(m.fingerprint),false,m.connected));a.append(r)}}
}
load();setInterval(load,3000);
</script></body></html>"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn live() -> LiveState {
        LiveState {
            this_pc: "PC".into(),
            host: true,
            active: None,
            machines: vec![RemoteMachine {
                fingerprint: "AA:BB".into(),
                name: "LAPTOP".into(),
                connected: true,
                can_wake: true,
            }],
            scenes: vec!["AOC only".into()],
            active_scene: String::new(),
            has_presets: true,
        }
    }

    #[test]
    fn the_key_is_required() {
        let l = live();
        assert_eq!(handle("GET / HTTP/1.1", "secret", &l).status, 403);
        assert_eq!(handle("GET /?k=wrong HTTP/1.1", "secret", &l).status, 403);
        assert_eq!(handle("GET /?k=secre HTTP/1.1", "secret", &l).status, 403);
        assert_eq!(
            handle("GET /?k=secret HTTP/1.1", "", &l).status,
            403,
            "no key set: closed"
        );
        let page = handle("GET /?k=secret HTTP/1.1", "secret", &l);
        assert_eq!(page.status, 200);
        assert!(page.body.contains("<title>DeskBridge remote</title>"));
        assert_eq!(
            handle("DELETE /?k=secret HTTP/1.1", "secret", &l).status,
            405
        );
    }

    #[test]
    fn actions_are_parsed_and_checked() {
        let l = live();
        let act = |q: &str| handle(&format!("POST /do?k=s&{q} HTTP/1.1"), "s", &l).action;
        assert_eq!(
            act("a=go&m=AA%3ABB"),
            Some(Action::Go(Some("AA:BB".into())))
        );
        assert_eq!(act("a=go&m=ZZ"), None, "unknown machine");
        assert_eq!(act("a=home"), Some(Action::Go(None)));
        assert_eq!(act("a=back"), Some(Action::Back));
        assert_eq!(act("a=lock&m=AA:BB"), Some(Action::Lock("AA:BB".into())));
        assert_eq!(act("a=wake&m=AA:BB"), Some(Action::Wake("AA:BB".into())));
        assert_eq!(
            act("a=scene&s=AOC+only"),
            Some(Action::Scene("AOC only".into()))
        );
        assert_eq!(act("a=scene&s="), Some(Action::Scene(String::new())));
        assert_eq!(act("a=scene&s=Nope"), None);
        assert_eq!(act("a=night"), Some(Action::Preset { night: true }));
        assert_eq!(act("a=format-c"), None);
        let state = handle("GET /state?k=s HTTP/1.1", "s", &l);
        assert!(state.body.contains("\"LAPTOP\""));
    }

    #[test]
    fn served_over_http() {
        let state = Arc::new(Mutex::new(live()));
        let got = Arc::new(Mutex::new(Vec::new()));
        let g2 = got.clone();
        let r = start(0, "k123".into(), state, move |a| g2.lock().unwrap().push(a)).unwrap();
        let get = |path: &str| {
            let mut s = TcpStream::connect(("127.0.0.1", r.port)).unwrap();
            write!(s, "GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
            let mut out = String::new();
            s.read_to_string(&mut out).unwrap();
            out
        };
        assert!(get("/?k=bad").starts_with("HTTP/1.1 403"));
        assert!(get("/state?k=k123").contains("\"this_pc\":\"PC\""));
        assert!(get("/do?k=k123&a=back").starts_with("HTTP/1.1 200"));
        assert_eq!(*got.lock().unwrap(), vec![Action::Back]);
        assert_eq!(new_key().len(), 32);
        assert_ne!(new_key(), new_key());
    }
}
