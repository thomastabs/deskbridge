//! The network link between the two machines: one TLS connection on the LAN.
//!
//! The client (the machine receiving input) listens; the host (the machine
//! with the keyboard and mouse) connects and reconnects automatically. Both
//! sides send a heartbeat every second and drop the link after 5 seconds of
//! silence. The link runs on its own thread with a small tokio runtime.

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, watch};
use tokio_rustls::{TlsAcceptor, TlsConnector};

use crate::config::Role;
use crate::identity::{self, Identity};
use crate::protocol::{self, Message, PROTOCOL_VERSION};
use crate::tls;

const HEARTBEAT: Duration = Duration::from_secs(1);
const PEER_TIMEOUT: Duration = Duration::from_secs(5);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const RETRY_DELAY: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkStatus {
    Stopped,
    Listening {
        port: u16,
    },
    Connecting {
        addr: String,
    },
    Connected {
        /// "name (address)"
        peer: String,
        /// The peer's app version, empty for 0.2.x.
        version: String,
        /// The peer's certificate fingerprint (who it is).
        fingerprint: String,
    },
}

impl LinkStatus {
    pub fn is_connected(&self) -> bool {
        matches!(self, LinkStatus::Connected { .. })
    }
}

#[derive(Debug, Clone)]
pub enum LinkEvent {
    Status(LinkStatus),
    Message(Message),
    Log(String),
}

pub struct LinkParams {
    pub role: Role,
    pub peer_addr: String,
    /// Port to listen on (client) or connect to (host).
    pub port: u16,
    /// Interface to listen on (client only).
    pub bind_addr: String,
    /// Host: the one machine to connect to. Client: every machine allowed in.
    pub peer_fingerprints: Vec<String>,
    pub name: String,
    pub identity: Arc<Identity>,
}

type Emit = Arc<dyn Fn(LinkEvent) + Send + Sync>;

/// A running link. Dropping it stops the link.
pub struct Link {
    out: mpsc::UnboundedSender<Message>,
    stop: watch::Sender<bool>,
}

impl Link {
    pub fn start(params: LinkParams, on_event: impl Fn(LinkEvent) + Send + Sync + 'static) -> Link {
        let (out, out_rx) = mpsc::unbounded_channel();
        let (stop, stop_rx) = watch::channel(false);
        let emit: Emit = Arc::new(on_event);
        thread::Builder::new()
            .name("deskbridge-link".into())
            .spawn(move || {
                let rt = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt,
                    Err(e) => {
                        emit(LinkEvent::Log(format!("link: cannot start runtime: {e}")));
                        return;
                    }
                };
                rt.block_on(run(params, out_rx, stop_rx, emit));
            })
            .expect("spawning the link thread");
        Link { out, stop }
    }

    /// Queue a message for the peer. Dropped silently while disconnected.
    pub fn send(&self, msg: Message) {
        let _ = self.out.send(msg);
    }

    /// A handle other threads can send through (file transfers).
    pub fn sender(&self) -> Arc<dyn Fn(Message) + Send + Sync> {
        let out = self.out.clone();
        Arc::new(move |m| {
            let _ = out.send(m);
        })
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        let _ = self.stop.send(true);
    }
}

async fn run(
    p: LinkParams,
    mut out_rx: mpsc::UnboundedReceiver<Message>,
    mut stop_rx: watch::Receiver<bool>,
    emit: Emit,
) {
    let result = match p.role {
        Role::Client => listen(&p, &mut out_rx, &mut stop_rx, &emit).await,
        Role::Host => connect(&p, &mut out_rx, &mut stop_rx, &emit).await,
    };
    if let Err(e) = result {
        emit(LinkEvent::Log(format!("link stopped: {e:#}")));
    }
    emit(LinkEvent::Status(LinkStatus::Stopped));
}

async fn listen(
    p: &LinkParams,
    out_rx: &mut mpsc::UnboundedReceiver<Message>,
    stop_rx: &mut watch::Receiver<bool>,
    emit: &Emit,
) -> anyhow::Result<()> {
    let acceptor = TlsAcceptor::from(tls::server_config(&p.identity, &p.peer_fingerprints)?);
    let listener = TcpListener::bind((p.bind_addr.as_str(), p.port)).await?;
    let port = listener.local_addr()?.port();
    loop {
        emit(LinkEvent::Status(LinkStatus::Listening { port }));
        let (tcp, addr) = tokio::select! {
            r = listener.accept() => r?,
            _ = stop_rx.changed() => return Ok(()),
        };
        let _ = tcp.set_nodelay(true);
        let accepted = tokio::select! {
            r = tokio::time::timeout(CONNECT_TIMEOUT, acceptor.accept(tcp)) => r,
            _ = stop_rx.changed() => return Ok(()),
        };
        match accepted {
            Ok(Ok(stream)) => {
                let fp = stream
                    .get_ref()
                    .1
                    .peer_certificates()
                    .and_then(|c| c.first())
                    .map(|c| identity::fingerprint(c))
                    .unwrap_or_default();
                session(stream, addr.to_string(), fp, p, out_rx, stop_rx, emit).await
            }
            Ok(Err(e)) => emit(LinkEvent::Log(format!(
                "rejected connection from {addr}: {e}"
            ))),
            Err(_) => emit(LinkEvent::Log(format!(
                "TLS handshake with {addr} timed out"
            ))),
        }
        if *stop_rx.borrow() {
            return Ok(());
        }
    }
}

