#![cfg(unix)]

use std::{
    io::{BufRead, BufReader},
    process::{Command, Stdio},
    thread,
    time::Duration,
};

#[test]
fn serve_flushes_and_exits_cleanly_on_sigterm() {
    let db = std::env::temp_dir().join(format!("overtick-sigterm-{}.redb", std::process::id()));
    let mut child = Command::new(env!("CARGO_BIN_EXE_overtick"))
        .args(["serve", "--bind", "127.0.0.1:0", "--tick-ms", "5", "--db"])
        .arg(&db)
        .stdout(Stdio::piped())
        .spawn()
        .expect("overtick serve starts");
    let mut banner = String::new();
    BufReader::new(child.stdout.take().expect("piped stdout"))
        .read_line(&mut banner)
        .expect("a banner");
    assert!(banner.contains("listening"), "{banner}");
    thread::sleep(Duration::from_millis(300));
    let kill = Command::new("kill").args(["-TERM", &child.id().to_string()]).status();
    assert!(kill.expect("kill runs").success());
    let status = child.wait().expect("overtick serve exits");
    let _ = std::fs::remove_file(&db);
    assert_eq!(status.code(), Some(0), "{status}");
}
