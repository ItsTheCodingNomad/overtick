#![allow(clippy::unwrap_used, clippy::expect_used)]
//! `DriverOpts` against the option coercion of the official `@screeps/driver`.

use std::{
    io::Write,
    process::{Command, Stdio},
};

use overtick_pathfinder::{DriverOpts, goal_range};

const VALUES: [&str; 16] = [
    "-",
    "0",
    "1",
    "-5",
    "1.7",
    "2.9",
    "16",
    "64",
    "65",
    "254",
    "255",
    "2147483647",
    "2147483648",
    "4294967297",
    "1e20",
    "NaN",
];
const WEIGHTS: [&str; 7] = ["-", "0", "0.5", "1.2", "9", "12", "Infinity"];

fn num(t: &str) -> Option<f64> {
    (t != "-").then(|| t.parse().unwrap())
}

#[test]
fn driver_options_match_official_coercion() {
    let lines: Vec<String> = VALUES
        .iter()
        .enumerate()
        .flat_map(|(i, v)| {
            let w = WEIGHTS[i % WEIGHTS.len()];
            let shifted = VALUES[(i + 5) % VALUES.len()];
            [
                format!("{v} {v} true {v} {v} {v} {w} {v}"),
                format!("{shifted} {v} - {v} {shifted} {shifted} {w} {shifted}"),
            ]
        })
        .chain(["- - false - - - - -".to_owned(), "1 1 - - - Infinity -Infinity Infinity".into()])
        .collect();
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../oracle/path_opts.cjs");
    let mut child = Command::new("node")
        .arg(script)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn node");
    child.stdin.take().unwrap().write_all(lines.join("\n").as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let official = String::from_utf8(out.stdout).unwrap();
    for (input, theirs) in lines.iter().zip(official.lines()) {
        let t: Vec<&str> = input.split(' ').collect();
        let o = DriverOpts {
            plain_cost: num(t[0]),
            swamp_cost: num(t[1]),
            flee: (t[2] != "-").then(|| t[2] == "true"),
            max_ops: num(t[3]),
            max_rooms: num(t[4]),
            max_cost: num(t[5]),
            heuristic_weight: num(t[6]),
        }
        .resolve();
        let ours = format!(
            "{} {} {} {} {} {} {} {}",
            o.plain_cost,
            o.swamp_cost,
            o.flee,
            o.max_ops,
            o.max_rooms,
            o.max_cost,
            o.heuristic_weight,
            num(t[7]).map_or(0, goal_range),
        );
        assert_eq!(ours, theirs, "input: {input}");
    }
    assert_eq!(official.lines().count(), lines.len());
}