async fn connect(
    p: &LinkParams,
    out_rx: &mut mpsc::UnboundedReceiver<Message>,
    stop_rx: &mut watch::Receiver<bool>,
    emit: &Emit,
) -> anyhow::Result<()> {
    let target = p.peer_fingerprints.first().cloned().unwrap_or_default();
    let connector = TlsConnector::from(tls::client_config(&p.identity, &target)?);
    let addr = format!("{}:{}", p.peer_addr.trim(), p.port);
    let mut last_error = String::new();
    loop {
        emit(LinkEvent::Status(LinkStatus::Connecting {
            addr: addr.clone(),
        }));
        let attempt = async {
            let tcp = TcpStream::connect(&addr).await?;
            let _ = tcp.set_nodelay(true);
            let name = rustls::pki_types::ServerName::try_from(tls::SERVER_NAME)?.to_owned();
            let stream = connector.connect(name, tcp).await?;
            anyhow::Ok(stream)
        };
        let result = tokio::select! {
            r = tokio::time::timeout(CONNECT_TIMEOUT, attempt) => r,
            _ = stop_rx.changed() => return Ok(()),
        };
        match result {
            Ok(Ok(stream)) => {
                last_error.clear();
                session(
                    stream,
                    addr.clone(),
                    identity::normalize(&target),
                    p,
                    out_rx,
                    stop_rx,
                    emit,
                )
                .await;
            }
            Ok(Err(e)) => {
                let msg = format!("cannot connect to {addr}: {e:#}");
                if msg != last_error {
                    emit(LinkEvent::Log(msg.clone()));
                    last_error = msg;
                }
            }
            Err(_) => {
                let msg = format!("connecting to {addr} timed out");
                if msg != last_error {
                    emit(LinkEvent::Log(msg.clone()));
                    last_error = msg;
                }
            }
        }
        if *stop_rx.borrow() {
            return Ok(());
        }
        tokio::select! {
            _ = tokio::time::sleep(RETRY_DELAY) => {}
            _ = stop_rx.changed() => return Ok(()),
        }
    }
}

async fn write_msg<W: AsyncWrite + Unpin>(w: &mut W, msg: &Message) -> anyhow::Result<()> {
    w.write_all(protocol::encode(msg)?.as_bytes()).await?;
    w.flush().await?;
    Ok(())
}

