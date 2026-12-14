//! Quick Send: temporary file transfer between this PC and a phone on the same network.
//!
//! Files are served over plain HTTP under a random, unguessable path token that is shown
//! to the user as a QR code. A session closes itself when it expires (and, optionally,
//! once every file has been downloaded). The same page lets the phone upload files back
//! to the PC. Traffic never leaves the local network.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::service::file_drop::{format_bytes, local_lan_ip};

const CHUNK: usize = 64 * 1024;
const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_UPLOAD_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const MAX_CONNECTIONS: usize = 16;
const IO_TIMEOUT: Duration = Duration::from_secs(30);
const ACCEPT_POLL: Duration = Duration::from_millis(80);
const MAX_EVENTS: usize = 20;

#[derive(Debug, Clone)]
pub struct OutgoingFile {
    pub id: u64,
    pub name: String,
    pub path: PathBuf,
    pub size_bytes: u64,
    /// Completed downloads during the current session.
    pub downloads: u32,
}

#[derive(Debug, Clone)]
pub struct ReceivedFile {
    pub name: String,
    pub path: PathBuf,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Copy)]
pub struct ShareOptions {
    pub expiry: Duration,
    pub stop_when_done: bool,
    pub allow_upload: bool,
}

#[derive(Debug, Clone)]
pub struct LanAddress {
    pub ip: Ipv4Addr,
    pub interface: String,
}

#[derive(Debug, Clone)]
pub struct SessionInfo {
    pub url: String,
    pub remaining: Duration,
    pub allow_upload: bool,
    pub stop_when_done: bool,
    pub active_connections: usize,
}

struct Session {
    token: String,
    url: String,
    expires_at: Instant,
    opts: ShareOptions,
    /// False once the link expired, was stopped, or auto-stopped. No new requests are accepted.
    accepting: Arc<AtomicBool>,
    /// True only on a manual stop (or a new session): aborts transfers already in progress.
    cancelled: Arc<AtomicBool>,
}

#[derive(Default)]
struct Inner {
    next_id: u64,
    files: Vec<OutgoingFile>,
    received: Vec<ReceivedFile>,
    session: Option<Session>,
    events: Vec<String>,
}

impl Inner {
    fn push_event(&mut self, msg: String) {
        self.events.push(msg);
        if self.events.len() > MAX_EVENTS {
            self.events.remove(0);
        }
    }

    fn session_for(&self, token: &str) -> Option<&Session> {
        self.session.as_ref().filter(|s| s.token == token)
    }
}

fn lock(m: &Mutex<Inner>) -> MutexGuard<'_, Inner> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub struct QuickSendService {
    inner: Arc<Mutex<Inner>>,
    active: Arc<AtomicUsize>,
    inbox_dir: PathBuf,
    addresses: Mutex<Option<Vec<LanAddress>>>,
}

impl QuickSendService {
    pub fn new() -> Self {
        let base = dirs::download_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(std::env::temp_dir);
        Self::with_inbox(base.join("Quick Send"))
    }

    fn with_inbox(inbox_dir: PathBuf) -> Self {
        Self {
            inner: Arc::new(Mutex::new(Inner::default())),
            active: Arc::new(AtomicUsize::new(0)),
            inbox_dir,
            addresses: Mutex::new(None),
        }
    }

    // ---- Outgoing files -------------------------------------------------------------

    pub fn files(&self) -> Vec<OutgoingFile> {
        lock(&self.inner).files.clone()
    }

    pub fn add_path(&self, path: &Path) {
        if !path.is_file() {
            return;
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.to_string_lossy().to_string());
        let size_bytes = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        let mut g = lock(&self.inner);
        if g.files.iter().any(|f| f.path == path) {
            return;
        }
        g.next_id += 1;
        let id = g.next_id;
        g.files.push(OutgoingFile {
            id,
            name,
            path: path.to_path_buf(),
            size_bytes,
            downloads: 0,
        });
    }

    pub fn remove(&self, id: u64) {
        lock(&self.inner).files.retain(|f| f.id != id);
    }

