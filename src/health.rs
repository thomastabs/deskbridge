//! "Is everything working?" — the health check, and plain explanations for
//! the errors DeskBridge logs.
//!
//! Both are pure functions over data the app already has, so every rule is
//! unit-tested.

use std::collections::HashMap;

use serde::Serialize;

use crate::config::{Config, Role, NOT_CONNECTED};
use crate::i18n::{tr, trf};
use crate::identity;
use crate::link::LinkStatus;
use crate::monitor::{self, MonitorInfo};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Level {
    Ok,
    Warning,
    Problem,
}

/// Something DeskBridge can do about a finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Fix {
    /// Add a Windows Firewall rule for DeskBridge (administrator prompt).
    Firewall,
    RestartLink,
    OpenMachines,
    OpenMonitors,
    InstallUpdate,
    RestartAsAdmin,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Finding {
    pub level: Level,
    pub text: String,
    pub fix: Option<Fix>,
}

fn ok(text: String) -> Finding {
    Finding {
        level: Level::Ok,
        text,
        fix: None,
    }
}

fn warn(text: String, fix: Option<Fix>) -> Finding {
    Finding {
        level: Level::Warning,
        text,
        fix,
    }
}

fn problem(text: String, fix: Option<Fix>) -> Finding {
    Finding {
        level: Level::Problem,
        text,
        fix,
    }
}

/// What a machine announces on the network.
#[derive(Debug, Clone)]
pub struct Seen {
    pub online: bool,
    pub version: String,
}

/// Everything the check looks at.
pub struct Snapshot<'a> {
    pub cfg: &'a Config,
    pub identity_ok: bool,
    pub statuses: &'a HashMap<String, LinkStatus>,
    pub monitors: &'a [MonitorInfo],
    /// By fingerprint.
    pub seen: HashMap<String, Seen>,
    /// `None` = not known (link not started).
    pub capture_ok: Option<bool>,
    pub my_version: &'a str,
    pub update: Option<String>,
    pub elevated: bool,
    /// ERROR lines in the recent log.
    pub recent_errors: usize,
    /// False when the link state is unknown (command-line report): the
    /// link checks are left out.
    pub link_known: bool,
}

impl Snapshot<'_> {
    fn connected(&self, fp: &str) -> Option<&str> {
        self.statuses.iter().find_map(|(k, s)| match s {
            LinkStatus::Connected {
                fingerprint,
                version,
                ..
            } if k == fp || identity::normalize(fingerprint) == fp => Some(version.as_str()),
            _ => None,
        })
    }
}