/// Runs one connected session until it ends, then reports the disconnect.
#[allow(clippy::too_many_arguments)]
async fn session<S>(
    stream: S,
    addr: String,
    fingerprint: String,
    p: &LinkParams,
    out_rx: &mut mpsc::UnboundedReceiver<Message>,
    stop_rx: &mut watch::Receiver<bool>,
    emit: &Emit,
) where
    S: AsyncRead + AsyncWrite + Unpin,
{
    // Anything queued while disconnected is stale.
    while out_rx.try_recv().is_ok() {}

    let (reader, mut writer) = tokio::io::split(stream);
    let mut lines = BufReader::new(reader).lines();

    let hello = Message::Hello {
        version: PROTOCOL_VERSION,
        name: p.name.clone(),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
    };
    if let Err(e) = write_msg(&mut writer, &hello).await {
        emit(LinkEvent::Log(format!("{addr}: handshake failed: {e:#}")));
        return;
    }
    let (peer_name, peer_version) = match tokio::time::timeout(PEER_TIMEOUT, lines.next_line())
        .await
    {
        Ok(Ok(Some(line))) => match protocol::decode(&line) {
            Ok(Message::Hello {
                version,
                name,
                app_version,
            }) if version == PROTOCOL_VERSION => (name, app_version),
            Ok(Message::Hello { version, .. }) => {
                emit(LinkEvent::Log(format!(
                    "{addr}: protocol version {version} does not match ours ({PROTOCOL_VERSION}); update both machines"
                )));
                return;
            }
            _ => {
                emit(LinkEvent::Log(format!("{addr}: unexpected first message")));
                return;
            }
        },
        _ => {
            emit(LinkEvent::Log(format!("{addr}: no hello from peer")));
            return;
        }
    };

    let peer = format!("{peer_name} ({addr})");
    emit(LinkEvent::Log(format!("connected to {peer}")));
    emit(LinkEvent::Status(LinkStatus::Connected {
        peer: peer.clone(),
        version: peer_version,
        fingerprint,
    }));

    let mut heartbeat = tokio::time::interval(HEARTBEAT);
    let mut last_seen = Instant::now();
    let reason: String = loop {
        tokio::select! {
            // `next_line` is cancel safe, so losing the race to another branch is fine.
            line = lines.next_line() => match line {
                Ok(Some(line)) => {
                    last_seen = Instant::now();
                    match protocol::decode(&line) {
                        Ok(Message::Heartbeat) => {}
                        Ok(msg) => emit(LinkEvent::Message(msg)),
                        Err(e) => emit(LinkEvent::Log(format!("ignored a bad message: {e}"))),
                    }
                }
                Ok(None) => break "peer closed the connection".into(),
                Err(e) => break format!("read error: {e}"),
            },
            msg = out_rx.recv() => match msg {
                Some(msg) => if let Err(e) = write_msg(&mut writer, &msg).await {
                    break format!("write error: {e:#}");
                },
                None => break "link shut down".into(),
            },
            _ = heartbeat.tick() => {
                if last_seen.elapsed() > PEER_TIMEOUT {
                    break "peer stopped responding".into();
                }
                if let Err(e) = write_msg(&mut writer, &Message::Heartbeat).await {
                    break format!("write error: {e:#}");
                }
            }
            _ = stop_rx.changed() => {
                let _ = writer.shutdown().await;
                break "stopped".into();
            }
        }
    };
    emit(LinkEvent::Log(format!(
        "disconnected from {peer}: {reason}"
    )));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc as std_mpsc;

    use crate::identity;

    fn temp_identity(tag: &str) -> Arc<Identity> {
        let dir =
            std::env::temp_dir().join(format!("deskbridge-link-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Arc::new(identity::load_or_create(&dir).unwrap())
    }

    fn wait_for(
        rx: &std_mpsc::Receiver<LinkEvent>,
        mut pred: impl FnMut(&LinkEvent) -> bool,
    ) -> Option<LinkEvent> {
        let deadline = Instant::now() + Duration::from_secs(10);
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            match rx.recv_timeout(left) {
                Ok(ev) if pred(&ev) => return Some(ev),
                Ok(_) => continue,
                Err(_) => return None,
            }
        }
        None
    }

    fn start(
        role: Role,
        port: u16,
        me: &Arc<Identity>,
        peer_fp: &str,
    ) -> (Link, std_mpsc::Receiver<LinkEvent>) {
        let (tx, rx) = std_mpsc::channel();
        let link = Link::start(
            LinkParams {
                role,
                peer_addr: "127.0.0.1".into(),
                port,
                bind_addr: "127.0.0.1".into(),
                peer_fingerprints: vec![peer_fp.into()],
                name: format!("{role:?}"),
                identity: me.clone(),
            },
            move |ev| {
                let _ = tx.send(ev);
            },
        );
        (link, rx)
    }

    fn free_port() -> u16 {
        std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port()
    }

    #[test]
    fn paired_machines_connect_and_exchange_messages() {
        let host_id = temp_identity("host-ok");
        let client_id = temp_identity("client-ok");
        let port = free_port();

        let (client, client_rx) = start(Role::Client, port, &client_id, &host_id.fingerprint);
        wait_for(&client_rx, |e| {
            matches!(e, LinkEvent::Status(LinkStatus::Listening { .. }))
        })
        .expect("client listening");
        let (host, host_rx) = start(Role::Host, port, &host_id, &client_id.fingerprint);

        wait_for(
            &host_rx,
            |e| matches!(e, LinkEvent::Status(s) if s.is_connected()),
        )
        .expect("host connected");
        wait_for(
            &client_rx,
            |e| matches!(e, LinkEvent::Status(s) if s.is_connected()),
        )
        .expect("client connected");

        let key = Message::KeyEvent {
            scancode: 0x1E,
            extended: false,
            pressed: true,
        };
        host.send(key.clone());
        let got = wait_for(&client_rx, |e| matches!(e, LinkEvent::Message(_)))
            .expect("client got a message");
        assert!(matches!(got, LinkEvent::Message(m) if m == key));

        client.send(Message::Leave {
            pos: 0.5,
            plan: vec![],
        });
        let got =
            wait_for(&host_rx, |e| matches!(e, LinkEvent::Message(_))).expect("host got a message");
        assert!(matches!(got, LinkEvent::Message(Message::Leave { .. })));

        drop(client);
        wait_for(
            &host_rx,
            |e| matches!(e, LinkEvent::Log(l) if l.contains("disconnected")),
        )
        .expect("host saw the disconnect");
        drop(host);
    }

    #[test]
    fn wrong_fingerprint_is_rejected() {
        let host_id = temp_identity("host-bad");
        let client_id = temp_identity("client-bad");
        let stranger = temp_identity("stranger");
        let port = free_port();

        // The client expects a different machine, so it must refuse the host.
        let (_client, client_rx) = start(Role::Client, port, &client_id, &stranger.fingerprint);
        wait_for(&client_rx, |e| {
            matches!(e, LinkEvent::Status(LinkStatus::Listening { .. }))
        })
        .expect("client listening");
        let (_host, host_rx) = start(Role::Host, port, &host_id, &client_id.fingerprint);

        wait_for(
            &client_rx,
            |e| matches!(e, LinkEvent::Log(l) if l.contains("rejected")),
        )
        .expect("client rejected the host");
        let connected = wait_for(
            &host_rx,
            |e| matches!(e, LinkEvent::Status(s) if s.is_connected()),
        );
        assert!(connected.is_none(), "host must not get a session");
    }
}
