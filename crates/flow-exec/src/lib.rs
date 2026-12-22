//! The local-process executor (RFC 0312 §7). An attempt is a directory named by its key: creating it is the
//! de-duplication, so a start repeated by any scheduler, before or after a crash, starts nothing twice. The step runs
//! in its own process group under a small `sh` wrapper that writes its pid first and its exit code last, so it
//! outlives the scheduler that started it.
//!
//! An attempt is **lost** only when it has no exit code and nothing of it is alive: neither the wrapper, nor any
//! process of its group, nor a process whose command line names its directory. Killing the wrapper alone therefore
//! does not make a retry run beside an orphaned command. Liveness is read from `/proc` (Linux).

use flow_core::model::{Key, Outcome, StepDef};
use flow_core::scheduler::{ExecError, Executor, Poll};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, SystemTime};

/// `$1` is the attempt directory, the rest the step's command. The pid goes first, the exit code last, each by an
/// atomic rename.
const WRAPPER: &str = r#"d=$1; shift
echo $$ > "$d/pid.tmp" && mv "$d/pid.tmp" "$d/pid"
"$@" > "$d/log" 2>&1 < /dev/null
c=$?
echo $c > "$d/exit.tmp" && mv "$d/exit.tmp" "$d/exit""#;

pub struct LocalExecutor {
    /// Where attempt directories are made.
    pub dir: PathBuf,
    /// The working directory of every step; the scheduler's when `None`.
    pub workdir: Option<PathBuf>,
    /// How long a directory may exist with no process naming it before the attempt is lost: covers a scheduler that
    /// died between making the directory and starting the process.
    pub grace: Duration,
    children: Vec<Child>,
}

impl LocalExecutor {
    pub fn new(dir: impl Into<PathBuf>) -> std::io::Result<Self> {
        let dir = dir.into();
        std::fs::create_dir_all(&dir)?;
        Ok(LocalExecutor {
            dir,
            workdir: None,
            grace: Duration::from_secs(10),
            children: Vec::new(),
        })
    }

    pub fn attempt_dir(&self, key: &Key) -> PathBuf {
        self.dir.join(key.text())
    }

    /// The attempt's output: standard output and error together.
    pub fn log_path(&self, key: &Key) -> PathBuf {
        self.attempt_dir(key).join("log")
    }

    /// Stops an attempt: SIGTERM to its process group. Its outcome is then whatever exit code it records.
    pub fn cancel(&self, key: &Key) -> Result<(), ExecError> {
        let pid = read_trim(&self.attempt_dir(key).join("pid"))
            .ok_or_else(|| ExecError("no process recorded".into()))?;
        let status = Command::new("kill")
            .arg("-TERM")
            .arg(format!("-{pid}"))
            .status()
            .map_err(|e| ExecError(e.to_string()))?;
        if status.success() {
            Ok(())
        } else {
            Err(ExecError(format!("kill exited {status}")))
        }
    }

    /// Reaps children that have exited, so a long-running scheduler leaves no zombies.
    fn reap(&mut self) {
        self.children
            .retain_mut(|c| matches!(c.try_wait(), Ok(None)));
    }
}

impl Executor for LocalExecutor {
    fn start(&mut self, key: &Key, step: &StepDef) -> Result<(), ExecError> {
        let a = self.attempt_dir(key);
        match std::fs::create_dir(&a) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Ok(()), // started already
            Err(e) => return Err(ExecError(format!("{}: {e}", a.display()))),
        }
        if step.command.is_empty() {
            // Nothing to run: an attempt that succeeds at once.
            return write_atomic(&a, "exit", "0").map_err(|e| ExecError(e.to_string()));
        }
        let mut cmd = Command::new("sh");
        cmd.arg("-c")
            .arg(WRAPPER)
            .arg("ekos-flow-step")
            .arg(&a)
            .args(&step.command);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0);
        if let Some(w) = &self.workdir {
            cmd.current_dir(w);
        }
        let child = cmd
            .spawn()
            .map_err(|e| ExecError(format!("{}: {e}", key.text())))?;
        self.children.push(child);
        Ok(())
    }

    fn poll(&mut self, key: &Key) -> Poll {
        self.reap();
        let a = self.attempt_dir(key);
        if !a.exists() {
            return Poll::Unknown;
        }
        if let Some(done) = exit_of(&a) {
            return done;
        }
        let alive = match read_trim(&a.join("pid")).and_then(|p| p.parse::<u32>().ok()) {
            Some(pid) => group_alive(pid) || named_alive(&a),
            None => named_alive(&a) || age(&a) < self.grace,
        };
        if alive {
            return Poll::Running;
        }
        // It may have written its exit code just before it went.
        exit_of(&a).unwrap_or(Poll::Lost)
    }
}

fn exit_of(a: &Path) -> Option<Poll> {
    let code = read_trim(&a.join("exit"))?;
    Some(Poll::Done(if code == "0" {
        Outcome::Succeeded
    } else {
        Outcome::Failed(format!("exit {code}"))
    }))
}