    pub fn clear(&self) {
        lock(&self.inner).files.clear();
    }

    // ---- Received files -------------------------------------------------------------

    pub fn received(&self) -> Vec<ReceivedFile> {
        lock(&self.inner).received.clone()
    }

    /// Forgets the received list. Files on disk are kept.
    pub fn clear_received(&self) {
        lock(&self.inner).received.clear();
    }

    pub fn inbox_dir(&self) -> &Path {
        &self.inbox_dir
    }

    // ---- Network adapters -----------------------------------------------------------

    /// Local IPv4 addresses a phone could reach, best candidate first. Cached until refreshed.
    pub fn addresses(&self) -> Vec<LanAddress> {
        let mut g = self.addresses.lock().unwrap_or_else(|e| e.into_inner());
        g.get_or_insert_with(detect_lan_addresses).clone()
    }

    pub fn refresh_addresses(&self) {
        let fresh = detect_lan_addresses();
        *self.addresses.lock().unwrap_or_else(|e| e.into_inner()) = Some(fresh);
    }

    // ---- Session --------------------------------------------------------------------

    /// Starts a new share bound to `ip`. Any previous session is cancelled. Returns the URL.
    pub fn start(&self, ip: Ipv4Addr, opts: ShareOptions) -> Result<String, String> {
        self.stop();

        let listener = TcpListener::bind(SocketAddr::new(IpAddr::V4(ip), 0))
            .map_err(|e| format!("cannot open a port on {ip}: {e}"))?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let token = random_hex(16)?;
        let url = format!("http://{ip}:{port}/{token}/");

        let accepting = Arc::new(AtomicBool::new(true));
        let cancelled = Arc::new(AtomicBool::new(false));
        {
            let mut g = lock(&self.inner);
            for f in &mut g.files {
                f.downloads = 0;
            }
            g.session = Some(Session {
                token: token.clone(),
                url: url.clone(),
                expires_at: Instant::now() + opts.expiry,
                opts,
                accepting: Arc::clone(&accepting),
                cancelled: Arc::clone(&cancelled),
            });
        }

        let ctx = Arc::new(ServerCtx {
            inner: Arc::clone(&self.inner),
            token,
            accepting,
            cancelled,
            active: Arc::clone(&self.active),
            inbox_dir: self.inbox_dir.clone(),
        });
        std::thread::Builder::new()
            .name("quick-send-accept".into())
            .spawn(move || accept_loop(listener, ctx))
            .map_err(|e| e.to_string())?;

        Ok(url)
    }

    /// Stops the share and aborts transfers in progress.
    pub fn stop(&self) {
        if let Some(s) = lock(&self.inner).session.take() {
            s.accepting.store(false, Ordering::Release);
            s.cancelled.store(true, Ordering::Release);
        }
    }

    /// Pushes the expiry time back by `by` (counted from now if the clock already ran out).
    pub fn extend(&self, by: Duration) {
        let mut g = lock(&self.inner);
        if let Some(s) = g.session.as_mut() {
            s.expires_at = s.expires_at.max(Instant::now()) + by;
        }
    }

    pub fn is_sharing(&self) -> bool {
        lock(&self.inner)
            .session
            .as_ref()
            .is_some_and(|s| s.accepting.load(Ordering::Acquire))
    }

    /// Current session, or `None` if there is none. Clears a session that has ended
    /// (expired or auto-stopped); transfers already running are allowed to finish.
    pub fn session_info(&self) -> Option<SessionInfo> {
        let mut g = lock(&self.inner);
        if g
            .session
            .as_ref()
            .is_some_and(|s| !s.accepting.load(Ordering::Acquire))
        {
            g.session = None;
        }
        g.session.as_ref().map(|s| SessionInfo {
            url: s.url.clone(),
            remaining: s.expires_at.saturating_duration_since(Instant::now()),
            allow_upload: s.opts.allow_upload,
            stop_when_done: s.opts.stop_when_done,
            active_connections: self.active.load(Ordering::Acquire),
        })
    }

    /// Notifications produced by the server thread since the last call.
    pub fn take_events(&self) -> Vec<String> {
        std::mem::take(&mut lock(&self.inner).events)
    }
}

