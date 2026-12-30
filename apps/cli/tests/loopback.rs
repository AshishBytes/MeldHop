use std::{
    fs,
    process::{Child, Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use meldhop_transfer::sha256_file_hex;

const BIN: &str = env!("CARGO_BIN_EXE_meldhop");

// Reap both processes even when a test assertion or deadline fails.
struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        if self.0.try_wait().ok().flatten().is_none() {
            let _ = self.0.kill();
        }
        let _ = self.0.wait();
    }
}

impl Process {
    fn wait(&mut self, deadline: Instant) -> Result<ExitStatus> {
        loop {
            if let Some(status) = self.0.try_wait()? {
                return Ok(status);
            }
            ensure!(Instant::now() < deadline, "loopback process timed out");
            thread::sleep(Duration::from_millis(20));
        }
    }
}

#[test]
fn two_instances_publish_identical_bytes_and_confirm_receipt() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let src = dir.path().join("source.bin");
    let dst = dir.path().join("received.bin");
    let ticket = dir.path().join("private.invite");
    let payload: Vec<_> = (0..1_048_593).map(|i| (i % 251) as u8).collect();
    fs::write(&src, &payload)?;
    let digest = sha256_file_hex(&src)?;
    let deadline = Instant::now() + Duration::from_secs(40);
    let mut receiver = Process(
        Command::new(BIN)
            .args(["receive", "127.0.0.1:0"])
            .arg(&dst)
            .arg(&ticket)
            .stdout(Stdio::null())
            .spawn()
            .context("start receiver")?,
    );
    while !ticket.try_exists()? {
        ensure!(
            receiver.0.try_wait()?.is_none(),
            "receiver exited before ticket"
        );
        ensure!(Instant::now() < deadline, "ticket timeout");
        thread::sleep(Duration::from_millis(20));
    }
    let mut sender = Process(
        Command::new(BIN)
            .arg("send")
            .arg(&ticket)
            .arg(&src)
            .stdout(Stdio::null())
            .spawn()
            .context("start sender")?,
    );
    ensure!(
        sender.wait(deadline)?.success(),
        "sender did not get receipt"
    );
    ensure!(receiver.wait(deadline)?.success(), "receiver failed");
    assert_eq!(sha256_file_hex(&dst)?, digest);
    assert_eq!(fs::read(dst)?, payload);
    assert!(!ticket.try_exists()?);
    Ok(())
}