fn read_trim(p: &Path) -> Option<String> {
    std::fs::read_to_string(p)
        .ok()
        .map(|s| s.trim().to_string())
}

fn write_atomic(dir: &Path, name: &str, text: &str) -> std::io::Result<()> {
    let tmp = dir.join(format!("{name}.tmp"));
    std::fs::write(&tmp, text)?;
    std::fs::rename(tmp, dir.join(name))
}

fn age(p: &Path) -> Duration {
    p.metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .unwrap_or_default()
}

/// `/proc/<pid>/stat` after the command name: state, ppid, pgrp, …
fn stat_fields(pid: &str) -> Option<(char, u32)> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let mut rest = stat.rsplit_once(')')?.1.split_whitespace();
    let state = rest.next()?.chars().next()?;
    let _ppid = rest.next()?;
    let pgrp = rest.next()?.parse().ok()?;
    Some((state, pgrp))
}

fn processes() -> impl Iterator<Item = String> {
    std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.bytes().all(|b| b.is_ascii_digit()))
}

/// Any live (not zombie) process in the group the wrapper leads.
fn group_alive(pgid: u32) -> bool {
    processes().any(|p| matches!(stat_fields(&p), Some((s, g)) if g == pgid && s != 'Z'))
}

/// Any live process whose command line names the attempt directory: the wrapper before it wrote its pid.
fn named_alive(a: &Path) -> bool {
    let needle = a.as_os_str().as_encoded_bytes();
    processes().any(|p| {
        std::fs::read(format!("/proc/{p}/cmdline"))
            .is_ok_and(|c| c.windows(needle.len()).any(|w| w == needle))
            && !matches!(stat_fields(&p), Some(('Z', _)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use flow_core::model::Kind;

    fn step(cmd: &[&str]) -> StepDef {
        StepDef {
            id: "s".into(),
            kind: Kind::Idempotent,
            needs: vec![],
            paused: None,
            command: cmd.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn wait(ex: &mut LocalExecutor, key: &Key) -> Poll {
        for _ in 0..200 {
            match ex.poll(key) {
                Poll::Running => std::thread::sleep(Duration::from_millis(25)),
                p => return p,
            }
        }
        Poll::Running
    }

    #[test]
    fn an_attempt_runs_once_and_reports_its_exit_code() {
        let t = tempfile::tempdir().unwrap();
        let mut ex = LocalExecutor::new(t.path().join("a")).unwrap();
        let out = t.path().join("out");
        let s = step(&[
            "sh",
            "-c",
            "echo x >> \"$0\"; echo hello",
            out.to_str().unwrap(),
        ]);
        let k = Key::new("r", "s", 1);
        assert_eq!(ex.poll(&k), Poll::Unknown);
        ex.start(&k, &s).unwrap();
        ex.start(&k, &s).unwrap(); // a repeated start does nothing
        assert_eq!(wait(&mut ex, &k), Poll::Done(Outcome::Succeeded));
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "x\n");
        assert_eq!(std::fs::read_to_string(ex.log_path(&k)).unwrap(), "hello\n");
        let k2 = Key::new("r", "s", 2);
        ex.start(&k2, &step(&["sh", "-c", "exit 3"])).unwrap();
        assert_eq!(
            wait(&mut ex, &k2),
            Poll::Done(Outcome::Failed("exit 3".into()))
        );
    }

    #[test]
    fn killing_the_wrapper_alone_does_not_lose_the_attempt_while_its_command_runs() {
        let t = tempfile::tempdir().unwrap();
        let mut ex = LocalExecutor::new(t.path().join("a")).unwrap();
        let k = Key::new("r", "s", 1);
        ex.start(&k, &step(&["sleep", "1"])).unwrap();
        let pid = loop {
            if let Some(p) = read_trim(&ex.attempt_dir(&k).join("pid")) {
                break p;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        Command::new("kill")
            .arg("-KILL")
            .arg(&pid)
            .status()
            .unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(
            ex.poll(&k),
            Poll::Running,
            "the sleep still runs in the group"
        );
        assert_eq!(
            wait(&mut ex, &k),
            Poll::Lost,
            "no exit code once the group is gone"
        );
    }

    #[test]
    fn a_directory_no_process_names_is_lost_after_the_grace() {
        let t = tempfile::tempdir().unwrap();
        let mut ex = LocalExecutor::new(t.path().join("a")).unwrap();
        let k = Key::new("r", "s", 1);
        std::fs::create_dir(ex.attempt_dir(&k)).unwrap(); // a scheduler died before it started the process
        assert_eq!(ex.poll(&k), Poll::Running);
        ex.grace = Duration::ZERO;
        assert_eq!(ex.poll(&k), Poll::Lost);
    }

    #[test]
    fn a_step_without_a_command_succeeds_at_once() {
        let t = tempfile::tempdir().unwrap();
        let mut ex = LocalExecutor::new(t.path().join("a")).unwrap();
        let k = Key::new("r", "s", 1);
        ex.start(&k, &step(&[])).unwrap();
        assert_eq!(ex.poll(&k), Poll::Done(Outcome::Succeeded));
    }
}
