//! A local-process executor whose steps outlive the scheduler. An attempt is a directory named by its key:
//! creating it is the de-duplication, the step writes its own pid and, at the end, its exit code.

use crate::model::{Key, Kind, Outcome};
use crate::scheduler::{Executor, Poll};
use crate::store::Fenced;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

pub struct LocalExecutor {
    pub dir: PathBuf,
    /// Where steps apply their effects.
    pub world: PathBuf,
    /// Steps planted to fail.
    pub failing: Vec<String>,
}

impl LocalExecutor {
    fn attempt(&self, key: &Key) -> PathBuf {
        self.dir.join(key.text())
    }
}

fn millis(key: &Key) -> u64 {
    let h = key.text().bytes().fold(7u64, |h, b| h.wrapping_mul(31).wrapping_add(b as u64));
    100 + h % 600
}

impl Executor for LocalExecutor {
    fn start(&mut self, key: &Key, kind: Kind, _epoch: u64) -> Result<(), Fenced> {
        let a = self.attempt(key);
        if std::fs::create_dir(&a).is_err() {
            return Ok(()); // already started (or being started) by this or an earlier scheduler
        }
        let step = &key.step;
        let w = self.world.display();
        let effect = if self.failing.contains(step) {
            "exit 1".to_string()
        } else {
            match kind {
                Kind::Idempotent => format!("echo {run} > {w}/{step}.tmp.$$ && mv {w}/{step}.tmp.$$ {w}/{step}", run = key.run),
                Kind::NotIdempotent => format!("echo {k} >> {w}/{step}.log", k = key.text()),
            }
        };
        let d = a.display();
        let script = format!(
            "echo $$ > {d}/pid.tmp && mv {d}/pid.tmp {d}/pid; sleep {s}; ({effect}); c=$?; sleep {s}; echo $c > {d}/exit.tmp && mv {d}/exit.tmp {d}/exit",
            // Half the work after the effect: a kill then leaves an effect with no outcome, as a load that wrote and
            // was killed while it recorded what it did.
            s = millis(key) as f64 / 2000.0
        );
        // `setsid -f`: the step leaves the scheduler's session and is reaped by init, so it survives a kill of the scheduler.
        Command::new("setsid").arg("-f").arg("sh").arg("-c").arg(script).status().map_err(|_| Fenced)?;
        Ok(())
    }

    fn poll(&mut self, key: &Key) -> Poll {
        let a = self.attempt(key);
        if !a.exists() {
            return Poll::Unknown;
        }
        if let Ok(code) = std::fs::read_to_string(a.join("exit")) {
            return Poll::Done(if code.trim() == "0" { Outcome::Succeeded } else { Outcome::Failed(format!("exit {}", code.trim())) });
        }
        match std::fs::read_to_string(a.join("pid")) {
            Ok(pid) if alive(pid.trim()) => Poll::Running,
            Ok(_) => {
                // Dead without an exit code; it may have written it just before we looked.
                if a.join("exit").exists() { self.poll(key) } else { Poll::Lost }
            }
            // The directory exists and the step has not written its pid: starting, or the start was lost.
            Err(_) if age(&a) > Duration::from_secs(3) => Poll::Lost,
            Err(_) => Poll::Running,
        }
    }
}

fn alive(pid: &str) -> bool {
    // A zombie still has /proc/<pid>; its state is Z.
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(stat) => stat.rsplit(')').next().map(|r| !r.trim_start().starts_with('Z')).unwrap_or(false),
        Err(_) => false,
    }
}

fn age(p: &Path) -> Duration {
    p.metadata().and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok()).unwrap_or_default()
}
