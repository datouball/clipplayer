use super::*;
use crate::{
    player::Player,
    vault::{Config, Vault},
};
use std::{fs, thread};
const SAMPLE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/sample/Dusk.mkv");

fn session(host: bool, path: &str) -> (Live, mpsc::Receiver<Message>) {
    let (tx, rx) = mpsc::channel(8);
    let (cancel, _) = oneshot::channel();
    (
        Live {
            id: 1,
            host,
            path: path.into(),
            connected: true,
            tx,
            invitation: None,
            _cancel: cancel,
            links: HashMap::new(),
        },
        rx,
    )
}

#[test]
fn peer_payload_excludes_private_fields() {
    let (mut live, mut rx) = session(true, SAMPLE);
    let mut n = Note::default();
    n.meta.id = "local-id".into();
    n.meta.media_path = SAMPLE.into();
    n.meta.subtitle_file = "secret-sub.srt".into();
    n.personal = "private".into();
    n.meta.flashcards = serde_json::from_value(serde_json::json!([{
        "term":"private word","meaning":"private definition","before":"","after":"","translation":""
    }]))
    .unwrap();
    n.meta.shared_comment = "shared".into();
    live.publish(&n, false).unwrap();
    assert!(rx.try_recv().is_err());
    live.publish(&n, true).unwrap();
    let raw = serde_json::to_string(&rx.try_recv().unwrap()).unwrap();
    for s in [
        "local-id",
        "private",
        "secret-sub",
        "Dusk",
        "media_path",
        "frame_image",
        "audio_clip",
        "card_options",
        "flashcards",
    ] {
        assert!(!raw.contains(s))
    }
    assert!(raw.contains("shared"));
    n.personal.push('!');
    live.publish(&n, false).unwrap();
    assert!(rx.try_recv().is_err());
    assert!(Control::parse("subtitle", "other.srt").is_none());
    assert!(Control::parse("loadfile", "foo").is_none());
    assert!(Invite::parse("CP1-L-invalid").is_err());
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn encrypted_duet_rejects_mismatch_then_exchanges_messages() {
    timeout(Duration::from_secs(16), async {
        let a = wire::endpoint(false).await.unwrap();
        let b = wire::endpoint(false).await.unwrap();
        let invite = Invite::new(&a).unwrap();
        let code = invite.code().unwrap();
        assert!(code.starts_with("CP1-L-"));
        let fp = wire::fingerprint(SAMPLE).unwrap();
        let server = async {
            let mut peer = wire::accept(&a, &invite, fp, || {}).await.unwrap();
            let m: Message = wire::read(&mut peer.rx).await.unwrap();
            assert!(matches!(m,Message::Chat{text,ms:2345} if text=="嗨 🐿"));
            wire::send(&mut peer.tx, &Message::Action(Control::Seek(2.5)))
                .await
                .unwrap();
            peer
        };
        let client = async {
            let bad = wire::join(&b, Invite::parse(&code).unwrap(), [0; 32]).await;
            assert!(matches!(bad,Err(e) if e==wire::MISMATCH));
            let mut peer = wire::join(&b, Invite::parse(&code).unwrap(), fp)
                .await
                .unwrap();
            wire::send(
                &mut peer.tx,
                &Message::Chat {
                    ms: 2345,
                    text: "嗨 🐿".into(),
                },
            )
            .await
            .unwrap();
            let m: Message = wire::read(&mut peer.rx).await.unwrap();
            assert!(matches!(m, Message::Action(Control::Seek(2.5))));
            peer
        };
        let (first, second) = tokio::join!(server, client);
        first.conn.close(0u32.into(), b"left");
        second.conn.closed().await;
        tokio::join!(a.close(), b.close());
    })
    .await
    .unwrap()
}

fn wait_for(p: &mut Player, condition: impl Fn(&Player) -> bool) {
    for _ in 0..150 {
        p.status();
        if p.loaded && p.prop("seeking") != "yes" && condition(p) {
            return;
        }
        thread::sleep(Duration::from_millis(20));
    }
    panic!("mpv failed to reach expected state: {}", p.status())
}
fn next_edit(rx: &mut mpsc::Receiver<Message>) -> Change {
    let Message::Edit(c) = rx.try_recv().unwrap() else {
        panic!("expected note")
    };
    c
}

#[test]
#[ignore = "needs TEST_LIBMPV"]
fn two_local_players_and_vaults() {
    let dir = std::env::temp_dir().join(format!(
        "clip-duet-test-{}",
        chrono::Local::now().timestamp_nanos_opt().unwrap()
    ));
    fs::create_dir_all(&dir).unwrap();
    let copy = dir.join("另一台电脑 剧集.mkv");
    fs::copy(SAMPLE, &copy).unwrap();
    let other = copy.to_str().unwrap();
    assert_eq!(
        wire::fingerprint(SAMPLE).unwrap(),
        wire::fingerprint(other).unwrap()
    );
    {
        let mut a = Player::create(0).unwrap();
        let mut b = Player::create(0).unwrap();
        a.load(SAMPLE, 2.5, true).unwrap();
        b.load(other, 0., true).unwrap();
        wait_for(&mut a, |p| p.num("time-pos") > 2.4);
        wait_for(&mut b, |_| true);
        Control::Speed(1.5).apply(&mut a).unwrap();
        Timeline::sample(&a).follow(&b, 0.).unwrap();
        wait_for(&mut b, |p| (p.num("time-pos") - 2.5).abs() < 0.06);
        assert_eq!(b.num("speed"), 1.5);
        Control::Toggle.apply(&mut a).unwrap();
        Timeline::sample(&a).follow(&b, 0.).unwrap();
        wait_for(&mut b, |p| p.num("time-pos") > 2.9);
        Control::Pause.apply(&mut a).unwrap();
        Control::Seek(7.).apply(&mut a).unwrap();
        wait_for(&mut a, |p| (p.num("time-pos") - 7.).abs() < 0.06);
        Timeline::sample(&a).follow(&b, 0.).unwrap();
        wait_for(&mut b, |p| {
            p.prop("pause") == "yes" && (p.num("time-pos") - 7.).abs() < 0.06
        });
        let (mut host, mut from_host) = session(true, SAMPLE);
        let (mut guest, mut from_guest) = session(false, other);
        let va = Vault::open(dir.join("a")).unwrap();
        let vb = Vault::open(dir.join("b")).unwrap();
        let mut draft = Note::capture(&a, &Config::default(), None).unwrap();
        draft.personal = "private".into();
        draft.meta.shared_comment = "共同讨论".into();
        let n = va.save(draft).unwrap();
        host.publish(&n, true).unwrap();
        let pb = Mutex::new(b);
        let pa = Mutex::new(a);
        let (mut remote, new, _) = guest.receive(next_edit(&mut from_host), &vb, &pb).unwrap();
        assert!(new);
        assert_eq!(remote.meta.media_path, other);
        assert_eq!(remote.meta.shared_comment, "共同讨论");
        assert_eq!(remote.personal, "");
        assert_eq!(remote.meta.timestamp_ms, n.meta.timestamp_ms);
        remote.translation = "看水面上的光。".into();
        remote = vb.edit(remote).unwrap();
        guest.publish(&remote, false).unwrap();
        let (mut updated, new, _) = host.receive(next_edit(&mut from_guest), &va, &pa).unwrap();
        assert!(!new);
        assert_eq!(updated.personal, "private");
        assert_eq!(updated.translation, remote.translation);
        updated.quote = "host".into();
        remote.quote = "guest".into();
        host.publish(&va.edit(updated).unwrap(), false).unwrap();
        guest.publish(&vb.edit(remote).unwrap(), false).unwrap();
        for (l, rx, v, p) in [
            (&mut host, &mut from_guest, &va, &pa),
            (&mut guest, &mut from_host, &vb, &pb),
        ] {
            let (n, _, conflict) = l.receive(next_edit(rx), v, p).unwrap();
            assert!(conflict);
            assert_eq!(n.quote, "host");
            assert_eq!(
                v.list(&json!({"tag":"共看冲突副本"})).unwrap()[0].quote,
                "guest"
            );
        }
    }
    fs::remove_dir_all(dir).unwrap()
}
