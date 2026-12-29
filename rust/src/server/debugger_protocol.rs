//! Protobuf messages for the native remote debugger.
//!
//! The TCP transport adds a four-byte big-endian payload length before each
//! encoded [`Frame`]. The schema is mirrored by `docs/remote_debugger.proto`.

use prost::Message;

pub const PROTOCOL_VERSION: u32 = 2;
pub const MAX_FRAME_BYTES: usize = 64 * 1024;

#[derive(Clone, PartialEq, Message)]
pub struct Frame {
    #[prost(
        oneof = "frame::Body",
        tags = "1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18"
    )]
    pub body: Option<frame::Body>,
}

pub mod frame {
    use super::{
        Error, GetLobby, GetMatches, Hello, HelloAck, LobbyState, MatchesState, Ping, Pong,
    };
    use prost::Oneof;

    #[derive(Clone, PartialEq, Oneof)]
    pub enum Body {
        #[prost(message, tag = "1")]
        Hello(Hello),
        #[prost(message, tag = "2")]
        GetLobby(GetLobby),
        #[prost(message, tag = "3")]
        GetMatches(GetMatches),
        #[prost(message, tag = "4")]
        Disconnect(super::Disconnect),
        #[prost(message, tag = "5")]
        Ping(Ping),
        #[prost(message, tag = "6")]
        HelloAck(HelloAck),
        #[prost(message, tag = "7")]
        LobbyState(LobbyState),
        #[prost(message, tag = "8")]
        MatchesState(MatchesState),
        #[prost(message, tag = "9")]
        Error(Error),
        #[prost(message, tag = "10")]
        Pong(Pong),
        #[prost(message, tag = "11")]
        GetMatch(super::GetMatch),
        #[prost(message, tag = "12")]
        MatchState(super::MatchState),
        #[prost(message, tag = "13")]
        SubscribeLobby(super::SubscribeLobby),
        #[prost(message, tag = "14")]
        SubscribeMatches(super::SubscribeMatches),
        #[prost(message, tag = "15")]
        SubscribeMatch(super::SubscribeMatch),
        #[prost(message, tag = "16")]
        Unsubscribe(super::Unsubscribe),
        #[prost(message, tag = "17")]
        SubscribePlayerScript(super::SubscribePlayerScript),
        #[prost(message, tag = "18")]
        PlayerScriptState(super::PlayerScriptState),
    }
}

