mod notes;
mod playback;
#[cfg(test)]
mod tests;
mod wire;
pub(crate) use wire::fingerprint;

use crate::{err, lock, vault::Note, App, Result, Shared};
use notes::{Change, Link};
use playback::{Control, Timeline};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager};
use tokio::{
    sync::{mpsc, oneshot},
    time::{interval, timeout, MissedTickBehavior},
};
use wire::{Invite, Peer};

#[derive(Serialize, Deserialize, Debug)]
enum Message {
    Action(Control),
    Sync(Timeline),
    Chat {
        ms: u64,
        text: String,
    },
    Edit(Change),
    Ping,
    #[serde(skip)]
    Refresh,
}

pub struct Live {
    id: u64,
    path: String,
    host: bool,
    connected: bool,
    invitation: Option<String>,
    tx: mpsc::Sender<Message>,
    _cancel: oneshot::Sender<()>,
    links: HashMap<[u8; 16], Link>,
}
pub type Room = Mutex<Option<Live>>;
impl Live {
    fn send(&self, message: Message) -> Result<()> {
        if !self.connected {
            return Err("对方还未连接".into());
        }
        if !matches!(message, Message::Refresh)
            && serde_json::to_vec(&message).map_err(err)?.len() > wire::LIMIT
        {
            return Err("同步内容超过 64 KiB".into());
        }
        self.tx
            .try_send(message)
            .map_err(|_| "连接繁忙，请稍后重试".to_owned())
    }
}
fn emit(app: &AppHandle, data: Value) {
    let _ = app.emit("room", data);
}
fn notice(app: &AppHandle, message: &str) {
    let _ = app.emit("notice", message);
}

pub fn leave(app: &AppHandle, state: &App, reason: &str) -> Result<()> {
    let mut guard = lock(&state.room)?;
    if let Some(room) = guard.take() {
        if room.connected {
            lock(&state.player)?.put("pause", "yes")?;
        }
        emit(app, json!({"type":"left","reason":reason}))
    }
    Ok(())
}
pub fn handle(state: &App, op: &str, value: &str) -> Result<()> {
    let Some(control) = Control::parse(op, value) else {
        return lock(&state.player)?.action(op, value);
    };
    let guard = lock(&state.room)?;
    if let Some(live) = guard.as_ref().filter(|l| l.connected) {
        if !live.host {
            return live.send(Message::Action(control));
        }
        control.apply(&mut *lock(&state.player)?)?;
        live.send(Message::Refresh)
    } else {
        control.apply(&mut *lock(&state.player)?)
    }
}
pub fn publish(app: &AppHandle, n: &Note, create: bool) {
    let state = app.state::<App>();
    let Ok(mut guard) = state.room.lock() else {
        return;
    };
    if let Some(live) = guard
        .as_mut()
        .filter(|l| l.connected && l.path == n.meta.media_path)
    {
        match live.publish(n, create) {
            Ok(()) if create => emit(app, json!({"type":"shared","id":n.meta.id})),
            Err(e) => notice(app, &format!("笔记已在本地保存，未同步：{e}")),
            _ => {}
        }
    }
}

#[tauri::command]
pub fn room_leave(app: AppHandle, state: Shared) -> Result<()> {
    leave(&app, &state, "已退出共看")
}
#[tauri::command]
pub fn room_copy(state: Shared) -> Result<()> {
    let room = lock(&state.room)?;
    let code = room
        .as_ref()
        .and_then(|l| l.invitation.as_ref())
        .ok_or("暂无口令")?;
    arboard::Clipboard::new()
        .map_err(err)?
        .set_text(code.as_str())
        .map_err(err)
}
#[tauri::command]
pub fn room_chat(state: Shared, text: String) -> Result<u64> {
    let text = text.trim().to_owned();
    if text.is_empty() || text.chars().count() > 1000 {
        return Err("消息需为 1 至 1000 字".into());
    }
    let room = lock(&state.room)?;
    let live = room.as_ref().ok_or("请先连接")?;
    let ms = (lock(&state.player)?.num("time-pos") * 1000.).round() as u64;
    live.send(Message::Chat { ms, text })?;
    Ok(ms)
}
#[tauri::command]
pub fn room_share(state: Shared, id: String) -> Result<()> {
    let mut room = lock(&state.room)?;
    let live = room.as_mut().filter(|r| r.connected).ok_or("请先连接")?;
    let n = lock(&*state.vault()?)?.read(&id)?;
    if n.meta.media_path != live.path {
        return Err("只能分享当前影片的笔记".into());
    }
    if live.shared(&id) {
        return Ok(());
    }
    live.publish(&n, true)
}

