//! Native binary remote debugger transport for the `made-in-haven` build.
//!
//! The protocol is length-delimited protobuf over TCP. Lobby and match
//! snapshots have separate requests so the server only collects the page the
//! client asks to view.

use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use crate::{game_debug::ActorKind, game_service::GameService};
use prost::Message;

use super::{Lobby, debugger_protocol as protocol};
use protocol::frame::Body;

#[cfg(test)]
mod tests;

const MAX_CLIENTS: usize = 8;
const ACCEPT_POLL: Duration = Duration::from_millis(20);
const SUBSCRIPTION_INTERVAL: Duration = Duration::from_millis(100);
const READ_IDLE_POLL: Duration = Duration::from_millis(25);

#[derive(Clone)]
enum Subscription {
    Lobby,
    Matches,
    Match(protocol::SubscribeMatch),
    PlayerScript { match_id: String, entity: u32 },
}

pub(super) struct DebugServer {
    addr: SocketAddr,
    stop: mpsc::Sender<()>,
    worker: Option<JoinHandle<io::Result<()>>>,
}

impl DebugServer {
    pub(super) fn bind(port: u16, lobby: Arc<Lobby>) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;
        orpheus_core::log_info!("debugger", "listening on {addr}");
        let (stop, shutdown) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("orpheus-debug-server".into())
            .spawn(move || serve(listener, lobby, shutdown))?;
        Ok(Self {
            addr,
            stop,
            worker: Some(worker),
        })
    }

    pub(super) fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub(super) fn stop(&mut self) -> io::Result<()> {
        if let Some(worker) = self.worker.take() {
            let _ = self.stop.send(());
            worker
                .join()
                .map_err(|_| io::Error::other("debugger server thread panicked"))??;
        }
        Ok(())
    }
}