// ---- Network detection ------------------------------------------------------------

fn is_virtual_adapter(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    [
        "vethernet", "virtual", "vmware", "vbox", "hyper-v", "wsl", "docker", "loopback", "vpn",
        "wireguard", "tailscale", "zerotier", "hamachi", "bluetooth", "npcap", "teredo", "isatap",
        "tap-", "tun",
    ]
    .iter()
    .any(|k| n.contains(k))
}

fn detect_lan_addresses() -> Vec<LanAddress> {
    let default_route: Option<Ipv4Addr> = local_lan_ip().parse().ok();
    let networks = sysinfo::Networks::new_with_refreshed_list();
    let mut out: Vec<LanAddress> = Vec::new();
    for (name, data) in &networks {
        for net in data.ip_networks() {
            if let IpAddr::V4(ip) = net.addr {
                if ip.is_loopback() || ip.is_link_local() || ip.is_unspecified() {
                    continue;
                }
                out.push(LanAddress {
                    ip,
                    interface: name.clone(),
                });
            }
        }
    }
    // Real Wi-Fi/Ethernet adapters with private addresses first, then virtual/VPN ones.
    out.sort_by_key(|a| {
        let rank = match (a.ip.is_private(), is_virtual_adapter(&a.interface)) {
            (true, false) => 0,
            (true, true) => 1,
            (false, false) => 2,
            (false, true) => 3,
        };
        (rank, Some(a.ip) != default_route)
    });
    let mut seen = HashSet::new();
    out.retain(|a| seen.insert(a.ip));
    out
}

// ---- HTTP server ------------------------------------------------------------------

struct ServerCtx {
    inner: Arc<Mutex<Inner>>,
    token: String,
    accepting: Arc<AtomicBool>,
    cancelled: Arc<AtomicBool>,
    active: Arc<AtomicUsize>,
    inbox_dir: PathBuf,
}

impl ServerCtx {
    /// True when this session's link has run out of time or been replaced.
    fn expired(&self) -> bool {
        lock(&self.inner)
            .session_for(&self.token)
            .map_or(true, |s| Instant::now() >= s.expires_at)
    }

    fn push_event(&self, msg: String) {
        lock(&self.inner).push_event(msg);
    }

    fn check_cancelled(&self) -> io::Result<()> {
        if self.cancelled.load(Ordering::Acquire) {
            Err(io::Error::new(io::ErrorKind::Interrupted, "share stopped"))
        } else {
            Ok(())
        }
    }
}

struct ActiveGuard(Arc<AtomicUsize>);

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

fn accept_loop(listener: TcpListener, ctx: Arc<ServerCtx>) {
    while ctx.accepting.load(Ordering::Acquire) {
        if ctx.expired() {
            if ctx.accepting.swap(false, Ordering::AcqRel) {
                ctx.push_event("Quick Send link expired".into());
            }
            break;
        }
        match listener.accept() {
            Ok((stream, _)) => {
                if ctx.active.load(Ordering::Acquire) >= MAX_CONNECTIONS {
                    continue; // drop the connection; the phone can retry
                }
                ctx.active.fetch_add(1, Ordering::AcqRel);
                let guard = ActiveGuard(Arc::clone(&ctx.active));
                let ctx = Arc::clone(&ctx);
                std::thread::spawn(move || {
                    let _guard = guard;
                    let _ = handle_connection(stream, &ctx);
                });
            }
            // WouldBlock means no pending connection. Other errors (e.g. a reset during the
            // handshake) are transient; the loop still ends at expiry.
            Err(_) => std::thread::sleep(ACCEPT_POLL),
        }
    }
}

struct Request {
    method: String,
    path: String,
    query: String,
    content_length: Option<u64>,
}

fn read_head(stream: &mut TcpStream) -> io::Result<Option<(String, Vec<u8>)>> {
    let mut buf = Vec::with_capacity(2048);
    let mut tmp = [0u8; 2048];
    loop {
        let n = stream.read(&mut tmp)?;
        if n == 0 {
            return Ok(None);
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&buf[..pos]).into_owned();
            return Ok(Some((head, buf[pos + 4..].to_vec())));
        }
        if buf.len() > MAX_HEADER_BYTES {
            return Ok(None);
        }
    }
}

