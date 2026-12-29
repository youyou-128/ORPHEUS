//! Read-only queries for the native debugger. Only the requesting peer waits.
use super::{DEBUG_WAIT, GameService, MAX_DEBUG_ACTORS, MAX_DEBUG_ROOMS, MatchId, Request, Room};
use crate::game_debug::{Actor, DebugWorldEntity};
use std::{io, sync::mpsc};

#[derive(Clone)]
pub(crate) struct MatchSummary {
    pub id: MatchId,
    pub name: String,
    pub map: u64,
}

impl MatchSummary {
    pub(super) fn prepared(id: MatchId, room: &Room) -> Option<Self> {
        room.world.as_ref()?;
        Some(Self {
            id,
            name: room.map.name.clone(),
            map: room.map.map_guid,
        })
    }
}

pub(crate) struct MatchList {
    pub matches: Vec<MatchSummary>,
    pub truncated: bool,
}

pub(super) fn list_matches<'a>(rooms: impl Iterator<Item = &'a MatchSummary>) -> MatchList {
    let mut entries: Vec<_> = rooms.collect();
    entries.sort_unstable_by_key(|entry| entry.id);
    MatchList {
        truncated: entries.len() > MAX_DEBUG_ROOMS,
        matches: entries.into_iter().take(MAX_DEBUG_ROOMS).cloned().collect(),
    }
}

pub(crate) struct MatchDetail {
    pub tick: u32,
    pub actors: Vec<Actor>,
    pub entities: Vec<DebugWorldEntity>,
    pub truncated: bool,
}

pub(crate) struct PlayerScriptDetail {
    pub snapshot: crate::game_debug::EntityScriptSnapshot,
    pub observations_truncated: bool,
}

pub(super) fn missing_match() -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, "Match is no longer active")
}

pub(super) fn inspect(room: &Room, tick: u32, entities_only: bool) -> io::Result<MatchDetail> {
    // A diagnostic failure must not retire a running room.
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let world = room.world.as_ref().ok_or_else(missing_match)?;
        if entities_only {
            // With bounded names the largest page fits the 64 KiB debugger frame.
            const LIMIT: usize = 256;
            let mut entities: Vec<_> = world
                .scene
                .simulation()
                .debug_world_entities()
                .take(LIMIT + 1)
                .collect();
            let truncated = entities.len() > LIMIT;
            entities.truncate(LIMIT);
            entities.sort_unstable_by_key(|row| (row.owner, row.entity));
            return Ok(MatchDetail {
                tick,
                actors: Vec::new(),
                entities,
                truncated,
            });
        }
        // The scene iterator includes both players and bots.
        let actors = world.scene.bot_actors().map_err(io::Error::other)?;
        let truncated = actors.len() > MAX_DEBUG_ACTORS;
        let mut actors: Vec<_> = actors.take(MAX_DEBUG_ACTORS).collect();
        actors.sort_unstable_by_key(|actor| actor.entity);
        Ok(MatchDetail {
            tick,
            actors,
            entities: Vec::new(),
            truncated,
        })
    }))
    .map_err(|_| io::Error::other("Unable to inspect match"))?
}

pub(super) fn inspect_player_script(room: &Room, entity: u32) -> io::Result<PlayerScriptDetail> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let world = room.world.as_ref().ok_or_else(missing_match)?;
        let (scripts, _) = world
            .scene
            .simulation()
            .debug_scripts()
            .map_err(io::Error::other)?;
        let snapshot = scripts
            .into_iter()
            .find(|snapshot| snapshot.entity == entity && snapshot.kind == "player")
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, "Player StateScript is not mounted")
            })?;
        let observations_truncated = snapshot
            .node_observations
            .as_ref()
            .is_some_and(|observations| observations.truncated);
        Ok(PlayerScriptDetail {
            snapshot,
            observations_truncated,
        })
    }))
    .map_err(|_| io::Error::other("Unable to inspect player StateScript"))?
}

impl GameService {
    fn query_debugger<T>(
        &self,
        request: impl FnOnce(mpsc::SyncSender<io::Result<T>>) -> Request,
    ) -> io::Result<T> {
        let (reply, receive) = mpsc::sync_channel(1);
        self.enqueue(request(reply))?;
        receive.recv_timeout(DEBUG_WAIT).map_err(|err| match err {
            mpsc::RecvTimeoutError::Timeout => {
                io::Error::new(io::ErrorKind::TimedOut, "Debugger request timed out")
            }
            mpsc::RecvTimeoutError::Disconnected => io::Error::other("Debugger target stopped"),
        })?
    }

    pub(crate) fn debug_matches(&self) -> io::Result<MatchList> {
        self.query_debugger(|reply| Request::ListMatches { reply })
    }

    pub(crate) fn debug_match(&self, id: MatchId, entities_only: bool) -> io::Result<MatchDetail> {
        self.query_debugger(|reply| Request::InspectMatch {
            id,
            entities_only,
            reply,
        })
    }

    pub(crate) fn debug_player_script(
        &self,
        id: MatchId,
        entity: u32,
    ) -> io::Result<PlayerScriptDetail> {
        self.query_debugger(|reply| Request::InspectPlayerScript { id, entity, reply })
    }
}
