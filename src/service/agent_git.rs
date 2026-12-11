use crate::service::agent_hud::resolve_claude_binary;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone)]
pub struct GitFileChange {
    pub path: String,
    pub status: String,
    pub untracked: bool,
}

#[derive(Debug, Clone, Default)]
pub struct GitRepoSummary {
    pub is_repo: bool,
    pub branch: String,
    pub files: Vec<GitFileChange>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DiscardManifest {
    cwd: String,
    created_ms: i64,
    files: Vec<String>,
}

fn run_git(cwd: &str, args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new("git");
    cmd.args(args).current_dir(cwd);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output().map_err(|e| format!("git failed: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        Err(if !stderr.is_empty() { stderr } else { stdout })
    }
}

pub fn repo_status(cwd: &str) -> GitRepoSummary {
    if cwd.is_empty() || !Path::new(cwd).exists() {
        return GitRepoSummary::default();
    }
    let Ok(out) = run_git(cwd, &["status", "--porcelain=v1", "-b"]) else {
        return GitRepoSummary::default();
    };
    let mut branch = String::new();
    let mut files = Vec::new();
    for line in out.lines() {
        if let Some(rest) = line.strip_prefix("## ") {
            branch = rest
                .split("...")
                .next()
                .unwrap_or(rest)
                .trim()
                .to_string();
            continue;
        }
        if line.len() < 4 {
            continue;
        }
        let code = line[..2].trim().to_string();
        let raw_path = line[3..].trim();
        let path = raw_path
            .rsplit(" -> ")
            .next()
            .unwrap_or(raw_path)
            .trim_matches('"')
            .to_string();
        let untracked = code == "??";
        files.push(GitFileChange {
            path,
            status: if untracked { "U".into() } else { code },
            untracked,
        });
    }
    GitRepoSummary {
        is_repo: true,
        branch,
        files,
    }
}

pub fn file_diff(cwd: &str, rel_path: &str, untracked: bool) -> String {
    if untracked {
        let full = Path::new(cwd).join(rel_path);
        match fs::read_to_string(&full) {
            Ok(txt) => {
                let mut out = format!("+++ {rel_path} (untracked)\n");
                for line in txt.lines().take(200) {
                    out.push('+');
                    out.push_str(line);
                    out.push('\n');
                }
                out
            }
            Err(_) => format!("(binary or unreadable untracked file: {rel_path})"),
        }
    } else {
        let unstaged = run_git(cwd, &["diff", "--", rel_path]).unwrap_or_default();
        if !unstaged.trim().is_empty() {
            return unstaged;
        }
        let staged = run_git(cwd, &["diff", "--cached", "--", rel_path]).unwrap_or_default();
        if !staged.trim().is_empty() {
            staged
        } else {
            "(no textual diff)".to_string()
        }
    }
}

pub fn commit_files(
    cwd: &str,
    files: &[String],
    message: &str,
    push: bool,
) -> Result<String, String> {
    let msg = message.trim();
    if msg.is_empty() {
        return Err("Commit message is empty".into());
    }
    if files.is_empty() {
        return Err("No files selected".into());
    }
    let mut add_args = vec!["add", "--"];
    for f in files {
        add_args.push(f.as_str());
    }
    run_git(cwd, &add_args)?;
    run_git(cwd, &["commit", "-m", msg])?;
    if push {
        run_git(cwd, &["push"])?;
        Ok("Committed and pushed".into())
    } else {
        Ok("Committed changes".into())
    }
}

pub fn draft_commit_message(cwd: &str, files: &[String]) -> Result<String, String> {
    let mut diff_snippet = String::new();
    for f in files.iter().take(6) {
        let d = run_git(cwd, &["diff", "HEAD", "--", f]).unwrap_or_default();
        if !d.is_empty() {
            diff_snippet.push_str(&d.chars().take(1200).collect::<String>());
            diff_snippet.push('\n');
        }
    }
    if diff_snippet.trim().is_empty() {
        diff_snippet = format!("Changed files: {}", files.join(", "));
    }
    let prompt = format!(
        "Write a concise single-line conventional git commit message (max 72 chars, no quotes, no markdown) for these changes:\n\n{}",
        diff_snippet.chars().take(4000).collect::<String>()
    );
    let claude_bin = resolve_claude_binary();
    let mut cmd = Command::new(&claude_bin);
    cmd.args(["-p", &prompt, "--model", "haiku"])
        .current_dir(std::env::temp_dir());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output().map_err(|e| format!("claude draft failed: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let line = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("chore: update files")
        .trim_matches('`')
        .trim_matches('"')
        .to_string();
    Ok(line)
}

fn backup_root() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("aladen-hub-rust").join("discard-backups"))
}

fn prune_old_backups(root: &Path) {
    let cutoff = chrono::Utc::now().timestamp_millis() - 7 * 24 * 60 * 60 * 1000;
    if let Ok(rd) = fs::read_dir(root) {
        for entry in rd.flatten() {
            let m = entry.path().join("manifest.json");
            if let Ok(raw) = fs::read_to_string(&m) {
                if let Ok(mf) = serde_json::from_str::<DiscardManifest>(&raw) {
                    if mf.created_ms < cutoff {
                        let _ = fs::remove_dir_all(entry.path());
                    }
                }
            }
        }
    }
}

pub fn discard_files(cwd: &str, files: &[(String, bool)]) -> Result<String, String> {
    if files.is_empty() {
        return Err("No files selected".into());
    }
    if let Some(root) = backup_root() {
        prune_old_backups(&root);
        let ts = chrono::Utc::now().timestamp_millis();
        let dir = root.join(ts.to_string());
        let _ = fs::create_dir_all(&dir);
        let mut backed_up = Vec::new();
        for (rel, _) in files {
            let src = Path::new(cwd).join(rel);
            if src.is_file() {
                let dst = dir.join(rel);
                if let Some(p) = dst.parent() {
                    let _ = fs::create_dir_all(p);
                }
                if fs::copy(&src, &dst).is_ok() {
                    backed_up.push(rel.clone());
                }
            }
        }
        let manifest = DiscardManifest {
            cwd: cwd.to_string(),
            created_ms: ts,
            files: backed_up,
        };
        if let Ok(j) = serde_json::to_string_pretty(&manifest) {
            let _ = fs::write(dir.join("manifest.json"), j);
        }
    }

    let mut tracked: Vec<&str> = Vec::new();
    for (rel, untracked) in files {
        if *untracked {
            let p = Path::new(cwd).join(rel);
            let _ = fs::remove_file(p);
        } else {
            tracked.push(rel.as_str());
        }
    }
    if !tracked.is_empty() {
        let mut args = vec!["checkout", "--"];
        args.extend(tracked);
        run_git(cwd, &args)?;
    }
    Ok(format!(
        "Discarded {} file(s) (backup saved for 7 days)",
        files.len()
    ))
}

pub fn undo_last_discard(cwd: &str) -> Result<String, String> {
    let root = backup_root().ok_or_else(|| "No backup dir".to_string())?;
    let mut matching: Vec<(i64, PathBuf, DiscardManifest)> = Vec::new();
    if let Ok(rd) = fs::read_dir(&root) {
        for entry in rd.flatten() {
            let mp = entry.path().join("manifest.json");
            if let Ok(raw) = fs::read_to_string(&mp) {
                if let Ok(mf) = serde_json::from_str::<DiscardManifest>(&raw) {
                    if mf.cwd.eq_ignore_ascii_case(cwd) {
                        matching.push((mf.created_ms, entry.path(), mf));
                    }
                }
            }
        }
    }
    matching.sort_by(|a, b| b.0.cmp(&a.0));
    let (_, dir, mf) = matching
        .into_iter()
        .next()
        .ok_or_else(|| "No recent discard backup for this repo".to_string())?;

    let mut restored = 0usize;
    for rel in &mf.files {
        let src = dir.join(rel);
        let dst = Path::new(cwd).join(rel);
        if src.is_file() {
            if let Some(p) = dst.parent() {
                let _ = fs::create_dir_all(p);
            }
            if fs::copy(&src, &dst).is_ok() {
                restored += 1;
            }
        }
    }
    let _ = fs::remove_dir_all(dir);
    Ok(format!("Restored {restored} discarded file(s)"))
}
