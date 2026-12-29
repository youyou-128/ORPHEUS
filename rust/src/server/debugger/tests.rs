use super::*;
use crate::game_service::tests::{debugger_fixture, local};

#[test]
fn native_debugger_queries_only_the_selected_prepared_match() {
    #[derive(serde::Deserialize)]
    struct ScriptProbe {
        match_id: [u64; 2],
        entity: u32,
        expected_error: String,
    }
    #[derive(serde::Deserialize)]
    struct Fixture {
        script_probe: ScriptProbe,
    }
    let script_probe: Fixture = serde_json::from_str(include_str!(
        "../../../../fixtures/behavior/native-debugger-matches-v1.json"
    ))
    .unwrap();
    let script_probe = script_probe.script_probe;
    let game = debugger_fixture();
    let list = snapshot_matches(&game).unwrap();
    assert_eq!(list.matches.len(), 2);
    assert!(!list.truncated);
    let first = &list.matches[0].id;
    let second = &list.matches[1].id;
    assert!(first < second);
    for bad in [
        "".to_owned(),
        "0".repeat(31),
        format!("{}é{}", "0".repeat(15), "1".repeat(15)),
    ] {
        assert_eq!(
            snapshot_match(&game, bad, false).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
    }
    assert_eq!(
        snapshot_match(&game, "0".repeat(32), true)
            .unwrap_err()
            .kind(),
        io::ErrorKind::NotFound
    );
    let detail = snapshot_match(&game, first.clone(), false).unwrap();
    assert!(!detail.entities_only && detail.entities.is_empty());
    let page = snapshot_match(&game, first.clone(), true).unwrap();
    assert!(page.entities_only && page.actors.is_empty() && !page.truncated);
    assert_eq!(page.entities.len(), 1);
    assert_eq!(page.entities[0].owner, 701);
    assert_eq!(page.entities[0].definition, 4294967312);
    assert_eq!(page.entities[0].z, -4.5);
    assert!(
        snapshot_match(&game, second.clone(), true)
            .unwrap()
            .entities
            .is_empty()
    );
    assert_eq!(&detail.id, first);
    assert!(!detail.truncated);
    assert!(
        detail
            .actors
            .iter()
            .any(|a| !a.is_player && a.health.is_some())
    );
    let other = snapshot_match(&game, second.clone(), false).unwrap();
    assert!(other.actors.iter().all(|a| a.is_player));
    assert!(matches!(
        game.debug_player_script(script_probe.match_id, script_probe.entity),
        Err(error) if error.kind() == io::ErrorKind::NotFound
            && error.to_string() == script_probe.expected_error
    ));
}

#[test]
#[ignore = "tier:t3a-runtime: set ORPHEUS_DEBUG_CLIENT_TEST to the compiled C++ protocol test executable"]
fn native_debugger_cpp_round_trip() {
    let exe = std::env::var_os("ORPHEUS_DEBUG_CLIENT_TEST").unwrap();
    let game = debugger_fixture();
    let listener = TcpListener::bind(local()).unwrap();
    let addr = listener.local_addr().unwrap();
    let mut child = std::process::Command::new(exe)
        .args(["--fixture", "127.0.0.1", &addr.port().to_string()])
        .spawn()
        .unwrap();
    let (stream, _) = listener.accept().unwrap();
    serve_peer_with_state(
        stream,
        || Ok(protocol::LobbyState::default()),
        &game,
        &AtomicBool::new(false),
    )
    .unwrap();
    assert!(child.wait().unwrap().success());
}

#[test]
fn native_debugger_idle_read_allows_refresh_and_shutdown() {
    let listener = TcpListener::bind(local()).unwrap();
    let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (peer, _) = listener.accept().unwrap();
    let stopping = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stopping);
    let (tx, rx) = mpsc::channel();
    let worker = thread::spawn(move || {
        assert_eq!(
            read_frame(&peer, &flag).unwrap_err().kind(),
            io::ErrorKind::TimedOut
        );
        let frame = loop {
            match read_frame(&peer, &flag) {
                Ok(Some(frame)) => break frame,
                Err(error) if error.kind() == io::ErrorKind::TimedOut => continue,
                Ok(None) => panic!("peer closed before the ping frame arrived"),
                Err(error) => panic!("reading ping frame failed: {error}"),
            }
        };
        assert!(matches!(frame.body, Some(Body::Ping(_))));
        tx.send(()).unwrap();
        loop {
            match read_frame(&peer, &flag) {
                Ok(None) => break,
                Err(error) if error.kind() == io::ErrorKind::TimedOut => continue,
                Ok(Some(_)) => panic!("received an unexpected frame during shutdown"),
                Err(error) => panic!("reading during shutdown failed: {error}"),
            }
        }
        tx.send(()).unwrap();
    });
    thread::sleep(Duration::from_millis(650));
    write_frame(
        &client,
        protocol::Frame {
            body: Some(Body::Ping(protocol::Ping {})),
        },
    )
    .unwrap();
    rx.recv_timeout(Duration::from_secs(2)).unwrap();
    thread::sleep(Duration::from_millis(50));
    stopping.store(true, Ordering::Release);
    rx.recv_timeout(Duration::from_secs(2)).unwrap();
    worker.join().unwrap();
}