fn parse_request(head: &str) -> Option<Request> {
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split_whitespace();
    let method = first.next()?.to_string();
    let target = first.next()?;
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let mut content_length = None;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                content_length = v.trim().parse().ok();
            }
        }
    }
    Some(Request {
        method,
        path: path.to_string(),
        query: query.to_string(),
        content_length,
    })
}

fn handle_connection(mut stream: TcpStream, ctx: &ServerCtx) -> io::Result<()> {
    // Sockets accepted from a non-blocking listener inherit non-blocking mode on Windows.
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;

    let Some((head, leftover)) = read_head(&mut stream)? else {
        return Ok(());
    };
    let Some(req) = parse_request(&head) else {
        return respond_text(&mut stream, "400 Bad Request", "Bad request");
    };
    // Every route lives under the secret token; anything else looks like nothing is here.
    let Some(rest) = req
        .path
        .strip_prefix('/')
        .and_then(|p| p.strip_prefix(ctx.token.as_str()))
    else {
        return not_found(&mut stream);
    };

    match (req.method.as_str(), rest) {
        ("GET", "" | "/") => serve_page(&mut stream, ctx),
        ("GET", r) if r.starts_with("/f/") => match r[3..].parse::<u64>() {
            Ok(id) => serve_file(&mut stream, ctx, id),
            Err(_) => not_found(&mut stream),
        },
        ("POST", "/up") => receive_upload(&mut stream, ctx, &req, leftover),
        _ => not_found(&mut stream),
    }
}

fn respond(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8]) -> io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

fn respond_text(stream: &mut TcpStream, status: &str, body: &str) -> io::Result<()> {
    respond(stream, status, "text/plain; charset=utf-8", body.as_bytes())
}

fn not_found(stream: &mut TcpStream) -> io::Result<()> {
    respond_text(stream, "404 Not Found", "Not found")
}

fn serve_page(stream: &mut TcpStream, ctx: &ServerCtx) -> io::Result<()> {
    let page = {
        let g = lock(&ctx.inner);
        let Some(s) = g.session_for(&ctx.token) else {
            drop(g);
            return not_found(stream);
        };
        let remaining = s.expires_at.saturating_duration_since(Instant::now()).as_secs();
        page_html(&ctx.token, &g.files, remaining, s.opts.allow_upload)
    };
    respond(stream, "200 OK", "text/html; charset=utf-8", page.as_bytes())
}

fn serve_file(stream: &mut TcpStream, ctx: &ServerCtx, id: u64) -> io::Result<()> {
    let file = lock(&ctx.inner).files.iter().find(|f| f.id == id).cloned();
    let Some(file) = file else {
        return not_found(stream);
    };
    let Ok(mut src) = File::open(&file.path) else {
        return respond_text(stream, "404 Not Found", "This file is no longer available on the PC");
    };
    let len = src.metadata()?.len();
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {len}\r\nContent-Disposition: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
        content_disposition(&file.name)
    );
    stream.write_all(head.as_bytes())?;

    let mut buf = vec![0u8; CHUNK];
    let mut sent = 0u64;
    while sent < len {
        ctx.check_cancelled()?;
        let n = src.read(&mut buf)?;
        if n == 0 {
            break;
        }
        let n = n.min((len - sent) as usize);
        stream.write_all(&buf[..n])?;
        sent += n as u64;
    }
    stream.flush()?;
    if sent < len {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "file shrank while sending"));
    }

    let mut g = lock(&ctx.inner);
    if let Some(f) = g.files.iter_mut().find(|f| f.id == id) {
        f.downloads += 1;
    }
    g.push_event(format!("Phone downloaded \"{}\"", file.name));
    let stop_now = g.session_for(&ctx.token).is_some_and(|s| s.opts.stop_when_done)
        && !g.files.is_empty()
        && g.files.iter().all(|f| f.downloads > 0);
    if stop_now && ctx.accepting.swap(false, Ordering::AcqRel) {
        g.push_event("All files downloaded. Quick Send stopped".into());
    }
    Ok(())
}