impl Drop for DebugServer {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

fn serve(listener: TcpListener, lobby: Arc<Lobby>, shutdown: mpsc::Receiver<()>) -> io::Result<()> {
    let mut clients: Vec<(TcpStream, JoinHandle<()>)> = Vec::new();
    let stopping = Arc::new(AtomicBool::new(false));
    while matches!(shutdown.try_recv(), Err(mpsc::TryRecvError::Empty)) {
        clients.retain(|(_, client)| !client.is_finished());
        match listener.accept() {
            Ok((stream, address)) if clients.len() < MAX_CLIENTS => {
                orpheus_core::log_info!("debugger", "accepted client {address}");
                let lobby = Arc::clone(&lobby);
                let stopping = Arc::clone(&stopping);
                let peer = stream.try_clone()?;
                let worker = thread::Builder::new()
                    .name("orpheus-debug-peer".into())
                    .spawn(move || {
                        if let Err(error) = serve_peer(stream, lobby, &stopping) {
                            orpheus_core::log_warn!(
                                "debugger",
                                "client {address} session failed: {error}"
                            );
                        }
                        orpheus_core::log_info!("debugger", "client {address} session ended");
                    })?;
                clients.push((peer, worker));
            }
            Ok((stream, address)) => {
                orpheus_core::log_warn!(
                    "debugger",
                    "rejecting client {address}: client limit reached"
                );
                let _ = stream.shutdown(std::net::Shutdown::Both);
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(ACCEPT_POLL);
            }
            Err(error) => {
                orpheus_core::log_error!("debugger", "listener accept failed: {error}");
                return Err(error);
            }
        }
    }
    stopping.store(true, Ordering::Release);
    for (stream, _) in &clients {
        let _ = stream.shutdown(std::net::Shutdown::Both);
    }
    for (_, client) in clients {
        let _ = client.join();
    }
    orpheus_core::log_info!("debugger", "listener stopped");
    Ok(())
}

fn serve_peer(stream: TcpStream, lobby: Arc<Lobby>, stopping: &AtomicBool) -> io::Result<()> {
    serve_peer_with_state(stream, || snapshot_lobby(&lobby), &lobby.game, stopping)
}

fn serve_peer_with_state(
    stream: TcpStream,
    mut get_lobby: impl FnMut() -> io::Result<protocol::LobbyState>,
    game: &GameService,
    stopping: &AtomicBool,
) -> io::Result<()> {
    let peer = stream.peer_addr().ok();
    orpheus_core::log_debug!("debugger", "starting protocol session peer={peer:?}");
    stream.set_nonblocking(false)?;
    stream.set_nodelay(true)?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;

    write_frame(
        &stream,
        protocol::Frame {
            body: Some(Body::Hello(protocol::Hello {
                protocol: protocol::PROTOCOL_VERSION,
                build: "1.74.0.0.104319".to_owned(),
                capabilities: vec![
                    "lobby".to_owned(),
                    "matches".to_owned(),
                    "match_detail".to_owned(),
                    "match_entities".to_owned(),
                    "player_script".to_owned(),
                ],
            })),
        },
    )?;
    orpheus_core::log_debug!("debugger", "hello sent peer={peer:?}");

    let mut subscription = None;
    let mut next_update = Instant::now();
    loop {
        let frame = match read_frame(&stream, stopping) {
            Ok(Some(frame)) => frame,
            Ok(None) => {
                orpheus_core::log_debug!("debugger", "client closed connection peer={peer:?}");
                return Ok(());
            }
            Err(error) if error.kind() == io::ErrorKind::TimedOut => {
                if stopping.load(Ordering::Acquire) {
                    return Ok(());
                }
                if Instant::now() >= next_update {
                    if let Some(current) = &subscription {
                        match subscribed_snapshot(current, &mut get_lobby, game) {
                            Ok(body) => write_frame(&stream, protocol::Frame { body: Some(body) })?,
                            Err(error) => {
                                subscription = None;
                                write_error(&stream, peer, &error.to_string())?;
                            }
                        }
                    }
                    next_update = Instant::now() + SUBSCRIPTION_INTERVAL;
                }
                continue;
            }
            Err(error) => {
                orpheus_core::log_warn!("debugger", "request read failed peer={peer:?}: {error}");
                return Err(error);
            }
        };
        let request_type = body_type(frame.body.as_ref());
        orpheus_core::log_debug!(
            "debugger",
            "dispatch request peer={peer:?} type={request_type}"
        );
        let Some(body) = frame.body else {
            write_error(&stream, peer, "request frame has no body")?;
            continue;
        };
        let response = match body {
            Body::Hello(_) => Ok(Body::HelloAck(protocol::HelloAck {
                protocol: protocol::PROTOCOL_VERSION,
            })),
            Body::GetLobby(_) => collect(&mut get_lobby).map(Body::LobbyState),
            Body::GetMatches(_) => collect(|| snapshot_matches(game)).map(Body::MatchesState),
            Body::GetMatch(query) => {
                collect(|| snapshot_match(game, query.id, query.entities_only))
                    .map(Body::MatchState)
            }
            Body::SubscribeLobby(_) => {
                subscription = Some(Subscription::Lobby);
                next_update = Instant::now() + SUBSCRIPTION_INTERVAL;
                collect(&mut get_lobby).map(Body::LobbyState)
            }
            Body::SubscribeMatches(_) => {
                subscription = Some(Subscription::Matches);
                next_update = Instant::now() + SUBSCRIPTION_INTERVAL;
                collect(|| snapshot_matches(game)).map(Body::MatchesState)
            }
            Body::SubscribeMatch(query) => {
                subscription = Some(Subscription::Match(query.clone()));
                next_update = Instant::now() + SUBSCRIPTION_INTERVAL;
                collect(|| snapshot_match(game, query.id, query.entities_only))
                    .map(Body::MatchState)
            }
            Body::SubscribePlayerScript(query) => {
                let entity = u32::try_from(query.entity).map_err(|_| {
                    io::Error::new(io::ErrorKind::InvalidInput, "Invalid player entity")
                });
                match entity {
                    Ok(entity) => {
                        subscription = Some(Subscription::PlayerScript {
                            match_id: query.match_id.clone(),
                            entity,
                        });
                        next_update = Instant::now() + SUBSCRIPTION_INTERVAL;
                        collect(|| snapshot_player_script(game, query.match_id, entity))
                            .map(Body::PlayerScriptState)
                    }
                    Err(error) => Err(error),
                }
            }
            Body::Unsubscribe(_) => {
                subscription = None;
                continue;
            }
            Body::Ping(_) => Ok(Body::Pong(protocol::Pong {})),
            Body::Disconnect(_) => {
                orpheus_core::log_debug!("debugger", "client requested disconnect peer={peer:?}");
                return Ok(());
            }
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "unexpected response frame",
            )),
        };
        match response {
            Ok(body) => {
                orpheus_core::log_debug!(
                    "debugger",
                    "response ready peer={peer:?} type={}",
                    body_type(Some(&body))
                );
                write_frame(&stream, protocol::Frame { body: Some(body) })?;
            }
            Err(error) => {
                orpheus_core::log_warn!(
                    "debugger",
                    "request failed peer={peer:?} type={request_type}: {error}"
                );
                // Do not keep polling a subscription whose request just became
                // invalid, for example after the inspected hero was replaced.
                subscription = None;
                write_error(&stream, peer, &error.to_string())?;
            }
        }
    }
}