pub fn check(s: &Snapshot) -> Vec<Finding> {
    let mut out = Vec::new();
    let host = s.cfg.role == Role::Host;

    if !s.identity_ok {
        out.push(problem(
            tr("This PC's identity (its encryption key) could not be loaded. Check that %APPDATA%\\DeskBridge can be written.").into(),
            None,
        ));
    }

    // Machines and links.
    if s.cfg.machines.is_empty() {
        out.push(problem(
            tr("No machines added yet: add the other computer in the Machines tab (on both computers).").into(),
            Some(Fix::OpenMachines),
        ));
    }
    let running = s
        .statuses
        .values()
        .any(|st| !matches!(st, LinkStatus::Stopped));
    if !s.cfg.machines.is_empty() && !running && s.link_known {
        out.push(warn(
            tr("The link is not running: start it in Settings.").into(),
            Some(Fix::RestartLink),
        ));
    }
    for m in s.cfg.machines.iter().filter(|_| s.link_known) {
        let fp = identity::normalize(&m.fingerprint);
        if fp.is_empty() {
            out.push(problem(
                trf(
                    "{0} has no fingerprint: remove it and add it again.",
                    &[&m.name],
                ),
                Some(Fix::OpenMachines),
            ));
            continue;
        }
        let seen = s.seen.get(&fp);
        if let Some(x) = seen.filter(|x| x.online && s.connected(&fp).is_none()) {
            if !x.version.is_empty() && x.version != s.my_version {
                out.push(warn(
                    trf(
                        "{0} runs DeskBridge {1}, this PC runs {2}: update both to the same version.",
                        &[&m.name, &x.version, &s.my_version],
                    ),
                    Some(Fix::InstallUpdate),
                ));
            }
        }
        match s.connected(&fp) {
            Some(v) if !v.is_empty() && v != s.my_version => out.push(warn(
                trf(
                    "{0} runs DeskBridge {1}, this PC runs {2}: update both to the same version.",
                    &[&m.name, &v, &s.my_version],
                ),
                Some(Fix::InstallUpdate),
            )),
            Some(_) => out.push(ok(trf("{0} is connected.", &[&m.name]))),
            None if !running => {}
            None if seen.is_some_and(|x| x.online) => out.push(problem(
                trf(
                    "{0} is on the network but not connecting. Windows Firewall is the usual cause; also check it lists this PC in its Machines tab.",
                    &[&m.name],
                ),
                Some(Fix::Firewall),
            )),
            None if host && !m.connect => {}
            None => out.push(warn(
                trf(
                    "{0} is not reachable: is it on, awake, on the same network, with DeskBridge running?",
                    &[&m.name],
                ),
                None,
            )),
        }
    }

    // Monitors.
    if s.monitors.is_empty() {
        out.push(warn(
            tr("No monitors answer DDC/CI. Turn on DDC/CI in each monitor's menu; some docks and adapters block it.").into(),
            Some(Fix::OpenMonitors),
        ));
    }
    for mon in s.monitors {
        if monitor::is_unidentified(&mon.id) {
            out.push(warn(
                tr("A monitor did not report its model, so it cannot be set up.").into(),
                Some(Fix::OpenMonitors),
            ));
            continue;
        }
        if mon.current_input.is_none() {
            out.push(warn(
                trf(
                    "{0} does not answer when asked for its input (DDC/CI may be off).",
                    &[&mon.name],
                ),
                Some(Fix::OpenMonitors),
            ));
        }
        if !host {
            continue;
        }
        let Some(p) = s.cfg.profiles.get(&mon.id) else {
            out.push(warn(
                trf("{0} has no inputs set yet.", &[&mon.name]),
                Some(Fix::OpenMonitors),
            ));
            continue;
        };
        let wired: Vec<&str> = s
            .cfg
            .machines
            .iter()
            .filter(|m| p.input_for(&m.fingerprint) != NOT_CONNECTED)
            .map(|m| m.name.as_str())
            .collect();
        for m in &s.cfg.machines {
            let v = p.input_for(&m.fingerprint);
            if v != NOT_CONNECTED && v == p.local {
                out.push(problem(
                    trf(
                        "{0}: {1} is set to the same input as this PC, so switching does nothing.",
                        &[&mon.name, &m.name],
                    ),
                    Some(Fix::OpenMonitors),
                ));
            }
        }
        if wired.is_empty() && !s.cfg.machines.is_empty() {
            out.push(warn(
                trf("{0} is not set to switch to any machine.", &[&mon.name]),
                Some(Fix::OpenMonitors),
            ));
        } else if !wired.is_empty() {
            out.push(ok(trf(
                "{0} switches for {1}.",
                &[&mon.name, &wired.join(", ")],
            )));
        }
    }

    // Keyboard.
    if host {
        match s.capture_ok {
            Some(false) => out.push(problem(
                tr("The keyboard and mouse hook could not start. Restart DeskBridge; security software can block it.").into(),
                Some(Fix::RestartLink),
            )),
            Some(true) => out.push(ok(trf("Hotkey ready: {0}.", &[&s.cfg.hotkey.label()]))),
            None => {}
        }
        let hk = s.cfg.hotkey;
        let plain = !(hk.ctrl || hk.alt || hk.win) && (0x30..=0x5A).contains(&hk.vk);
        if plain {
            out.push(warn(
                trf(
                    "The hotkey {0} is a plain letter or number, so it switches while you type. Add Ctrl or Alt.",
                    &[&hk.label()],
                ),
                None,
            ));
        }
    } else if !s.elevated && cfg!(windows) {
        out.push(warn(
            tr("DeskBridge is not running as administrator here, so it cannot type into administrator windows (Task Manager, installers).").into(),
            Some(Fix::RestartAsAdmin),
        ));
    }

    if let Some(v) = &s.update {
        out.push(warn(
            trf("DeskBridge {0} is available.", &[v]),
            Some(Fix::InstallUpdate),
        ));
    }
    if s.recent_errors > 0 {
        out.push(warn(
            trf(
                "{0} error(s) in the log recently: the Log tab explains each one.",
                &[&s.recent_errors],
            ),
            None,
        ));
    }
    // Problems first.
    out.sort_by_key(|f| match f.level {
        Level::Problem => 0,
        Level::Warning => 1,
        Level::Ok => 2,
    });
    out
}