fn receive_upload(
    stream: &mut TcpStream,
    ctx: &ServerCtx,
    req: &Request,
    leftover: Vec<u8>,
) -> io::Result<()> {
    let allowed = lock(&ctx.inner)
        .session_for(&ctx.token)
        .is_some_and(|s| s.opts.allow_upload);
    if !allowed {
        return respond_text(stream, "403 Forbidden", "Sending files to this PC is turned off");
    }
    let Some(len) = req.content_length else {
        return respond_text(stream, "411 Length Required", "Missing Content-Length");
    };
    if len > MAX_UPLOAD_BYTES {
        return respond_text(stream, "413 Payload Too Large", "File is too large (4 GB max)");
    }
    let name = sanitize_file_name(&query_param(&req.query, "name").unwrap_or_default());

    fs::create_dir_all(&ctx.inbox_dir)?;
    let suffix = random_hex(6).map_err(io::Error::other)?;
    let tmp = ctx.inbox_dir.join(format!(".quick-send-{suffix}.part"));
    if let Err(e) = write_body(stream, ctx, &tmp, len, &leftover) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }

    // Pick the final name while holding the lock so parallel uploads never collide.
    let saved = {
        let mut g = lock(&ctx.inner);
        let dest = unique_path(&ctx.inbox_dir, &name);
        match fs::rename(&tmp, &dest) {
            Ok(()) => {
                let final_name = dest
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| name.clone());
                g.received.push(ReceivedFile {
                    name: final_name.clone(),
                    path: dest,
                    size_bytes: len,
                });
                g.push_event(format!("Received \"{final_name}\" from phone"));
                true
            }
            Err(_) => {
                let _ = fs::remove_file(&tmp);
                false
            }
        }
    };
    if saved {
        respond_text(stream, "200 OK", "OK")
    } else {
        respond_text(stream, "500 Internal Server Error", "Could not save the file on the PC")
    }
}

fn write_body(
    stream: &mut TcpStream,
    ctx: &ServerCtx,
    dest: &Path,
    len: u64,
    leftover: &[u8],
) -> io::Result<()> {
    let mut out = File::create(dest)?;
    let first = leftover.len().min(len as usize);
    out.write_all(&leftover[..first])?;
    let mut written = first as u64;
    let mut buf = vec![0u8; CHUNK];
    while written < len {
        ctx.check_cancelled()?;
        let want = ((len - written) as usize).min(CHUNK);
        let n = stream.read(&mut buf[..want])?;
        if n == 0 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "upload interrupted"));
        }
        out.write_all(&buf[..n])?;
        written += n as u64;
    }
    out.flush()
}

// ---- Helpers ----------------------------------------------------------------------

fn random_hex(bytes: usize) -> Result<String, String> {
    let mut buf = vec![0u8; bytes];
    getrandom::getrandom(&mut buf).map_err(|e| format!("no secure random source: {e}"))?;
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}

fn query_param(query: &str, key: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=')?;
        (k == key).then(|| percent_decode(v))
    })
}

