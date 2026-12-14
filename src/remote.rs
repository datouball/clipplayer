use crate::{err, lock, Result};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tauri::{AppHandle, Emitter, State};

struct Server {
    url: String,
    running: Arc<AtomicBool>,
}
impl Drop for Server {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Release)
    }
}
#[derive(Default)]
pub struct Remote(Mutex<Option<Server>>);
#[tauri::command]
pub fn remote(app: AppHandle, state: State<Remote>, op: String) -> Result<String> {
    let mut server = lock(&state.0)?;
    if op == "stop" {
        *server = None
    }
    if op == "start" && server.is_none() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(err)?;
        listener.set_nonblocking(true).map_err(err)?;
        let host = listener.local_addr().map_err(err)?.to_string();
        let mut bytes = [0u8; 16];
        getrandom::fill(&mut bytes).map_err(err)?;
        let path = format!("/{:032x}/", u128::from_ne_bytes(bytes));
        let running = Arc::new(AtomicBool::new(true));
        let alive = running.clone();
        let url = format!("http://{host}{path}");
        std::thread::spawn(move || {
            while alive.load(Ordering::Acquire) {
                if let Ok((mut socket, _)) = listener.accept() {
                    let _ = socket.set_read_timeout(Some(Duration::from_secs(1)));
                    let _ = socket.set_write_timeout(Some(Duration::from_secs(1)));
                    let _ = serve(&mut socket, &host, &path, |action| {
                        if alive.load(Ordering::Acquire) {
                            let _ = app.emit("remote-action", action);
                        }
                    });
                } else {
                    std::thread::sleep(Duration::from_millis(60))
                }
            }
        });
        *server = Some(Server { url, running });
    }
    Ok(server.as_ref().map(|s| s.url.clone()).unwrap_or_default())
}
fn serve(
    socket: &mut TcpStream,
    host: &str,
    path: &str,
    send: impl FnOnce(&str),
) -> std::io::Result<()> {
    let mut bytes = [0u8; 8192];
    let mut n = 0;
    while n < bytes.len() && !bytes[..n].windows(4).any(|v| v == b"\r\n\r\n") {
        let count = socket.read(&mut bytes[n..])?;
        if count == 0 {
            return Ok(());
        }
        n += count;
    }
    let request = String::from_utf8_lossy(&bytes[..n]);
    let mut lines = request.lines();
    let first = lines.next().unwrap_or_default();
    let mut words = first.split_whitespace();
    let method = words.next().unwrap_or_default();
    let target = words.next().unwrap_or_default();
    let headers: Vec<_> = lines
        .take_while(|s| !s.is_empty())
        .filter_map(|s| s.split_once(':'))
        .collect();
    let has = |k: &str, v: &str| {
        headers
            .iter()
            .any(|(name, val)| name.eq_ignore_ascii_case(k) && val.trim() == v)
    };
    let action = target.strip_prefix(path);
    let (status, page) = if !has("Host", host) {
        ("403 Forbidden", "")
    } else if method == "GET" && action == Some("") {
        ("200 OK", include_str!("remote.html"))
    } else if method == "POST"
        && has("Origin", &format!("http://{host}"))
        && matches!(
            action,
            Some(
                "toggle"
                    | "skipBack"
                    | "skipAhead"
                    | "louder"
                    | "quieter"
                    | "mute"
                    | "full"
                    | "sub"
            )
        )
    {
        send(action.unwrap());
        ("204 No Content", "")
    } else {
        ("404 Not Found", "")
    };
    write!(socket,"HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'\r\nReferrer-Policy: same-origin\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",page.len())
}