/// `deskbridge.exe --health-report <file>`: what the test scripts read.
#[derive(Debug, Serialize)]
pub struct Report {
    pub app_version: String,
    pub role: String,
    pub machine_name: String,
    pub elevated: bool,
    pub machines: Vec<MachineProbe>,
    pub monitors: Vec<MonitorProbe>,
    /// Client: whether the link port could be opened (false usually means
    /// DeskBridge is already running and listening, which is good).
    pub port_free: Option<bool>,
    pub findings: Vec<Finding>,
}

#[derive(Debug, Serialize)]
pub struct MachineProbe {
    pub name: String,
    pub address: String,
    pub port: u16,
    /// Host: a TCP connection to the machine's link port worked.
    pub reachable: Option<bool>,
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct MonitorProbe {
    pub id: String,
    pub current_input: Option<u16>,
    pub supported_inputs: Vec<u16>,
    pub brightness: Option<(u16, u16)>,
}

/// Checks what can be checked without the app running: settings, monitors
/// and whether each machine's link port answers.
pub fn report(cfg: &Config, identity_ok: bool) -> Report {
    use std::net::{TcpListener, TcpStream, ToSocketAddrs};
    use std::time::Duration;
    let monitors = monitor::scan();
    let host = cfg.role == Role::Host;
    let machines = cfg
        .machines
        .iter()
        .map(|m| {
            let port = if m.port == 0 { cfg.port } else { m.port };
            let (reachable, error) = if host && !m.address.trim().is_empty() {
                let addr = format!("{}:{port}", m.address.trim());
                match addr.to_socket_addrs().map(|mut a| a.next()) {
                    Ok(Some(sa)) => match TcpStream::connect_timeout(&sa, Duration::from_secs(2)) {
                        Ok(_) => (Some(true), None),
                        Err(e) => (Some(false), Some(e.to_string())),
                    },
                    Ok(None) => (Some(false), Some("address not found".into())),
                    Err(e) => (Some(false), Some(e.to_string())),
                }
            } else {
                (None, None)
            };
            MachineProbe {
                name: m.name.clone(),
                address: m.address.clone(),
                port,
                reachable,
                error,
            }
        })
        .collect();
    let port_free = (!host).then(|| TcpListener::bind(("0.0.0.0", cfg.port)).is_ok());
    let findings = check(&Snapshot {
        cfg,
        identity_ok,
        statuses: &HashMap::new(),
        monitors: &monitors,
        seen: HashMap::new(),
        capture_ok: None,
        my_version: crate::updater::CURRENT_VERSION,
        update: None,
        elevated: crate::elevate::is_elevated(),
        recent_errors: 0,
        link_known: false,
    });
    Report {
        app_version: crate::updater::CURRENT_VERSION.into(),
        role: format!("{:?}", cfg.role),
        machine_name: cfg.machine_name.clone(),
        elevated: crate::elevate::is_elevated(),
        machines,
        monitors: monitors
            .iter()
            .map(|m| MonitorProbe {
                id: m.id.clone(),
                current_input: m.current_input,
                supported_inputs: m.supported_inputs.clone(),
                brightness: m.brightness,
            })
            .collect(),
        port_free,
        findings,
    }
}

/// A likely cause, and a fix, for a log line.
#[derive(Debug, Clone, PartialEq)]
pub struct Explanation {
    pub cause: &'static str,
    pub fix: Option<Fix>,
}

pub fn explain(line: &str) -> Option<Explanation> {
    let l = line.to_lowercase();
    let e = |cause, fix| Some(Explanation { cause, fix });
    if l.contains("does not match the paired fingerprint") || l.contains("handshake failed") {
        return e(
            tr("The two computers do not recognise each other (one was reinstalled, or it was added on one side only). Remove it and add it again on both computers."),
            Some(Fix::OpenMachines),
        );
    }
    if l.contains("rejected connection from") {
        return e(
            tr("A computer that is not in your machines list tried to connect. If it is yours, add it in the Machines tab."),
            Some(Fix::OpenMachines),
        );
    }
    if l.contains("protocol version") {
        return e(
            tr("The computers run different DeskBridge versions. Update both."),
            Some(Fix::InstallUpdate),
        );
    }
    if l.contains("cannot connect to")
        && (l.contains("refused") || l.contains("10061") || l.contains("actively"))
    {
        return e(
            tr("Nothing is listening on the other computer: DeskBridge is not running there, its link is stopped, or Windows Firewall blocks it."),
            Some(Fix::Firewall),
        );
    }
    if (l.contains("connecting to") && l.contains("timed out"))
        || (l.contains("cannot connect to")
            && (l.contains("unreachable") || l.contains("10060") || l.contains("10065")))
    {
        return e(
            tr("The other computer did not answer: it is off or asleep, on another network, the address changed, or its firewall drops the connection."),
            Some(Fix::Firewall),
        );
    }
    if l.contains("no longer sees this monitor") {
        return e(
            tr("The monitor is showing another computer, so this one cannot reach it. Switch from there, or press the monitor's input button."),
            None,
        );
    }
    if l.contains("could not set") || l.contains("ddc") || l.contains("input not readable") {
        return e(
            tr("The monitor did not accept the command. Turn on DDC/CI in its menu; some docks, hubs and adapters block it."),
            Some(Fix::OpenMonitors),
        );
    }
    if l.contains("capture unavailable") {
        return e(
            tr("The keyboard hook could not start. Restart DeskBridge; security software can block it."),
            Some(Fix::RestartLink),
        );
    }
    if l.contains("access is denied") || l.contains("access denied") {
        return e(
            tr("Windows refused: this needs administrator rights."),
            Some(Fix::RestartAsAdmin),
        );
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Hotkey, InputProfile, Machine};

    const FP: &str = "AA:BB";

    fn base() -> Config {
        let mut cfg = Config {
            role: Role::Host,
            ..Config::default()
        };
        cfg.machines.push(Machine {
            name: "LAPTOP".into(),
            fingerprint: FP.into(),
            ..Machine::default()
        });
        let mut p = InputProfile {
            local: 0x0F,
            ..InputProfile::default()
        };
        p.set_input_for(FP, 0x11);
        cfg.profiles.insert("AOC".into(), p);
        cfg
    }

    fn mon() -> MonitorInfo {
        MonitorInfo {
            id: "AOC".into(),
            name: "AOC".into(),
            current_input: Some(0x0F),
            supported_inputs: vec![],
            brightness: None,
            contrast: None,
        }
    }

    fn connected(version: &str) -> HashMap<String, LinkStatus> {
        HashMap::from([(
            identity::normalize(FP),
            LinkStatus::Connected {
                peer: "LAPTOP".into(),
                version: version.into(),
                fingerprint: FP.into(),
            },
        )])
    }

    fn run(
        cfg: &Config,
        statuses: &HashMap<String, LinkStatus>,
        monitors: &[MonitorInfo],
    ) -> Vec<Finding> {
        check(&Snapshot {
            cfg,
            identity_ok: true,
            statuses,
            monitors,
            seen: HashMap::new(),
            capture_ok: Some(true),
            my_version: "0.8.0",
            update: None,
            elevated: true,
            recent_errors: 0,
            link_known: true,
        })
    }

    #[test]
    fn a_working_setup_is_all_green() {
        crate::i18n::set_language(crate::config::Language::English);
        let f = run(&base(), &connected("0.8.0"), &[mon()]);
        assert!(f.iter().all(|x| x.level == Level::Ok), "{f:#?}");
        assert!(f.iter().any(|x| x.text == "LAPTOP is connected."));
        assert!(f.iter().any(|x| x.text == "AOC switches for LAPTOP."));
    }

    #[test]
    fn version_mismatch_and_same_input_are_flagged() {
        let mut cfg = base();
        cfg.profiles.get_mut("AOC").unwrap().set_input_for(FP, 0x0F);
        let f = run(&cfg, &connected("0.7.0"), &[mon()]);
        assert_eq!(f[0].level, Level::Problem, "problems come first");
        assert!(f.iter().any(|x| x.fix == Some(Fix::InstallUpdate)));
        assert!(f
            .iter()
            .any(|x| x.level == Level::Problem && x.fix == Some(Fix::OpenMonitors)));
    }

    #[test]
    fn seen_but_not_connecting_points_at_the_firewall() {
        let cfg = base();
        let statuses = HashMap::from([(
            identity::normalize(FP),
            LinkStatus::Connecting {
                addr: "192.168.1.50:45454".into(),
            },
        )]);
        let mut snap = Snapshot {
            cfg: &cfg,
            identity_ok: true,
            statuses: &statuses,
            monitors: &[],
            seen: HashMap::new(),
            capture_ok: Some(true),
            my_version: "0.8.0",
            update: None,
            elevated: true,
            recent_errors: 0,
            link_known: true,
        };
        snap.seen.insert(
            identity::normalize(FP),
            Seen {
                online: true,
                version: "0.8.0".into(),
            },
        );
        let f = check(&snap);
        assert!(f
            .iter()
            .any(|x| x.level == Level::Problem && x.fix == Some(Fix::Firewall)));
        // No monitors answering is reported too.
        assert!(f.iter().any(|x| x.fix == Some(Fix::OpenMonitors)));
    }

    #[test]
    fn empty_setup_and_bad_hotkey() {
        let cfg = Config {
            role: Role::Host,
            hotkey: Hotkey::key(0x41), // plain "A"
            ..Config::default()
        };
        let f = run(&cfg, &HashMap::new(), &[mon()]);
        assert!(f
            .iter()
            .any(|x| x.level == Level::Problem && x.fix == Some(Fix::OpenMachines)));
        assert!(f.iter().any(|x| x.text.contains("plain letter")));
    }

    #[test]
    fn report_runs_without_the_app() {
        let mut cfg = base();
        cfg.machines[0].address = "127.0.0.1".into();
        // A port nothing listens on: unreachable, with the reason.
        cfg.machines[0].port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let r = report(&cfg, true);
        assert_eq!(r.machines[0].reachable, Some(false));
        assert!(r.machines[0].error.is_some());
        let json = serde_json::to_string(&r).unwrap();
        assert!(json.contains("\"findings\""));
        // A listening port is reachable.
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        cfg.machines[0].port = l.local_addr().unwrap().port();
        assert_eq!(report(&cfg, true).machines[0].reachable, Some(true));
    }

    #[test]
    fn errors_get_causes_and_fixes() {
        let cases = [
            ("LAPTOP: cannot connect to 192.168.1.50:45454: No connection could be made because the target machine actively refused it. (os error 10061)", Some(Fix::Firewall)),
            ("LAPTOP: connecting to 192.168.1.50:45454 timed out", Some(Fix::Firewall)),
            ("192.168.1.50: handshake failed: peer certificate AB does not match the paired fingerprint", Some(Fix::OpenMachines)),
            ("192.168.1.50: protocol version 2 does not match ours (3); update both machines", Some(Fix::InstallUpdate)),
            ("ERROR: AOC: Windows no longer sees this monitor, most likely because...", None),
            ("ERROR: AOC: could not set 0x10: DDC error", Some(Fix::OpenMonitors)),
            ("capture unavailable: hook failed", Some(Fix::RestartLink)),
        ];
        for (line, fix) in cases {
            let e = explain(line).unwrap_or_else(|| panic!("no explanation for {line}"));
            assert_eq!(e.fix, fix, "{line}");
        }
        assert!(explain("keyboard and mouse: LAPTOP").is_none());
    }
}
