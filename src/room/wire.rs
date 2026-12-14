use crate::{err, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use iroh::{
    endpoint::{presets, Connection, RecvStream, SendStream},
    Endpoint, EndpointAddr, RelayMode,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    time::Duration,
};
use tokio::time::timeout;

const PROTOCOL: &[u8] = b"clipplayer/duet/1";
pub const LIMIT: usize = 64 * 1024;
pub const MISMATCH: &str = "视频不匹配，请双方打开同一份视频文件后重试";

pub fn fingerprint(path: &str) -> Result<[u8; 32]> {
    let mut file = File::open(path).map_err(err)?;
    let length = file.metadata().map_err(err)?.len();
    if length == 0 {
        return Err("视频文件为空".into());
    }
    let mut hash = blake3::Hasher::new();
    hash.update(&length.to_le_bytes());
    let mut buf = vec![0; 131072.min(length as usize)];
    // Bound disk I/O independently of movie length.
    for i in 0..=6 {
        file.seek(SeekFrom::Start((length - buf.len() as u64) * i / 6))
            .map_err(err)?;
        file.read_exact(&mut buf).map_err(err)?;
        hash.update(&buf);
        if length == buf.len() as u64 {
            break;
        }
    }
    Ok(*hash.finalize().as_bytes())
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Invite {
    addr: EndpointAddr,
    secret: [u8; 16],
}
impl Invite {
    pub fn new(ep: &Endpoint) -> Result<Self> {
        let mut secret = [0; 16];
        getrandom::fill(&mut secret).map_err(err)?;
        let addr = ep.addr();
        if addr.ip_addrs().next().is_none() && addr.relay_urls().next().is_none() {
            return Err("未找到可用的网络地址".into());
        }
        Ok(Self { addr, secret })
    }
    pub fn code(&self) -> Result<String> {
        let prefix = if self.relay() { "CP1-W-" } else { "CP1-L-" };
        Ok(format!(
            "{prefix}{}",
            URL_SAFE_NO_PAD.encode(postcard::to_allocvec(self).map_err(err)?)
        ))
    }
    pub fn relay(&self) -> bool {
        self.addr.relay_urls().next().is_some()
    }
    pub fn parse(code: &str) -> Result<Self> {
        let fail = "邀请口令无效，请复制完整口令";
        if code.len() > 4096 {
            return Err(fail.into());
        }
        let bytes = URL_SAFE_NO_PAD
            .decode(code.get(6..).ok_or(fail)?)
            .map_err(|_| fail)?;
        let item: Self = postcard::from_bytes(&bytes).map_err(|_| fail)?;
        let known = RelayMode::Default.relay_map();
        if item.code()? != code
            || item.addr.relay_urls().any(|r| !known.contains(r))
            || item
                .addr
                .ip_addrs()
                .any(|a| a.port() == 0 || a.ip().is_multicast() || a.ip().is_unspecified())
            || item.addr.addrs.len()
                != item.addr.ip_addrs().count() + item.addr.relay_urls().count()
            || item.addr.addrs.is_empty()
        {
            return Err(fail.into());
        }
        Ok(item)
    }
}
pub async fn endpoint(wan: bool) -> Result<Endpoint> {
    let relay = if wan {
        RelayMode::Default
    } else {
        RelayMode::Disabled
    };
    let ep = Endpoint::builder(presets::Minimal)
        .relay_mode(relay)
        .alpns(vec![PROTOCOL.to_vec()])
        .bind()
        .await
        .map_err(err)?;
    if wan {
        timeout(Duration::from_secs(15), ep.online())
            .await
            .map_err(|_| "异地中继不可达，请检查网络或改用局域网模式")?;
    } else {
        for _ in 0..40 {
            if ep.addr().ip_addrs().next().is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
    Ok(ep)
}

pub async fn send<T: Serialize>(stream: &mut SendStream, value: &T) -> Result<()> {
    let bytes = serde_json::to_vec(value).map_err(err)?;
    if bytes.len() > LIMIT {
        return Err("同步内容超过 64 KiB".into());
    }
    timeout(Duration::from_secs(6), async {
        stream
            .write_all(&(bytes.len() as u32).to_be_bytes())
            .await
            .map_err(err)?;
        stream.write_all(&bytes).await.map_err(err)
    })
    .await
    .map_err(|_| "发送超时")?
}
pub async fn read<T: DeserializeOwned>(stream: &mut RecvStream) -> Result<T> {
    let mut len = [0; 4];
    stream.read_exact(&mut len).await.map_err(err)?;
    let size = u32::from_be_bytes(len) as usize;
    if size == 0 || size > LIMIT {
        return Err("无效的同步消息".into());
    }
    let mut data = vec![0; size];
    stream.read_exact(&mut data).await.map_err(err)?;
    serde_json::from_slice(&data).map_err(err)
}

pub struct Peer {
    pub conn: Connection,
    pub tx: SendStream,
    pub rx: RecvStream,
}
#[derive(Serialize, Deserialize)]
struct Hello {
    secret: [u8; 16],
    fingerprint: [u8; 32],
}
pub async fn join(ep: &Endpoint, invite: Invite, fingerprint: [u8; 32]) -> Result<Peer> {
    let conn = ep
        .connect(invite.addr, PROTOCOL)
        .await
        .map_err(|_| "连接失败，请检查口令、网络和房间状态")?;
    let (mut tx, mut rx) = conn.open_bi().await.map_err(err)?;
    send(
        &mut tx,
        &Hello {
            secret: invite.secret,
            fingerprint,
        },
    )
    .await?;
    if !read::<bool>(&mut rx).await? {
        return Err(MISMATCH.into());
    }
    Ok(Peer { conn, tx, rx })
}

pub async fn accept(
    ep: &Endpoint,
    invite: &Invite,
    fingerprint: [u8; 32],
    on_mismatch: impl Fn(),
) -> Result<Peer> {
    loop {
        let incoming = ep.accept().await.ok_or("房间已关闭")?;
        let handshake = async {
            let conn = incoming.await.map_err(err)?;
            let (mut tx, mut rx) = conn.accept_bi().await.map_err(err)?;
            let hello = read::<Hello>(&mut rx).await?;
            if hello.secret != invite.secret {
                return Err("口令错误".to_string());
            }
            let ok = hello.fingerprint == fingerprint;
            send(&mut tx, &ok).await?;
            if !ok {
                on_mismatch();
                let _ = tx.finish();
                let _ = timeout(Duration::from_millis(800), tx.stopped()).await;
                return Err(MISMATCH.into());
            }
            Ok(Peer { conn, tx, rx })
        };
        if let Ok(Ok(p)) = timeout(Duration::from_secs(6), handshake).await {
            return Ok(p);
        }
    }
}

// Explicit opt-in for a network smoke test. No video fingerprint or user
// data is used. Suppress IP hints to exercise rendezvous through a relay.
#[cfg(test)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "set TEST_DUET_RELAY=1 to contact public relay infrastructure"]
async fn relay_rendezvous() {
    if std::env::var("TEST_DUET_RELAY").as_deref() != Ok("1") {
        return;
    }
    timeout(Duration::from_secs(40), async {
        let (a, b) = tokio::try_join!(endpoint(true), endpoint(true)).unwrap();
        let mut invite = Invite::new(&a).unwrap();
        let relay = invite.addr.relay_urls().next().unwrap().clone();
        invite.addr = EndpointAddr::new(a.id()).with_relay_url(relay);
        let code = invite.code().unwrap();
        let (mut first, mut second) = tokio::try_join!(
            accept(&a, &invite, [42; 32], || {}),
            join(&b, Invite::parse(&code).unwrap(), [42; 32])
        )
        .unwrap();
        send(&mut first.tx, &42u32).await.unwrap();
        assert_eq!(read::<u32>(&mut second.rx).await.unwrap(), 42);
        first.conn.close(0u32.into(), b"done");
        second.conn.closed().await;
        tokio::join!(a.close(), b.close());
    })
    .await
    .unwrap()
}
