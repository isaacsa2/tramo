//! Hosts and peers over the loopback, as two editors would use them.

use std::time::{Duration, Instant};

use openmapper_collab::client::Event;
use openmapper_collab::{Again, Client, Host, HostConfig, JoinError, MapInfo, Msg, Part, Presence, Refusal, Role, State, Why, ID_BLOCK};

fn host(password: &str, max_peers: usize) -> Host {
    // (an empty password: opened on purpose; little work, for the tests' speed)
    let cfg = HostConfig { bind: "127.0.0.1:0".parse().unwrap(), password: password.into(), open: password.is_empty(), work: 10, map: MapInfo { folder: "Testmap".into(), name: "Test map".into() }, next_id: 500, max_peers, ..Default::default() };
    let states = vec![State { part: Part::Tile(0, 0), version: 0, data: Some(b"tile 0 0".to_vec()) }, State { part: Part::Global, version: 0, data: Some(b"global".to_vec()) }];
    Host::start(cfg, states).unwrap()
}

/// A hello for the challenge read from `r`, as a peer answers it.
fn hello(r: &mut impl std::io::Read, name: &str, password: &str) -> Msg {
    let Msg::Challenge { nonce, salt, work, .. } = openmapper_collab::wire::read(r, 0).unwrap() else { panic!() };
    let proof = openmapper_collab::auth::proof(&openmapper_collab::auth::derive(password, &salt, work), &nonce);
    Msg::Hello { protocol: openmapper_collab::PROTOCOL, name: name.into(), proof, fresh: true, again: None }
}

fn join(h: &Host, name: &str, password: &str) -> Result<(Client, openmapper_collab::Welcome), JoinError> {
    Client::connect(&h.addr().to_string(), name, password, true)
}