fn percent_decode(s: &str) -> String {
    fn hex(b: u8) -> Option<u8> {
        (b as char).to_digit(16).map(|d| d as u8)
    }
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push(hi << 4 | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `attachment` header with an ASCII fallback plus the exact UTF-8 name (RFC 6266 / 5987).
fn content_disposition(name: &str) -> String {
    let fallback: String = name
        .chars()
        .map(|c| {
            if c.is_ascii() && !c.is_ascii_control() && c != '"' && c != '\\' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!(
        "attachment; filename=\"{fallback}\"; filename*=UTF-8''{}",
        percent_encode(name)
    )
}

fn html_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// Makes a phone-supplied name safe to create inside the inbox folder on Windows.
fn sanitize_file_name(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("");
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let mut name = cleaned.trim().trim_end_matches(['.', ' ']).to_string();
    if name.is_empty() {
        return "upload.bin".to_string();
    }
    let stem = name.split('.').next().unwrap_or("").trim().to_ascii_uppercase();
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7",
        "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if RESERVED.contains(&stem.as_str()) {
        name.insert(0, '_');
    }
    if name.chars().count() > 180 {
        let (stem, ext) = split_ext(&name);
        let keep = 180usize.saturating_sub(ext.chars().count());
        name = stem.chars().take(keep).collect::<String>() + ext;
    }
    name
}

/// Splits "photo.tar.gz" into ("photo.tar", ".gz"); names without a dot have no extension.
fn split_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    }
}

fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = split_ext(name);
    for n in 1..1000 {
        let candidate = dir.join(format!("{stem} ({n}){ext}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!("{stem} ({}){ext}", chrono::Local::now().format("%Y%m%d-%H%M%S")))
}

fn page_html(token: &str, files: &[OutgoingFile], remaining_secs: u64, allow_upload: bool) -> String {
    let mut html = String::from(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>Quick Send</title><style>\
:root{color-scheme:dark}\
body{margin:0;font-family:-apple-system,system-ui,'Segoe UI',Roboto,sans-serif;background:#16181d;color:#f4f5f7}\
main{max-width:560px;margin:0 auto;padding:22px 16px 48px}\
h1{font-size:21px;margin:0 0 4px}h2{font-size:15px;margin:24px 0 8px;color:#d4d4d8}\
.muted{color:#9ca3af;font-size:13px}\
.card{background:#21242b;border:1px solid #30333c;border-radius:12px;padding:12px 14px;margin:8px 0}\
.row{display:flex;align-items:center;gap:12px}\
.name{flex:1;min-width:0;word-break:break-all;font-size:15px}\
.size{color:#9ca3af;font-size:12px;margin-top:2px}\
.btn{background:#60a5fa;color:#09090b;border:0;border-radius:10px;padding:10px 16px;font-weight:600;font-size:14px;text-decoration:none;display:inline-block;cursor:pointer}\
progress{width:100%;height:8px;margin-top:8px}\
</style></head><body><main><h1>Quick Send</h1>\
<div class=\"muted\">This link expires in <span id=\"t\">--:--</span></div>",
    );

    html.push_str("<h2>Files from the PC</h2>");
    if files.is_empty() {
        html.push_str("<div class=\"card muted\">No files are being shared.</div>");
    }
    for f in files {
        html.push_str(&format!(
            "<div class=\"card row\"><div class=\"name\">{}<div class=\"size\">{}</div></div>\
<a class=\"btn\" href=\"/{token}/f/{}\" download>Download</a></div>",
            html_escape(&f.name),
            format_bytes(f.size_bytes),
            f.id
        ));
    }

    if allow_upload {
        html.push_str(
            "<h2>Send files to the PC</h2><div class=\"card\">\
<input type=\"file\" id=\"pick\" multiple style=\"display:none\">\
<label for=\"pick\" class=\"btn\">Choose files</label><div id=\"list\"></div></div>",
        );
    }

    html.push_str(&format!(
        "</main><script>\
var left={remaining_secs},t=document.getElementById('t');\
function tick(){{if(left<=0){{t.textContent='0:00 (expired)';return;}}\
var m=Math.floor(left/60),s=left%60;t.textContent=m+':'+(s<10?'0':'')+s;left--;setTimeout(tick,1000);}}tick();"
    ));
    if allow_upload {
        html.push_str(&format!(
            "var pick=document.getElementById('pick'),list=document.getElementById('list');\
pick.onchange=function(){{var q=Array.prototype.slice.call(pick.files);pick.value='';next(q);}};\
function next(q){{if(!q.length)return;var f=q.shift();\
var row=document.createElement('div');row.style.marginTop='12px';\
var n=document.createElement('div');n.className='name';n.textContent=f.name;\
var bar=document.createElement('progress');bar.max=100;bar.value=0;\
var st=document.createElement('div');st.className='size';st.textContent='Sending...';\
row.appendChild(n);row.appendChild(bar);row.appendChild(st);list.appendChild(row);\
var x=new XMLHttpRequest();x.open('POST','/{token}/up?name='+encodeURIComponent(f.name));\
x.upload.onprogress=function(e){{if(e.lengthComputable)bar.value=Math.round(e.loaded*100/e.total);}};\
x.onload=function(){{if(x.status==200){{bar.value=100;st.textContent='Sent';}}else{{st.textContent='Failed: '+x.responseText;}}next(q);}};\
x.onerror=function(){{st.textContent='Failed: connection lost';next(q);}};\
x.send(f);}}"
        ));
    }
    html.push_str("</script></body></html>");
    html
}

#[cfg(test)]
mod tests {
    use super::*;

    fn http(addr: &str, raw: &[u8]) -> (String, Vec<u8>) {
        let mut s = TcpStream::connect(addr).expect("connect");
        s.write_all(raw).unwrap();
        let mut resp = Vec::new();
        let _ = s.read_to_end(&mut resp);
        let split = resp
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .expect("response head");
        let status = String::from_utf8_lossy(&resp[..split])
            .lines()
            .next()
            .unwrap_or("")
            .to_string();
        (status, resp[split + 4..].to_vec())
    }

    fn get(addr: &str, path: &str) -> (String, Vec<u8>) {
        http(addr, format!("GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes())
    }

    /// Splits "http://127.0.0.1:1234/abcd/" into ("127.0.0.1:1234", "abcd").
    fn split_url(url: &str) -> (String, String) {
        let rest = url.strip_prefix("http://").unwrap();
        let (addr, path) = rest.split_once('/').unwrap();
        (addr.to_string(), path.trim_end_matches('/').to_string())
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("quick-send-{tag}-{}", random_hex(4).unwrap()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn opts(stop_when_done: bool, allow_upload: bool) -> ShareOptions {
        ShareOptions {
            expiry: Duration::from_secs(60),
            stop_when_done,
            allow_upload,
        }
    }

    #[test]
    fn sanitizes_untrusted_file_names() {
        assert_eq!(sanitize_file_name("../../evil.exe"), "evil.exe");
        assert_eq!(sanitize_file_name("C:\\Windows\\win.ini"), "win.ini");
        assert_eq!(sanitize_file_name("a<b>:c?.txt"), "a_b__c_.txt");
        assert_eq!(sanitize_file_name("CON.txt"), "_CON.txt");
        assert_eq!(sanitize_file_name("notes. . "), "notes");
        assert_eq!(sanitize_file_name(""), "upload.bin");
        assert_eq!(sanitize_file_name(".."), "upload.bin");
        assert_eq!(sanitize_file_name("写真 ภาพ.jpg"), "写真 ภาพ.jpg");
    }

    #[test]
    fn percent_round_trip_and_headers() {
        assert_eq!(percent_decode("%E5%86%99%E7%9C%9F%20a%2Bb.jpg"), "写真 a+b.jpg");
        assert_eq!(percent_decode("bad%zz%4"), "bad%zz%4");
        assert_eq!(percent_decode(&percent_encode("写真 a.jpg")), "写真 a.jpg");
        assert_eq!(
            content_disposition("写真\".jpg"),
            "attachment; filename=\"___.jpg\"; filename*=UTF-8''%E5%86%99%E7%9C%9F%22.jpg"
        );
        assert_eq!(html_escape("<a href='x'>&"), "&lt;a href=&#39;x&#39;&gt;&amp;");
    }

    #[test]
    fn serves_downloads_and_uploads_behind_token() {
        let work = temp_dir("e2e");
        let inbox = work.join("inbox");
        let src = work.join("hello & 'world'.txt");
        let payload: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        fs::write(&src, &payload).unwrap();

        let svc = QuickSendService::with_inbox(inbox.clone());
        svc.add_path(&src);
        let id = svc.files()[0].id;
        let url = svc.start(Ipv4Addr::LOCALHOST, opts(false, true)).unwrap();
        let (addr, token) = split_url(&url);
        assert_eq!(token.len(), 32);
        assert!(svc.is_sharing());

        // Wrong or missing token reveals nothing.
        assert!(get(&addr, "/").0.contains("404"));
        assert!(get(&addr, "/0123456789abcdef0123456789abcdef/").0.contains("404"));
        assert!(get(&addr, &format!("/{token}x/")).0.contains("404"));

        // Page lists the file with its name escaped.
        let (status, body) = get(&addr, &format!("/{token}/"));
        assert!(status.contains("200"), "{status}");
        let body = String::from_utf8_lossy(&body);
        assert!(body.contains("hello &amp; &#39;world&#39;.txt"));
        assert!(body.contains("Send files to the PC"));

        // Download returns the exact bytes and is counted.
        let (status, body) = get(&addr, &format!("/{token}/f/{id}"));
        assert!(status.contains("200"), "{status}");
        assert_eq!(body, payload);
        assert!(get(&addr, &format!("/{token}/f/999")).0.contains("404"));

        // Upload with a hostile name lands safely inside the inbox; a second one gets " (1)".
        for _ in 0..2 {
            let data = b"phone bytes";
            let mut raw = format!(
                "POST /{token}/up?name=..%2F..%2F%E5%86%99%E7%9C%9F.jpg HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n",
                data.len()
            )
            .into_bytes();
            raw.extend_from_slice(data);
            let (status, _) = http(&addr, &raw);
            assert!(status.contains("200"), "{status}");
        }
        assert_eq!(fs::read(inbox.join("写真.jpg")).unwrap(), b"phone bytes");
        assert!(inbox.join("写真 (1).jpg").exists());
        let received = svc.received();
        assert_eq!(received.len(), 2);
        assert_eq!(received[1].name, "写真 (1).jpg");

        // Give the handler thread a moment to record the download, then check events.
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(svc.files()[0].downloads, 1);
        let events = svc.take_events();
        assert!(events.iter().any(|e| e.contains("downloaded")), "{events:?}");

        svc.stop();
        assert!(!svc.is_sharing());
        assert!(svc.session_info().is_none());
        std::thread::sleep(ACCEPT_POLL * 3);
        assert!(TcpStream::connect(&addr).is_err(), "port should be closed after stop");

        let _ = fs::remove_dir_all(&work);
    }

    #[test]
    fn upload_refused_when_disabled_and_stops_when_done() {
        let work = temp_dir("stop");
        let src = work.join("a.bin");
        fs::write(&src, b"abc").unwrap();

        let svc = QuickSendService::with_inbox(work.join("inbox"));
        svc.add_path(&src);
        let id = svc.files()[0].id;
        let url = svc.start(Ipv4Addr::LOCALHOST, opts(true, false)).unwrap();
        let (addr, token) = split_url(&url);

        let raw = format!("POST /{token}/up?name=x.txt HTTP/1.1\r\nContent-Length: 1\r\n\r\nx");
        assert!(http(&addr, raw.as_bytes()).0.contains("403"));
        assert!(!work.join("inbox").join("x.txt").exists());

        let (status, body) = get(&addr, &format!("/{token}/f/{id}"));
        assert!(status.contains("200"));
        assert_eq!(body, b"abc");
        std::thread::sleep(Duration::from_millis(100));
        assert!(!svc.is_sharing(), "should auto-stop after every file was downloaded");
        assert!(svc.session_info().is_none());

        let _ = fs::remove_dir_all(&work);
    }

    #[test]
    fn link_expires() {
        let svc = QuickSendService::with_inbox(temp_dir("expire"));
        let url = svc
            .start(
                Ipv4Addr::LOCALHOST,
                ShareOptions {
                    expiry: Duration::from_millis(150),
                    stop_when_done: false,
                    allow_upload: true,
                },
            )
            .unwrap();
        let (addr, token) = split_url(&url);
        assert!(get(&addr, &format!("/{token}/")).0.contains("200"));
        std::thread::sleep(Duration::from_millis(500));
        assert!(!svc.is_sharing());
        assert!(svc.take_events().iter().any(|e| e.contains("expired")));
        let _ = fs::remove_dir_all(svc.inbox_dir());
    }
}
