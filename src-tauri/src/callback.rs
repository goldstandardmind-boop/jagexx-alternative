//! Tiny local web server on http://localhost (port 80) that catches the Jagex
//! consent redirect in the user's browser. The id token arrives in the URL
//! fragment (after #), which browsers never send to servers, so the first page
//! we serve uses a line of JavaScript to send it back to /cb.

use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const PAGE: &str = r#"<!doctype html><html><head><meta charset="utf-8"><title>Shahid Raza Official</title>
<style>body{font-family:Segoe UI,system-ui,sans-serif;background:#15171b;color:#e9eaec;display:grid;place-items:center;height:100vh;margin:0}
div{text-align:center}h2{color:#f5b544}</style></head><body><div id="m"><h2>Finishing sign-in…</h2></div>
<script>
var q = location.hash.length > 1 ? location.hash.slice(1) : location.search.slice(1);
fetch('/cb?' + q).then(function () {
  document.getElementById('m').innerHTML = '<h2>Signed in!</h2><p>You can close this tab and go back to Shahid Raza Official.</p>';
}).catch(function () {
  document.getElementById('m').innerHTML = '<h2>Almost done</h2><p>Copy this page\'s address and paste it into Shahid Raza Official.</p>';
});
</script></body></html>"#;

type Slot = Arc<Mutex<Option<tokio::sync::oneshot::Sender<String>>>>;

/// Starts listening on 127.0.0.1:80 and [::1]:80. Sends the full redirect URL
/// (as http://localhost/#...) once. Abort the returned handle to stop.
pub async fn start(tx: tokio::sync::oneshot::Sender<String>) -> Result<tauri::async_runtime::JoinHandle<()>, String> {
    let v4 = TcpListener::bind("127.0.0.1:80").await;
    let v6 = TcpListener::bind("[::1]:80").await;
    if v4.is_err() && v6.is_err() {
        return Err(format!("port 80 busy: {}", v4.err().map(|e| e.to_string()).unwrap_or_default()));
    }
    let slot: Slot = Arc::new(Mutex::new(Some(tx)));
    let listeners: Vec<TcpListener> = [v4.ok(), v6.ok()].into_iter().flatten().collect();
    Ok(tauri::async_runtime::spawn(async move {
        let mut tasks = Vec::new();
        for l in listeners {
            let slot = slot.clone();
            tasks.push(tokio::spawn(async move {
                loop {
                    let Ok((stream, _)) = l.accept().await else { break };
                    let slot = slot.clone();
                    tokio::spawn(async move {
                        let _ = handle(stream, slot).await;
                    });
                }
            }));
        }
        // Keep the listeners alive until this task is aborted.
        struct AbortOnDrop(Vec<tokio::task::JoinHandle<()>>);
        impl Drop for AbortOnDrop {
            fn drop(&mut self) {
                for t in &self.0 {
                    t.abort();
                }
            }
        }
        let _guard = AbortOnDrop(tasks);
        std::future::pending::<()>().await;
    }))
}

async fn handle(mut stream: TcpStream, slot: Slot) -> std::io::Result<()> {
    let mut buf = vec![0u8; 16 * 1024];
    let mut n = 0;
    // Read until the end of the request headers (or the buffer is full).
    loop {
        let r = stream.read(&mut buf[n..]).await?;
        if r == 0 {
            break;
        }
        n += r;
        if buf[..n].windows(4).any(|w| w == b"\r\n\r\n") || n == buf.len() {
            break;
        }
    }
    let req = String::from_utf8_lossy(&buf[..n]);
    let path = req.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("/");

    let body = if let Some(q) = path.strip_prefix("/cb?") {
        if !q.is_empty() {
            if let Some(tx) = slot.lock().unwrap().take() {
                let _ = tx.send(format!("http://localhost/#{q}"));
            }
        }
        "ok"
    } else {
        PAGE
    };
    let ctype = if body == "ok" { "text/plain" } else { "text/html; charset=utf-8" };
    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(resp.as_bytes()).await?;
    stream.shutdown().await
}