/// The next message (other than the peer lists) within a few seconds.
fn next(c: &Client) -> Msg {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        for e in c.poll() {
            match e {
                Event::Msg(Msg::Peers(_)) => {}
                Event::Msg(m) => return m,
                Event::Closed(why) => panic!("closed: {why}"),
            }
        }
        assert!(Instant::now() < until, "nothing came");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn edit(seq: u64, part: Part, from: u64, data: &[u8]) -> Msg {
    Msg::Edit { seq, base: vec![(part, from)], states: vec![State { part, version: 0, data: Some(data.to_vec()) }] }
}

#[test]
fn a_peer_gets_the_map_and_the_others_edits() {
    let h = host("", 8);
    let (a, wa) = join(&h, "Ana", "").unwrap();
    let (b, wb) = join(&h, "Bruno", "").unwrap();
    assert_eq!(wa.map.folder, "Testmap");
    assert_eq!(wb.states.iter().find(|s| s.part == Part::Tile(0, 0)).unwrap().data.as_deref(), Some(&b"tile 0 0"[..]));
    assert_eq!(wb.peers.len(), 2);
    assert_ne!(wa.you.color, wb.you.color);

    a.send(edit(1, Part::Tile(0, 0), 1, b"tile 0 0 with a bus stop"));
    let Msg::Applied { seq: Some(1), states, .. } = next(&a) else { panic!() };
    // (the author is told the new version, without its own bytes again)
    assert_eq!((states[0].part, states[0].data.is_none()), (Part::Tile(0, 0), true));
    let v = states[0].version;
    let Msg::Applied { author, seq: None, states } = next(&b) else { panic!() };
    assert_eq!(author, wa.you.id);
    assert_eq!((states[0].version, states[0].data.as_deref()), (v, Some(&b"tile 0 0 with a bus stop"[..])));
}

#[test]
fn an_edit_on_a_part_changed_meanwhile_is_turned_down() {
    let h = host("", 8);
    let (a, _) = join(&h, "Ana", "").unwrap();
    let (b, _) = join(&h, "Bruno", "").unwrap();
    a.send(edit(1, Part::Tile(0, 0), 1, b"Ana's"));
    let Msg::Applied { .. } = next(&a) else { panic!() };
    // Bruno edited the tile as it was before Ana's edit came to him
    b.send(edit(7, Part::Tile(0, 0), 1, b"Bruno's"));
    let Msg::Applied { seq: None, .. } = next(&b) else { panic!() };
    let Msg::Rejected { seq: 7, why: Why::Stale, states, .. } = next(&b) else { panic!() };
    assert_eq!(states[0].data.as_deref(), Some(&b"Ana's"[..]));
    // and Ana never sees Bruno's
    std::thread::sleep(Duration::from_millis(100));
    assert!(a.poll().iter().all(|e| matches!(e, Event::Msg(Msg::Peers(_)))));
}

#[test]
fn an_edit_is_taken_whole_or_not_at_all() {
    let h = host("", 8);
    let (a, _) = join(&h, "Ana", "").unwrap();
    // a road over two tiles: one of them is new (never there: version 0), the other stale
    let m = Msg::Edit { seq: 2, base: vec![(Part::Tile(1, 0), 0), (Part::Tile(0, 0), 99)], states: vec![State { part: Part::Tile(1, 0), version: 0, data: Some(b"new".to_vec()) }, State { part: Part::Tile(0, 0), version: 0, data: Some(b"x".to_vec()) }] };
    a.send(m);
    let Msg::Rejected { seq: 2, why: Why::Stale, states, .. } = next(&a) else { panic!() };
    // (both parts as they are: the stale one, and the new one as never there)
    assert_eq!(states.len(), 2);
    assert_eq!((states[0].part, states[0].data.as_deref()), (Part::Tile(0, 0), Some(&b"tile 0 0"[..])));
    assert_eq!((states[1].part, states[1].version, states[1].data.is_none()), (Part::Tile(1, 0), 0, true));
    // the new tile was not added: a peer joining now does not get it
    let (_, w) = join(&h, "Bruno", "").unwrap();
    assert!(w.states.iter().all(|s| s.part != Part::Tile(1, 0)));
}

#[test]
fn a_tile_taken_away_stays_known_as_gone() {
    let h = host("", 8);
    let (a, _) = join(&h, "Ana", "").unwrap();
    a.send(Msg::Edit { seq: 1, base: vec![(Part::Tile(0, 0), 1)], states: vec![State { part: Part::Tile(0, 0), version: 0, data: None }] });
    let Msg::Applied { states, .. } = next(&a) else { panic!() };
    let gone = states[0].version;
    let (_, w) = join(&h, "Bruno", "").unwrap();
    let s = w.states.iter().find(|s| s.part == Part::Tile(0, 0)).unwrap();
    // (with its version: adding it again is made from that one)
    assert_eq!((s.version, s.data.is_none()), (gone, true));
}

#[test]
fn the_password_is_needed() {
    let h = host("long enough password", 8);
    assert!(matches!(join(&h, "Ana", "wrong"), Err(JoinError::Refused(Refusal::Password))));
    assert!(matches!(join(&h, "Ana", ""), Err(JoinError::Refused(Refusal::Password))));
    assert!(join(&h, "Ana", "long enough password").is_ok());
}

#[test]
fn names_are_cleaned_and_checked() {
    let h = host("", 8);
    assert!(matches!(join(&h, "  \n ", ""), Err(JoinError::Refused(Refusal::Name))));
    assert!(matches!(join(&h, &"x".repeat(33), ""), Err(JoinError::Refused(Refusal::Name))));
    let (_, w) = join(&h, " Ana\u{7}\r\n", "").unwrap();
    assert_eq!(w.you.name, "Ana");
}

#[test]
fn a_full_host_turns_away() {
    let h = host("", 2);
    let (_a, _) = join(&h, "Ana", "").unwrap();
    let (_b, _) = join(&h, "Bruno", "").unwrap();
    assert!(matches!(join(&h, "Carla", ""), Err(JoinError::Refused(Refusal::Full))));
}

#[test]
fn every_peer_has_its_own_idcodes() {
    let h = host("", 8);
    let (a, wa) = join(&h, "Ana", "").unwrap();
    let (_b, wb) = join(&h, "Bruno", "").unwrap();
    assert_eq!(wa.ids, (500, 500 + ID_BLOCK));
    assert_eq!(wb.ids, (500 + ID_BLOCK, 500 + 2 * ID_BLOCK));
    a.send(Msg::NeedIds);
    let Msg::Ids(x, y) = next(&a) else { panic!() };
    assert_eq!((x, y), (500 + 2 * ID_BLOCK, 500 + 3 * ID_BLOCK));
}

#[test]
fn presence_and_chat_go_to_the_others() {
    let h = host("", 8);
    let (a, wa) = join(&h, "Ana", "").unwrap();
    let (b, _) = join(&h, "Bruno", "").unwrap();
    a.send(Msg::Presence(Presence { cursor: Some([1.0, 2.0, 3.0]), selected: vec![(0, 0, 9)], tool: "Roads".into() }));
    let Msg::Seen { peer, presence } = next(&b) else { panic!() };
    assert_eq!((peer, presence.cursor), (wa.you.id, Some([1.0, 2.0, 3.0])));
    a.send(Msg::Say("<script>x</script>\u{1b}[31m".into()));
    // (passed on as text, control characters left out; the editor shows it as text)
    let Msg::Said { text, .. } = next(&b) else { panic!() };
    assert_eq!(text, "<script>x</script>[31m");
}

#[test]
fn a_peer_leaving_is_seen_by_the_others() {
    let h = host("", 8);
    let (a, _) = join(&h, "Ana", "").unwrap();
    let (b, _) = join(&h, "Bruno", "").unwrap();
    drop(b);
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        if a.poll().iter().any(|e| matches!(e, Event::Msg(Msg::Peers(p)) if p.len() == 1)) {
            break;
        }
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn the_peers_see_the_host_stop() {
    let h = host("", 8);
    let (a, _) = join(&h, "Ana", "").unwrap();
    drop(h);
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        if a.poll().iter().any(|e| matches!(e, Event::Closed(_))) {
            break;
        }
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn something_that_is_not_a_host_is_told_apart() {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap();
    std::thread::spawn(move || {
        use std::io::Write;
        let (mut s, _) = l.accept().unwrap();
        let _ = s.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n");
    });
    assert!(matches!(Client::connect(&addr.to_string(), "Ana", "", true), Err(JoinError::NotAHost)));
}

#[test]
fn a_peer_that_does_not_read_is_let_go() {
    use std::io::Write;
    let h = host("", 8);
    let (a, _) = join(&h, "Ana", "").unwrap();
    // a peer that says hello and then reads nothing more
    let mut s = std::net::TcpStream::connect(h.addr()).unwrap();
    let mut r = std::io::BufReader::new(s.try_clone().unwrap());
    let hello = hello(&mut r, "Slow", "");
    s.write_all(&openmapper_collab::wire::encode(&hello)).unwrap();
    // Ana's edits keep coming (bytes that do not pack, so the slow peer's socket fills); the
    // host must not wait for the slow one, it lets it go
    let mut version = 1;
    let mut seed = 1u32;
    let mut slow_seen = false;
    let until = Instant::now() + Duration::from_secs(60);
    for seq in 1.. {
        let data: Vec<u8> = (0..1 << 18)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                seed as u8
            })
            .collect();
        a.send(edit(seq, Part::Tile(0, 0), version, &data));
        let applied = Instant::now() + Duration::from_secs(5);
        let mut got = false;
        while !got {
            for e in a.poll() {
                match e {
                    Event::Msg(Msg::Applied { states, .. }) => {
                        version = states[0].version;
                        got = true;
                    }
                    Event::Msg(Msg::Peers(p)) => {
                        let slow = p.iter().any(|p| p.name == "Slow");
                        if slow_seen && !slow {
                            return;
                        }
                        slow_seen |= slow;
                    }
                    Event::Msg(_) => {}
                    Event::Closed(why) => panic!("closed: {why}"),
                }
            }
            assert!(Instant::now() < applied, "the host stopped taking edits");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(Instant::now() < until, "the slow peer was never let go");
    }
}

#[test]
fn a_flood_of_presence_never_closes_the_connection_and_the_latest_one_arrives() {
    let h = host("", 8);
    let (a, _) = join(&h, "Ana", "").unwrap();
    let (b, _) = join(&h, "Bruno", "").unwrap();
    // (far more than the send queue holds, as fast as it goes)
    for i in 0..20_000 {
        a.send_presence(Presence { cursor: Some([i as f64, 0.0, 0.0]), ..Default::default() });
    }
    // an edit still gets through after it
    a.send(edit(1, Part::Tile(0, 0), 1, b"after the flood"));
    let until = Instant::now() + Duration::from_secs(5);
    let (mut last, mut applied) = (None, false);
    while !(applied && last == Some(19_999.0)) {
        for e in b.poll() {
            match e {
                Event::Msg(Msg::Seen { presence, .. }) => last = presence.cursor.map(|c| c[0]),
                Event::Msg(Msg::Applied { .. }) => applied = true,
                Event::Msg(_) => {}
                Event::Closed(why) => panic!("closed: {why}"),
            }
        }
        assert!(Instant::now() < until, "last presence {last:?}, edit came: {applied}");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(a.poll().iter().all(|e| !matches!(e, Event::Closed(_))));
}

#[test]
fn a_stale_edit_comes_back_with_what_it_was_made_from() {
    let h = host("", 8);
    let (a, _) = join(&h, "Ana", "").unwrap();
    let (b, _) = join(&h, "Bruno", "").unwrap();
    a.send(edit(1, Part::Tile(0, 0), 1, b"Ana's"));
    let Msg::Applied { .. } = next(&a) else { panic!() };
    let Msg::Applied { seq: None, .. } = next(&b) else { panic!() };
    b.send(edit(5, Part::Tile(0, 0), 1, b"Bruno's"));
    let Msg::Rejected { seq: 5, why: Why::Stale, states, bases } = next(&b) else { panic!() };
    assert_eq!(states[0].data.as_deref(), Some(&b"Ana's"[..]));
    assert_eq!((bases.len(), bases[0].version, bases[0].data.as_deref()), (1, 1, Some(&b"tile 0 0"[..])));
    // the same as the host has it is no change, however old the version it names
    b.send(edit(6, Part::Tile(0, 0), 1, b"Ana's"));
    let Msg::Applied { seq: Some(6), states: now, .. } = next(&b) else { panic!() };
    assert_eq!(now[0].version, states[0].version);
}

#[test]
fn who_only_looks_on_changes_nothing() {
    let h = host("", 8);
    let (a, wa) = join(&h, "Ana", "").unwrap();
    let (b, wb) = join(&h, "Bruno", "").unwrap();
    assert_eq!(wb.you.role, Role::Editor);
    h.set_role(wa.you.id, Role::Host);
    h.set_role(wb.you.id, Role::Viewer);
    let until = Instant::now() + Duration::from_secs(5);
    'told: loop {
        for e in b.poll() {
            if let Event::Msg(Msg::Peers(p)) = e {
                if p.iter().any(|p| p.id == wb.you.id && p.role == Role::Viewer) {
                    break 'told;
                }
            }
        }
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(5));
    }
    b.send(edit(1, Part::Tile(0, 0), 1, b"Bruno's"));
    let Msg::Rejected { why: Why::ViewOnly, states, .. } = next(&b) else { panic!() };
    assert_eq!(states[0].data.as_deref(), Some(&b"tile 0 0"[..]));
    // talking is not editing
    b.send(Msg::Say("nice".into()));
    let Msg::Said { text, .. } = next(&a) else { panic!() };
    assert_eq!(text, "nice");
    h.set_role(wb.you.id, Role::Editor);
    std::thread::sleep(Duration::from_millis(200));
    b.poll();
    b.send(edit(2, Part::Tile(0, 0), 1, b"Bruno's"));
    let Msg::Applied { seq: Some(2), .. } = next(&b) else { panic!() };
}

#[test]
fn somebody_taken_out_is_told_and_does_not_come_back() {
    let h = host("first password", 8);
    let (a, wa) = join(&h, "Ana", "first password").unwrap();
    let (b, wb) = join(&h, "Bruno", "first password").unwrap();
    h.set_role(wa.you.id, Role::Host);
    h.remove(wb.you.id);
    let until = Instant::now() + Duration::from_secs(5);
    let (mut told, mut closed) = (false, false);
    while !closed {
        for e in b.poll() {
            match e {
                Event::Msg(Msg::Refused(Refusal::Removed)) => told = true,
                Event::Closed(_) => closed = true,
                _ => {}
            }
        }
        assert!(Instant::now() < until, "never closed");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(told);
    assert!(matches!(join(&h, "BRUNO", "first password"), Err(JoinError::Refused(Refusal::Removed))));
    // under another name only with the password there is now
    assert!(!h.set_password(""));
    assert!(h.set_password("second password"));
    assert!(matches!(join(&h, "Somebody", "first password"), Err(JoinError::Refused(Refusal::Password))));
    assert!(join(&h, "Carla", "second password").is_ok());
    // the host itself cannot be taken out
    h.remove(wa.you.id);
    a.send(Msg::Say("still here".into()));
    let Msg::Said { .. } = next(&a) else { panic!() };
}

#[test]
fn a_broken_connection_is_gone_back_into_as_the_same_person() {
    let h = host("pw pw pw", 2);
    let (a, _) = join(&h, "Ana", "pw pw pw").unwrap();
    let (b, wb) = join(&h, "Bruno", "pw pw pw").unwrap();
    h.set_role(wb.you.id, Role::Viewer);
    a.send(edit(1, Part::Tile(0, 0), 1, b"Ana's"));
    let Msg::Applied { .. } = next(&a) else { panic!() };
    // (the host has not noticed that the first connection is gone: the session is full with it)
    let again = |pass: &str| Again { pass: pass.into(), have: vec![(Part::Tile(0, 0), 1), (Part::Global, 1)] };
    let addr = h.addr().to_string();
    let (b2, w2) = Client::back(&addr, "Bruno", "pw pw pw", again(&wb.pass)).unwrap();
    assert_eq!((w2.you.id, w2.you.color, w2.you.role), (wb.you.id, wb.you.color, Role::Viewer));
    assert_ne!(w2.ids, wb.ids);
    // only what changed meanwhile comes with its bytes
    let part = |p| w2.states.iter().find(|s| s.part == p).unwrap();
    assert_eq!(part(Part::Tile(0, 0)).data.as_deref(), Some(&b"Ana's"[..]));
    assert_eq!((part(Part::Global).version, part(Part::Global).data.is_none()), (1, true));
    assert_eq!(w2.peers.len(), 2);
    drop(b);
    b2.send(Msg::Say("back".into()));
    let Msg::Said { text, .. } = next(&a) else { panic!() };
    assert_eq!(text, "back");
    // the password is asked for all the same, and another session's pass is none of this one's
    assert!(matches!(Client::back(&addr, "Bruno", "wrong", again(&wb.pass)), Err(JoinError::Refused(Refusal::Password))));
    assert!(matches!(Client::back(&addr, "Bruno", "pw pw pw", again("made up")), Err(JoinError::Refused(Refusal::Ended))));
}

/// What the editors make for the map reaches the others, and those who join later; nobody
/// replaces a file somebody else sent but the host.
#[test]
fn files_made_for_the_map_are_kept_and_passed_on() {
    let h = host("pw", 8);
    let (a, wa) = join(&h, "Ana", "pw").unwrap();
    let (b, _) = join(&h, "Bruno", "pw").unwrap();
    let f = |n: &str, d: &[u8]| Msg::Made(vec![openmapper_collab::MadeFile { name: n.into(), data: Some(d.to_vec()) }]);
    let made = |c: &Client| loop {
        if let Msg::Made(v) = next(c) {
            break v.into_iter().map(|f| (f.name, f.data.unwrap())).collect::<Vec<_>>();
        }
    };
    a.send(f("j.sco", b"one"));
    assert_eq!(made(&b), [("j.sco".to_string(), b"one".to_vec())]);
    // (Bruno's of that name is not taken: the next thing Ana hears of is his other file)
    b.send(f("J.SCO", b"his"));
    b.send(f("k.sco", b"two"));
    assert_eq!(made(&a), [("k.sco".to_string(), b"two".to_vec())]);
    let (c, _) = join(&h, "Carla", "pw").unwrap();
    assert_eq!(made(&c), [("j.sco".to_string(), b"one".to_vec()), ("k.sco".to_string(), b"two".to_vec())]);
    // (the host may)
    h.set_role(wa.you.id, openmapper_collab::Role::Host);
    a.send(f("k.sco", b"wider"));
    assert_eq!(made(&c), [("k.sco".to_string(), b"wider".to_vec())]);
}