fn subscribed_snapshot(
    subscription: &Subscription,
    get_lobby: &mut impl FnMut() -> io::Result<protocol::LobbyState>,
    game: &GameService,
) -> io::Result<Body> {
    match subscription {
        Subscription::Lobby => collect(get_lobby).map(Body::LobbyState),
        Subscription::Matches => collect(|| snapshot_matches(game)).map(Body::MatchesState),
        Subscription::Match(query) => {
            collect(|| snapshot_match(game, query.id.clone(), query.entities_only))
                .map(Body::MatchState)
        }
        Subscription::PlayerScript { match_id, entity } => {
            collect(|| snapshot_player_script(game, match_id.clone(), *entity))
                .map(Body::PlayerScriptState)
        }
    }
}

fn body_type(body: Option<&Body>) -> &'static str {
    match body {
        Some(Body::Hello(_)) => "hello",
        Some(Body::GetLobby(_)) => "get_lobby",
        Some(Body::GetMatches(_)) => "get_matches",
        Some(Body::GetMatch(_)) => "get_match",
        Some(Body::MatchState(_)) => "match_state",
        Some(Body::SubscribeLobby(_)) => "subscribe_lobby",
        Some(Body::SubscribeMatches(_)) => "subscribe_matches",
        Some(Body::SubscribeMatch(_)) => "subscribe_match",
        Some(Body::SubscribePlayerScript(_)) => "subscribe_player_script",
        Some(Body::PlayerScriptState(_)) => "player_script_state",
        Some(Body::Unsubscribe(_)) => "unsubscribe",
        Some(Body::Disconnect(_)) => "disconnect",
        Some(Body::Ping(_)) => "ping",
        Some(Body::HelloAck(_)) => "hello_ack",
        Some(Body::LobbyState(_)) => "lobby_state",
        Some(Body::MatchesState(_)) => "matches_state",
        Some(Body::Error(_)) => "error",
        Some(Body::Pong(_)) => "pong",
        None => "<missing>",
    }
}

fn collect<T>(get: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(get))
        .map_err(|_| io::Error::other("Debugger snapshot failed"))?
}

fn write_error(stream: &TcpStream, peer: Option<SocketAddr>, message: &str) -> io::Result<()> {
    write_frame(
        stream,
        protocol::Frame {
            body: Some(Body::Error(protocol::Error {
                message: message.to_owned(),
            })),
        },
    )
    .map_err(|error| {
        orpheus_core::log_warn!(
            "debugger",
            "error response write failed peer={peer:?}: {error}"
        );
        error
    })
}

fn write_frame(stream: &TcpStream, frame: protocol::Frame) -> io::Result<()> {
    let payload = frame.encode_to_vec();
    if payload.len() > protocol::MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "debugger frame exceeds 64 KiB",
        ));
    }
    let length = u32::try_from(payload.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "debugger frame too large"))?;
    let mut writer = stream;
    writer.write_all(&length.to_be_bytes())?;
    writer.write_all(&payload)?;
    writer.flush()
}

fn read_frame(stream: &TcpStream, stopping: &AtomicBool) -> io::Result<Option<protocol::Frame>> {
    let mut length = [0_u8; 4];
    let mut reader = stream;
    // A cloned socket's shutdown need not wake a blocking Winsock read.
    // Check for shutdown between idle waits, never restart a partially read frame.
    stream.set_read_timeout(Some(READ_IDLE_POLL))?;
    loop {
        if stopping.load(Ordering::Acquire) {
            return Ok(None);
        }
        match reader.read(&mut length[..1]) {
            Ok(0) => return Ok(None),
            Ok(_) => break,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                if stopping.load(Ordering::Acquire) {
                    return Ok(None);
                }
                return Err(io::ErrorKind::TimedOut.into());
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    }
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    reader.read_exact(&mut length[1..])?;
    let length = u32::from_be_bytes(length) as usize;
    if length == 0 || length > protocol::MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid debugger frame length",
        ));
    }
    let mut payload = vec![0_u8; length];
    reader.read_exact(&mut payload)?;
    stream.set_read_timeout(Some(READ_IDLE_POLL))?;
    protocol::Frame::decode(payload.as_slice())
        .map(Some)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

fn snapshot_lobby(lobby: &Lobby) -> io::Result<protocol::LobbyState> {
    let lobby_players = lobby
        .active
        .lock()
        .map_err(|_| io::Error::other("active lobby state is poisoned"))?
        .len();
    let rooms = lobby
        .custom_rooms
        .lock()
        .map_err(|_| io::Error::other("custom room state is poisoned"))?
        .debug_summary()
        .into_iter()
        .map(|room| protocol::Room {
            id: room.id,
            name: room.name,
            status: room.status.to_owned(),
            players: room.players as u32,
        })
        .collect();
    Ok(protocol::LobbyState {
        connected_players: lobby_players as u32,
        rooms,
    })
}

