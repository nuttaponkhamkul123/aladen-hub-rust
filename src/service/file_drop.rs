use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone)]
pub struct StagedFile {
    pub name: String,
    pub path: String,
    pub size_bytes: u64,
}

pub struct FileDropService {
    files: Arc<Mutex<Vec<StagedFile>>>,
    sharing: Arc<AtomicBool>,
    share_url: Arc<Mutex<Option<String>>>,
}

pub(crate) fn local_lan_ip() -> String {
    UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| {
            s.connect("8.8.8.8:80")?;
            s.local_addr()
        })
        .map(|a| a.ip().to_string())
        .unwrap_or_else(|_| "127.0.0.1".to_string())
}

impl FileDropService {
    pub fn new() -> Self {
        Self {
            files: Arc::new(Mutex::new(Vec::new())),
            sharing: Arc::new(AtomicBool::new(false)),
            share_url: Arc::new(Mutex::new(None)),
        }
    }

    pub fn list(&self) -> Vec<StagedFile> {
        self.files.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn add_path(&self, path: &Path) {
        if !path.is_file() {
            return;
        }
        let path_str = path.to_string_lossy().to_string();
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path_str.clone());
        let size_bytes = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        if let Ok(mut g) = self.files.lock() {
            if !g.iter().any(|f| f.path == path_str) {
                g.push(StagedFile {
                    name,
                    path: path_str,
                    size_bytes,
                });
            }
        }
    }

    pub fn remove(&self, idx: usize) {
        if let Ok(mut g) = self.files.lock() {
            if idx < g.len() {
                g.remove(idx);
            }
        }
    }

    pub fn clear(&self) {
        if let Ok(mut g) = self.files.lock() {
            g.clear();
        }
    }

    pub fn is_sharing(&self) -> bool {
        self.sharing.load(Ordering::Acquire)
    }

    pub fn share_url(&self) -> Option<String> {
        self.share_url.lock().ok().and_then(|g| g.clone())
    }

    pub fn stop_share(&self) {
        self.sharing.store(false, Ordering::Release);
        if let Ok(mut g) = self.share_url.lock() {
            *g = None;
        }
    }

    pub fn start_share(&self) -> Result<String, String> {
        if self.is_sharing() {
            return Ok(self.share_url().unwrap_or_default());
        }
        let listener = TcpListener::bind("0.0.0.0:0").map_err(|e| e.to_string())?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let url = format!("http://{}:{port}/", local_lan_ip());

        if let Ok(mut g) = self.share_url.lock() {
            *g = Some(url.clone());
        }
        self.sharing.store(true, Ordering::Release);

        let sharing = Arc::clone(&self.sharing);
        let files = Arc::clone(&self.files);
        std::thread::spawn(move || {
            while sharing.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let mut buf = [0u8; 2048];
                        let n = stream.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let req_path = req
                            .lines()
                            .next()
                            .and_then(|l| l.split_whitespace().nth(1))
                            .unwrap_or("/");

                        let staged = files.lock().map(|g| g.clone()).unwrap_or_default();
                        if let Some(idx_str) = req_path.strip_prefix("/dl/") {
                            if let Ok(idx) = idx_str.parse::<usize>() {
                                if let Some(item) = staged.get(idx) {
                                    if let Ok(bytes) = fs::read(&item.path) {
                                        let hdr = format!(
                                            "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\"{}\"\r\nContent-Length: {}\r\n\r\n",
                                            item.name.replace('"', ""),
                                            bytes.len()
                                        );
                                        let _ = stream.write_all(hdr.as_bytes());
                                        let _ = stream.write_all(&bytes);
                                        continue;
                                    }
                                }
                            }
                            let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\n\r\nNot found");
                        } else {
                            let mut html = String::from(
                                "<!doctype html><html><body style='font-family:sans-serif;background:#16181d;color:#f4f5f7;padding:24px'><h2>Aladen Hub File Share</h2><ul>",
                            );
                            for (idx, f) in staged.iter().enumerate() {
                                html.push_str(&format!(
                                    "<li style='margin:8px 0'><a style='color:#60a5fa' href='/dl/{idx}'>{}</a> ({} bytes)</li>",
                                    f.name, f.size_bytes
                                ));
                            }
                            html.push_str("</ul></body></html>");
                            let hdr = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\r\n",
                                html.len()
                            );
                            let _ = stream.write_all(hdr.as_bytes());
                            let _ = stream.write_all(html.as_bytes());
                        }
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(80));
                    }
                    Err(_) => break,
                }
            }
        });

        Ok(url)
    }
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes >= 1_048_576 {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

#[allow(dead_code)]
fn _keep_pathbuf(_: PathBuf) {}