#[tauri::command]
pub fn room_start(app: AppHandle, state: Shared, code: String, wan: bool) -> Result<()> {
    static ID: AtomicU64 = AtomicU64::new(1);
    let code = code.trim();
    let invite = if code.is_empty() {
        None
    } else {
        Some(Invite::parse(code)?)
    };
    if invite.as_ref().is_some_and(|v| v.relay() != wan) {
        return Err("请选择与口令对应的连接模式".into());
    }
    let mut room = lock(&state.room)?;
    if room.is_some() {
        return Err("请先退出当前共看".into());
    }
    let path = {
        let p = lock(&state.player)?;
        if !p.loaded || p.num("duration") <= 0. {
            return Err("请先打开本地视频".into());
        }
        p.put("pause", "yes")?;
        p.path.clone()
    };
    let id = ID.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = mpsc::channel(64);
    let (cancel, mut stop) = oneshot::channel();
    *room = Some(Live {
        id,
        path: path.clone(),
        host: invite.is_none(),
        connected: false,
        tx,
        _cancel: cancel,
        links: HashMap::new(),
        invitation: None,
    });
    tauri::async_runtime::spawn(async move {
        let result = run(&app, id, path, invite, wan, rx, &mut stop).await;
        let state = app.state::<App>();
        let mut room = match lock(&state.room) {
            Ok(r) => r,
            Err(_) => return,
        };
        if room.as_ref().is_some_and(|l| l.id == id) {
            if room.take().is_some_and(|l| l.connected) {
                if let Ok(p) = state.player.lock() {
                    let _ = p.put("pause", "yes");
                }
            }
            let reason = result.err().unwrap_or_else(|| "对方已退出共看".into());
            emit(&app, json!({"type":"left","reason":reason}));
        }
    });
    Ok(())
}
fn active<T>(
    app: &AppHandle,
    id: u64,
    callback: impl FnOnce(&App, &mut Live) -> Result<T>,
) -> Result<T> {
    let state = app.state::<App>();
    let mut guard = lock(&state.room)?;
    let live = guard.as_mut().filter(|l| l.id == id).ok_or("共看已结束")?;
    callback(&state, live)
}

async fn run(
    app: &AppHandle,
    id: u64,
    path: String,
    invite: Option<Invite>,
    wan: bool,
    rx: mpsc::Receiver<Message>,
    stop: &mut oneshot::Receiver<()>,
) -> Result<()> {
    let host = invite.is_none();
    let (ep, mut peer) = tokio::select! {
        _=&mut *stop=>return Ok(()),
        result=connect(app,id,path,invite,wan)=>result?,
    };
    active(app, id, |state, live| {
        lock(&state.player)?.put("pause", "yes")?;
        live.connected = true;
        live.invitation = None;
        emit(app, json!({"type":"connected","host":host}));
        Ok(())
    })?;
    let result = tokio::select! {
        _=stop=>Ok(()),
        r=exchange(app,id,host,&mut peer,rx)=>r,
    };
    peer.conn.close(0u32.into(), b"left");
    ep.close().await;
    result
}
async fn connect(
    app: &AppHandle,
    id: u64,
    path: String,
    invite: Option<Invite>,
    wan: bool,
) -> Result<(iroh::Endpoint, Peer)> {
    let fingerprint = tokio::task::spawn_blocking(move || wire::fingerprint(&path))
        .await
        .map_err(err)??;
    let ep = wire::endpoint(wan).await?;
    let peer = if let Some(invite) = invite {
        timeout(
            Duration::from_secs(20),
            wire::join(&ep, invite, fingerprint),
        )
        .await
        .map_err(|_| "连接超时，请确认双方的连接模式、网络和口令")??
    } else {
        let invite = Invite::new(&ep)?;
        if invite.relay() != wan {
            return Err("中继未就绪，请重新创建".into());
        }
        let code = invite.code()?;
        active(app, id, |_, live| {
            live.invitation = Some(code.clone());
            emit(app, json!({"type":"waiting","code":code}));
            Ok(())
        })?;
        timeout(
            Duration::from_secs(900),
            wire::accept(&ep, &invite, fingerprint, || notice(app, wire::MISMATCH)),
        )
        .await
        .map_err(|_| "等待超时，请重新创建共看")??
    };
    Ok((ep, peer))
}