fn snapshot_matches(game: &GameService) -> io::Result<protocol::MatchesState> {
    let list = game.debug_matches()?;
    let matches = list
        .matches
        .into_iter()
        .map(|room| protocol::Match {
            id: format!("{:016X}{:016X}", room.id[0], room.id[1]),
            name: room.name,
            map: format!("{:016X}", room.map),
        })
        .collect();
    Ok(protocol::MatchesState {
        matches,
        truncated: list.truncated,
    })
}

fn snapshot_match(
    game: &GameService,
    id: String,
    entities_only: bool,
) -> io::Result<protocol::MatchState> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidInput, "Invalid match ID");
    if id.len() != 32 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(invalid());
    }
    let key = [
        u64::from_str_radix(&id[..16], 16).map_err(|_| invalid())?,
        u64::from_str_radix(&id[16..], 16).map_err(|_| invalid())?,
    ];
    let detail = game.debug_match(key, entities_only)?;
    let entities = detail
        .entities
        .into_iter()
        .map(|row| protocol::WorldEntity {
            entity: row.entity,
            definition: row.definition,
            name: row.name,
            kind: row.kind.to_owned(),
            owner: row.owner,
            team: row.team.into(),
            parent: row.parent,
            health: row.health.map(|v| v as f32),
            max_health: row.max_health.map(|v| v as f32),
            x: row.position[0] as f32,
            y: row.position[1] as f32,
            z: row.position[2] as f32,
        })
        .collect();
    let actors = detail
        .actors
        .into_iter()
        .map(|actor| protocol::Actor {
            entity: u64::from(actor.entity),
            team: i32::from(actor.team),
            alive: actor.alive,
            health: actor.health.map(|value| value as f32),
            max_health: actor.max_health.map(|value| value as f32),
            is_player: matches!(actor.kind, ActorKind::Player),
            x: actor.position[0] as f32,
            y: actor.position[1] as f32,
            z: actor.position[2] as f32,
        })
        .collect();
    Ok(protocol::MatchState {
        id,
        tick: detail.tick,
        actors,
        entities_only,
        entities,
        truncated: detail.truncated,
    })
}

fn snapshot_player_script(
    game: &GameService,
    match_id: String,
    entity: u32,
) -> io::Result<protocol::PlayerScriptState> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidInput, "Invalid match ID");
    if match_id.len() != 32 || !match_id.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(invalid());
    }
    let key = [
        u64::from_str_radix(&match_id[..16], 16).map_err(|_| invalid())?,
        u64::from_str_radix(&match_id[16..], 16).map_err(|_| invalid())?,
    ];
    let detail = game.debug_player_script(key, entity)?;
    let snapshot = detail.snapshot;
    let instances = snapshot
        .instances
        .into_iter()
        .map(|instance| protocol::ScriptInstance {
            id: u32::from(instance.id),
            graph: u32::from_str_radix(instance.graph.trim_start_matches("0x"), 16)
                .unwrap_or_default(),
            parent_instance: instance.parent.map(|parent| u32::from(parent[0])),
            parent_state: instance.parent.map(|parent| u32::from(parent[1])),
            active_states: instance
                .active_states
                .into_iter()
                .map(|state| protocol::ActiveScriptState {
                    raw: u32::from(state.raw),
                    kind: state.kind.to_owned(),
                    activation: u32::from(state.activation),
                    start_ms: state.start_ms,
                })
                .collect(),
            states_truncated: instance.states_truncated,
            variables: instance
                .variables
                .into_iter()
                .map(|variable| protocol::ScriptVariable {
                    id: variable.id,
                    value: variable.value,
                    resolved: variable.resolved,
                })
                .collect(),
            variables_truncated: instance.variables_truncated,
        })
        .collect();
    let node_observations = snapshot
        .node_observations
        .as_ref()
        .map(|observations| {
            observations
                .sites
                .iter()
                .map(|site| protocol::ScriptNodeObservation {
                    graph: site.graph,
                    node: u32::from(site.node),
                    client_scope_skipped: site.client_scope_skipped,
                })
                .collect()
        })
        .unwrap_or_default();
    let recent_executions = snapshot
        .node_observations
        .as_ref()
        .map(|observations| {
            observations
                .executions
                .iter()
                .map(|event| protocol::ScriptNodeExecution {
                    sequence: event.sequence,
                    instance: u32::from(event.instance),
                    graph: event.graph,
                    node: u32::from(event.node),
                    at_ms: event.at_ms,
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(protocol::PlayerScriptState {
        match_id,
        entity: u64::from(entity),
        now_ms: snapshot.now_ms,
        instances,
        node_observations,
        observations_truncated: detail.observations_truncated,
        instances_truncated: snapshot.instances_truncated,
        variables: snapshot
            .variables
            .into_iter()
            .map(|variable| protocol::ScriptVariable {
                id: variable.id,
                value: variable.value,
                resolved: variable.resolved,
            })
            .collect(),
        variables_truncated: snapshot.variables_truncated,
        recent_executions,
    })
}
