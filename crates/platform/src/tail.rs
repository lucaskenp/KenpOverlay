//! Incremental reader ("tail") for `Client.txt`.
//!
//! Governing: SPEC-0001 REQ "Leitura incremental do Client.txt".
//! - reads only new bytes on each poll;
//! - at start, back-scans at most [`DEFAULT_BACKSCAN`] bytes to recover the current state, and
//!   marks those lines as `initial`;
//! - if the file shrinks (rotated or truncated), restarts from byte 0;
//! - keeps an unfinished last line until the game writes its newline.
//!
//! The file is opened for each poll and closed right after, so the game is never blocked from
//! writing, renaming or deleting it.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// 3 MB, as in SPEC-0001.
pub const DEFAULT_BACKSCAN: u64 = 3 * 1024 * 1024;

/// Lines read by one call, all complete (without the trailing `\r\n`).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct TailBatch {
    pub lines: Vec<String>,
    /// True for the start-up back-scan: state only, no alerts.
    pub initial: bool,
    /// The file shrank since the last poll and was re-read from the start.
    pub restarted: bool,
}

#[derive(Debug)]
pub struct LogTailer {
    path: PathBuf,
    backscan: u64,
    /// Byte offset of the next unread byte.
    pos: u64,
    /// Bytes of an unfinished last line.
    partial: Vec<u8>,
    started: bool,
}

impl LogTailer {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self::with_backscan(path, DEFAULT_BACKSCAN)
    }

    pub fn with_backscan(path: impl Into<PathBuf>, backscan: u64) -> Self {
        Self {
            path: path.into(),
            backscan,
            pos: 0,
            partial: Vec::new(),
            started: false,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// First call: back-scan (lines flagged `initial`). Next calls: only what was appended.
    ///
    /// # Errors
    /// I/O errors from opening or reading the file (e.g. it does not exist yet). The tailer stays
    /// usable: the next poll tries again from the same position.
    pub fn poll(&mut self) -> io::Result<TailBatch> {
        let mut file = File::open(&self.path)?;
        let len = file.metadata()?.len();

        let mut batch = TailBatch::default();
        if !self.started {
            self.started = true;
            batch.initial = true;
            self.pos = len.saturating_sub(self.backscan);
            self.partial.clear();
            if self.pos > 0 {
                // We landed mid-file: drop the first, probably cut, line.
                let skipped = self.skip_to_next_line(&mut file, len)?;
                self.pos += skipped;
            }
        } else if len < self.pos {
            batch.restarted = true;
            self.pos = 0;
            self.partial.clear();
        }

        if len > self.pos {
            file.seek(SeekFrom::Start(self.pos))?;
            let mut buf = Vec::with_capacity(usize::try_from(len - self.pos).unwrap_or(0));
            file.by_ref().take(len - self.pos).read_to_end(&mut buf)?;
            self.pos += buf.len() as u64;
            self.split_lines(&buf, &mut batch.lines);
        }
        Ok(batch)
    }

    /// Returns how many bytes to skip so that reading starts right after the next `\n`.
    fn skip_to_next_line(&self, file: &mut File, len: u64) -> io::Result<u64> {
        file.seek(SeekFrom::Start(self.pos))?;
        let mut chunk = [0u8; 4096];
        let mut skipped = 0u64;
        while self.pos + skipped < len {
            let n = file.read(&mut chunk)?;
            if n == 0 {
                break;
            }
            if let Some(i) = chunk[..n].iter().position(|&b| b == b'\n') {
                return Ok(skipped + i as u64 + 1);
            }
            skipped += n as u64;
        }
        Ok(skipped)
    }

    fn split_lines(&mut self, buf: &[u8], out: &mut Vec<String>) {
        let mut rest = buf;
        while let Some(i) = rest.iter().position(|&b| b == b'\n') {
            self.partial.extend_from_slice(&rest[..i]);
            let line = String::from_utf8_lossy(&self.partial);
            out.push(line.trim_end_matches('\r').to_owned());
            self.partial.clear();
            rest = &rest[i + 1..];
        }
        self.partial.extend_from_slice(rest);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A unique temp file per test, removed on drop.
    struct TempLog(PathBuf);
    impl TempLog {
        fn new(content: &str) -> Self {
            static N: AtomicU32 = AtomicU32::new(0);
            let p = std::env::temp_dir().join(format!(
                "vibe-tail-{}-{}.txt",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::write(&p, content).unwrap();
            Self(p)
        }
        fn append(&self, s: &str) {
            let mut f = std::fs::OpenOptions::new()
                .append(true)
                .open(&self.0)
                .unwrap();
            f.write_all(s.as_bytes()).unwrap();
        }
    }
    impl Drop for TempLog {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    #[test]
    fn first_poll_is_initial_then_only_new_lines() {
        let log = TempLog::new("a\r\nb\r\n");
        let mut t = LogTailer::new(&log.0);
        let b = t.poll().unwrap();
        assert!(b.initial);
        assert_eq!(b.lines, ["a", "b"]);

        assert_eq!(t.poll().unwrap(), TailBatch::default());

        log.append("c\r\n");
        let b = t.poll().unwrap();
        assert!(!b.initial);
        assert_eq!(b.lines, ["c"]);
    }

    #[test]
    fn partial_line_waits_for_newline() {
        let log = TempLog::new("");
        let mut t = LogTailer::new(&log.0);
        t.poll().unwrap();
        log.append("half");
        assert_eq!(t.poll().unwrap().lines, Vec::<String>::new());
        log.append(" line\nnext");
        assert_eq!(t.poll().unwrap().lines, ["half line"]);
        log.append("\n");
        assert_eq!(t.poll().unwrap().lines, ["next"]);
    }

    #[test]
    fn backscan_is_bounded_and_skips_cut_line() {
        // 3 lines of 10 bytes; a 15-byte backscan starts inside line 2 and must drop it.
        let log = TempLog::new("line-0001\nline-0002\nline-0003\n");
        let mut t = LogTailer::with_backscan(&log.0, 15);
        let b = t.poll().unwrap();
        assert_eq!(b.lines, ["line-0003"]);
    }

    #[test]
    fn truncated_file_restarts_from_zero() {
        let log = TempLog::new("old-1\nold-2\n");
        let mut t = LogTailer::new(&log.0);
        t.poll().unwrap();
        std::fs::write(&log.0, "new\n").unwrap();
        let b = t.poll().unwrap();
        assert!(b.restarted);
        assert_eq!(b.lines, ["new"]);
    }

    #[test]
    fn missing_file_is_an_error_and_recovers() {
        let log = TempLog::new("");
        let path = log.0.clone();
        drop(log);
        let mut t = LogTailer::new(&path);
        assert!(t.poll().is_err());
        std::fs::write(&path, "x\n").unwrap();
        let b = t.poll().unwrap();
        assert!(b.initial);
        assert_eq!(b.lines, ["x"]);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn invalid_utf8_does_not_break_reading() {
        let log = TempLog::new("");
        std::fs::write(&log.0, b"ok\n\xff\xfe bad\nok2\n").unwrap();
        let mut t = LogTailer::new(&log.0);
        let b = t.poll().unwrap();
        assert_eq!(b.lines.len(), 3);
        assert_eq!(b.lines[2], "ok2");
    }
}