fn receive(app: &AppHandle, id: u64, msg: Message, delay: f64) -> Result<()> {
    active(app, id, |state, live| {
        match msg {
            Message::Sync(t) if !live.host => t.follow(&*lock(&state.player)?, delay)?,
            Message::Action(op) if live.host => {
                if let Err(e) = op.apply(&mut *lock(&state.player)?) {
                    notice(app, &e)
                }
                live.send(Message::Refresh)?
            }
            Message::Ping if live.host => {}
            Message::Chat { ms, text }
                if !text.trim().is_empty()
                    && text.chars().count() <= 1000
                    && ms < 1_000_000_000 =>
            {
                emit(app, json!({"type":"chat","text":text,"ms":ms}));
            }
            Message::Edit(change) => {
                let db = state.vault()?;
                let (n, new, conflict) = live.receive(change, &*lock(&db)?, &state.player)?;
                emit(
                    app,
                    json!({"type":"edit","note":n,"new":new,"conflict":conflict}),
                );
                if new {
                    let mut cfg = lock(&db)?.config.clone();
                    cfg.auto_ai = false;
                    cfg.auto_asr = false;
                    let handle = app.clone();
                    tauri::async_runtime::spawn_blocking(move || {
                        crate::capture::prepare(handle, db, n, cfg)
                    });
                }
            }
            _ => return Err("收到无效的共看指令".into()),
        }
        Ok(())
    })
}

async fn exchange(
    app: &AppHandle,
    id: u64,
    host: bool,
    peer: &mut Peer,
    mut rx: mpsc::Receiver<Message>,
) -> Result<()> {
    let mut tick = interval(Duration::from_millis(if host { 400 } else { 1500 }));
    tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut last_info = std::time::Instant::now() - Duration::from_secs(5);
    let mut delay = 0.;
    let lost = "对方已离开或网络中断，已暂停播放";
    loop {
        // Keep the same read future across ticks. Dropping a partial frame
        // would desynchronize the length-prefixed stream.
        let input = timeout(Duration::from_secs(10), wire::read::<Message>(&mut peer.rx));
        tokio::pin!(input);
        loop {
            let outgoing = tokio::select! {
                msg=&mut input=>{
                    let msg=msg.map_err(|_|lost)?.map_err(|_|lost)?;
                    receive(app,id,msg,delay)?;
                    break
                }
                next=rx.recv()=>next.ok_or(lost)?,
                _=tick.tick()=>{
                    if last_info.elapsed()>Duration::from_secs(2){
                        if let Some(path)=peer.conn.paths().iter().find(|p|p.is_selected()){
                            let rtt=path.rtt();delay=rtt.as_secs_f64()/2.;
                            emit(app,json!({"type":"latency","relay":path.is_relay(),"ms":rtt.as_millis()}));
                        }
                        last_info=std::time::Instant::now();
                    }
                    if host{Message::Refresh}else{Message::Ping}
                }
            };
            let outgoing = if matches!(outgoing, Message::Refresh) {
                active(app, id, |state, _| {
                    Ok(Message::Sync(Timeline::sample(&*lock(&state.player)?)))
                })?
            } else {
                outgoing
            };
            wire::send(&mut peer.tx, &outgoing)
                .await
                .map_err(|_| lost)?;
        }
    }
}
