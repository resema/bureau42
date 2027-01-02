//! Interactive runs (ADR-0009): the CLI writes its session transcript under the mounted HOME;
//! the runner tails it instead of stdout.

use b42_agent::{AgentCli, SessionRef};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// The most one poll reads, and the longest line taken.
const MAX_BYTES: u64 = 16 * 1024 * 1024;

/// Reads the complete new lines of the session transcript on each poll. The adapter says where
/// the file is (`AgentCli::transcript`) once it exists.
pub struct SessionTail<'a> {
    agent: &'a dyn AgentCli,
    home_dir: PathBuf,
    session: Option<SessionRef>,
    path: Option<PathBuf>,
    offset: u64,
    partial: String,
}

impl<'a> SessionTail<'a> {
    /// `session` is `None` when no id was chosen: the adapter then finds the only session of
    /// the run's own home.
    pub fn new(agent: &'a dyn AgentCli, home_dir: &Path, session: Option<SessionRef>) -> Self {
        SessionTail {
            agent,
            home_dir: home_dir.to_owned(),
            session,
            path: None,
            offset: 0,
            partial: String::new(),
        }
    }

    pub fn poll(&mut self) -> std::io::Result<Vec<String>> {
        if self.path.is_none() {
            self.path = self.agent.transcript(&self.home_dir, self.session.as_ref());
        }
        let Some(path) = &self.path else {
            return Ok(vec![]);
        };
        // The agent writes the home (SYS-61): the path the adapter found is opened from there,
        // following no symlink.
        let rel = path
            .strip_prefix(&self.home_dir)
            .map_err(|_| std::io::Error::other("the session file is not in the run's home"))?;
        let mut f = b42_confined::open(&self.home_dir, rel)?;
        f.seek(SeekFrom::Start(self.offset))?;
        let mut buf = Vec::new();
        f.take(MAX_BYTES).read_to_end(&mut buf)?;
        self.offset += buf.len() as u64;
        self.partial.push_str(&String::from_utf8_lossy(&buf));
        let mut out = Vec::new();
        while let Some(i) = self.partial.find('\n') {
            let line: String = self.partial.drain(..=i).collect();
            let line = line.trim_end();
            if !line.is_empty() {
                out.push(line.to_owned());
            }
        }
        if self.partial.len() as u64 > MAX_BYTES {
            return Err(std::io::Error::other(
                "a line of the session file is too long",
            ));
        }
        Ok(out)
    }
}