#[derive(Clone, PartialEq, Message)]
pub struct Hello {
    #[prost(uint32, tag = "1")]
    pub protocol: u32,
    #[prost(string, tag = "2")]
    pub build: String,
    #[prost(string, repeated, tag = "3")]
    pub capabilities: Vec<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct HelloAck {
    #[prost(uint32, tag = "1")]
    pub protocol: u32,
}

#[derive(Clone, PartialEq, Message)]
pub struct GetLobby {}

#[derive(Clone, PartialEq, Message)]
pub struct GetMatches {}

#[derive(Clone, PartialEq, Message)]
pub struct GetMatch {
    #[prost(string, tag = "1")]
    pub id: String,
    #[prost(bool, tag = "2")]
    pub entities_only: bool,
}

#[derive(Clone, PartialEq, Message)]
pub struct SubscribeLobby {}
#[derive(Clone, PartialEq, Message)]
pub struct SubscribeMatches {}
#[derive(Clone, PartialEq, Message)]
pub struct SubscribeMatch {
    #[prost(string, tag = "1")]
    pub id: String,
    #[prost(bool, tag = "2")]
    pub entities_only: bool,
}
#[derive(Clone, PartialEq, Message)]
pub struct Unsubscribe {}

#[derive(Clone, PartialEq, Message)]
pub struct SubscribePlayerScript {
    #[prost(string, tag = "1")]
    pub match_id: String,
    #[prost(uint64, tag = "2")]
    pub entity: u64,
}

#[derive(Clone, PartialEq, Message)]
pub struct Disconnect {}

#[derive(Clone, PartialEq, Message)]
pub struct Ping {}

#[derive(Clone, PartialEq, Message)]
pub struct Pong {}

#[derive(Clone, PartialEq, Message)]
pub struct Error {
    #[prost(string, tag = "1")]
    pub message: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct LobbyState {
    #[prost(uint32, tag = "1")]
    pub connected_players: u32,
    #[prost(message, repeated, tag = "2")]
    pub rooms: Vec<Room>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Room {
    #[prost(string, tag = "1")]
    pub id: String,
    #[prost(string, tag = "2")]
    pub name: String,
    #[prost(string, tag = "3")]
    pub status: String,
    #[prost(uint32, tag = "4")]
    pub players: u32,
}

#[derive(Clone, PartialEq, Message)]
pub struct MatchesState {
    #[prost(message, repeated, tag = "1")]
    pub matches: Vec<Match>,
    #[prost(bool, tag = "2")]
    pub truncated: bool,
}

#[derive(Clone, PartialEq, Message)]
pub struct Match {
    #[prost(string, tag = "1")]
    pub id: String,
    #[prost(string, tag = "2")]
    pub name: String,
    #[prost(string, tag = "3")]
    pub map: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct MatchState {
    #[prost(string, tag = "1")]
    pub id: String,
    #[prost(uint32, tag = "2")]
    pub tick: u32,
    #[prost(message, repeated, tag = "3")]
    pub actors: Vec<Actor>,
    #[prost(bool, tag = "4")]
    pub truncated: bool,
    #[prost(bool, tag = "5")]
    pub entities_only: bool,
    #[prost(message, repeated, tag = "6")]
    pub entities: Vec<WorldEntity>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WorldEntity {
    #[prost(uint32, tag = "1")]
    pub entity: u32,
    #[prost(uint64, tag = "2")]
    pub definition: u64,
    #[prost(string, tag = "3")]
    pub name: String,
    #[prost(string, tag = "4")]
    pub kind: String,
    #[prost(uint32, tag = "5")]
    pub owner: u32,
    #[prost(uint32, tag = "6")]
    pub team: u32,
    #[prost(uint32, optional, tag = "7")]
    pub parent: Option<u32>,
    #[prost(float, optional, tag = "8")]
    pub health: Option<f32>,
    #[prost(float, optional, tag = "9")]
    pub max_health: Option<f32>,
    #[prost(float, tag = "10")]
    pub x: f32,
    #[prost(float, tag = "11")]
    pub y: f32,
    #[prost(float, tag = "12")]
    pub z: f32,
}

#[derive(Clone, PartialEq, Message)]
pub struct Actor {
    #[prost(uint64, tag = "1")]
    pub entity: u64,
    #[prost(int32, tag = "2")]
    pub team: i32,
    #[prost(bool, tag = "3")]
    pub alive: bool,
    #[prost(float, optional, tag = "4")]
    pub health: Option<f32>,
    #[prost(float, optional, tag = "5")]
    pub max_health: Option<f32>,
    #[prost(bool, tag = "6")]
    pub is_player: bool,
    #[prost(float, tag = "7")]
    pub x: f32,
    #[prost(float, tag = "8")]
    pub y: f32,
    #[prost(float, tag = "9")]
    pub z: f32,
}

#[derive(Clone, PartialEq, Message)]
pub struct PlayerScriptState {
    #[prost(string, tag = "1")]
    pub match_id: String,
    #[prost(uint64, tag = "2")]
    pub entity: u64,
    #[prost(uint64, tag = "3")]
    pub now_ms: u64,
    #[prost(message, repeated, tag = "4")]
    pub instances: Vec<ScriptInstance>,
    #[prost(message, repeated, tag = "5")]
    pub node_observations: Vec<ScriptNodeObservation>,
    #[prost(bool, tag = "6")]
    pub observations_truncated: bool,
    #[prost(bool, tag = "7")]
    pub instances_truncated: bool,
    #[prost(message, repeated, tag = "8")]
    pub variables: Vec<ScriptVariable>,
    #[prost(bool, tag = "9")]
    pub variables_truncated: bool,
    #[prost(message, repeated, tag = "10")]
    pub recent_executions: Vec<ScriptNodeExecution>,
}

#[derive(Clone, PartialEq, Message)]
pub struct ScriptInstance {
    #[prost(uint32, tag = "1")]
    pub id: u32,
    #[prost(uint32, tag = "2")]
    pub graph: u32,
    #[prost(uint32, optional, tag = "3")]
    pub parent_instance: Option<u32>,
    #[prost(uint32, optional, tag = "4")]
    pub parent_state: Option<u32>,
    #[prost(message, repeated, tag = "5")]
    pub active_states: Vec<ActiveScriptState>,
    #[prost(bool, tag = "6")]
    pub states_truncated: bool,
    #[prost(message, repeated, tag = "7")]
    pub variables: Vec<ScriptVariable>,
    #[prost(bool, tag = "8")]
    pub variables_truncated: bool,
}

#[derive(Clone, PartialEq, Message)]
pub struct ScriptVariable {
    #[prost(uint32, tag = "1")]
    pub id: u32,
    #[prost(string, tag = "2")]
    pub value: String,
    #[prost(bool, tag = "3")]
    pub resolved: bool,
}

#[derive(Clone, PartialEq, Message)]
pub struct ActiveScriptState {
    #[prost(uint32, tag = "1")]
    pub raw: u32,
    #[prost(string, tag = "2")]
    pub kind: String,
    #[prost(uint32, tag = "3")]
    pub activation: u32,
    #[prost(uint64, tag = "4")]
    pub start_ms: u64,
}

#[derive(Clone, PartialEq, Message)]
pub struct ScriptNodeObservation {
    #[prost(uint32, tag = "1")]
    pub graph: u32,
    #[prost(uint32, tag = "2")]
    pub node: u32,
    #[prost(bool, tag = "3")]
    pub client_scope_skipped: bool,
}

#[derive(Clone, PartialEq, Message)]
pub struct ScriptNodeExecution {
    #[prost(uint64, tag = "1")]
    pub sequence: u64,
    #[prost(uint32, tag = "2")]
    pub instance: u32,
    #[prost(uint32, tag = "3")]
    pub graph: u32,
    #[prost(uint32, tag = "4")]
    pub node: u32,
    #[prost(uint64, tag = "5")]
    pub at_ms: u64,
}
