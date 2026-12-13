#![forbid(unsafe_code)]

mod bot;
mod scenario;

use std::{
    env, fs,
    net::SocketAddr,
    path::PathBuf,
    process::ExitCode,
    time::{Duration, Instant},
};

use overtick_engine::{SectorConfig, SimRunner, generate_sector_world};
use overtick_runtime_wasm::{SandboxConfig, WasmEngine};
use overtick_sdk::NativeBotAdapter;
use overtick_server::{ServerConfig, ServerState, WorldStore};
use overtick_types::{StructureData, UserId};

use crate::{bot::MultiRoomBot, scenario::build_colony_world};

struct SimArgs {
    ticks: u32,
    rooms: usize,
    wasm_path: Option<PathBuf>,
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("sim") => run_sim_command(&args[1..]),
        Some("bench") => run_bench_command(&args[1..]),
        Some("serve") => run_serve_command(&args[1..]),
        Some("--help" | "-h") | None => {
            print_usage();
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("unknown subcommand `{other}`");
            print_usage();
            ExitCode::FAILURE
        }
    }
}

fn print_usage() {
    println!(
        "overtick — deterministic Rust Screeps simulator & server\n\n\
         USAGE:\n\
         \tovertick sim   [--ticks N] [--rooms N] [--wasm PATH]\n\
         \tovertick bench [--ticks N] [--rooms N]\n\
         \tovertick serve [--bind ADDR] [--db PATH] [--tick-ms MS] [--rooms N] [--sector] [--sectors WxH] [--director] [--terminal-nodes] [--season12]"
    );
}

fn parse_sim_args(
    raw: &[String],
    default_ticks: u32,
    default_rooms: usize,
) -> Result<SimArgs, String> {
    let mut cfg = SimArgs { ticks: default_ticks, rooms: default_rooms, wasm_path: None };
    let mut i = 0;
    while i < raw.len() {
        let flag = raw[i].as_str();
        let val = raw.get(i + 1).ok_or_else(|| format!("missing value for `{flag}`"))?;
        match flag {
            "--ticks" => {
                cfg.ticks = val.parse().map_err(|_| format!("invalid --ticks `{val}`"))?;
            }
            "--rooms" => {
                cfg.rooms = val.parse().map_err(|_| format!("invalid --rooms `{val}`"))?;
            }
            "--wasm" => cfg.wasm_path = Some(PathBuf::from(val)),
            _ => return Err(format!("unknown flag `{flag}`")),
        }
        i += 2;
    }
    Ok(cfg)
}

fn run_sim_command(raw: &[String]) -> ExitCode {
    let cfg = match parse_sim_args(raw, 500, 1) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };
    let user = UserId(1);
    let world = build_colony_world(cfg.rooms, user);
    let mut runner = SimRunner::new(world);

    let mode = if let Some(ref path) = cfg.wasm_path {
        match load_wasm_bot(path) {
            Ok(bot) => {
                runner.seat_bot(user, "wasm", Box::new(bot));
                "wasm"
            }
            Err(e) => {
                eprintln!("error: {e}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        runner.seat_bot(user, "native", Box::new(NativeBotAdapter::new(MultiRoomBot::default())));
        "native"
    };

    let start = Instant::now();
    runner.run_ticks(cfg.ticks);
    let elapsed = start.elapsed();
    print_summary(mode, cfg.ticks, cfg.rooms, elapsed, runner.world(), user);
    ExitCode::SUCCESS
}

fn run_bench_command(raw: &[String]) -> ExitCode {
    let cfg = match parse_sim_args(raw, 1000, 8) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };
    let user = UserId(1);
    let world = build_colony_world(cfg.rooms, user);
    let mut runner = SimRunner::new(world);
    runner.seat_bot(user, "bench", Box::new(NativeBotAdapter::new(MultiRoomBot::default())));

    let start = Instant::now();
    runner.run_ticks(cfg.ticks);
    let elapsed = start.elapsed();
    print_summary("bench-native", cfg.ticks, cfg.rooms, elapsed, runner.world(), user);
    ExitCode::SUCCESS
}

struct ServeArgs {
    bind: SocketAddr,
    db_path: Option<PathBuf>,
    tick_ms: u64,
    rooms: usize,
    sector: bool,
    sectors: Option<(u8, u8)>,
    director: bool,
    terminal_nodes: bool,
    season12: bool,
}

fn parse_serve_args(raw: &[String]) -> Result<ServeArgs, String> {
    let default_bind = SocketAddr::from(([127, 0, 0, 1], 21025));
    let mut cfg = ServeArgs {
        bind: default_bind,
        db_path: None,
        tick_ms: 200,
        rooms: 4,
        sector: false,
        sectors: None,
        director: false,
        terminal_nodes: false,
        season12: false,
    };
    let mut i = 0;
    while i < raw.len() {
        let flag = raw[i].as_str();
        match flag {
            "--sector" => {
                cfg.sector = true;
                i += 1;
                continue;
            }
            "--director" => {
                cfg.director = true;
                i += 1;
                continue;
            }
            "--terminal-nodes" => {
                cfg.terminal_nodes = true;
                i += 1;
                continue;
            }
            "--season12" => {
                cfg.season12 = true;
                cfg.terminal_nodes = true;
                i += 1;
                continue;
            }
            _ => {}
        }
        let val = raw.get(i + 1).ok_or_else(|| format!("missing value for `{flag}`"))?;
        match flag {
            "--bind" => cfg.bind = val.parse().map_err(|_| format!("invalid --bind `{val}`"))?,
            "--db" => cfg.db_path = Some(PathBuf::from(val)),
            "--tick-ms" => {
                cfg.tick_ms = val.parse().map_err(|_| format!("invalid --tick-ms `{val}`"))?;
            }
            "--rooms" => {
                cfg.rooms = val.parse().map_err(|_| format!("invalid --rooms `{val}`"))?;
            }
            "--sectors" => {
                let (w, h) = val
                    .split_once('x')
                    .ok_or_else(|| format!("invalid --sectors `{val}`, expected WxH"))?;
                let sx: u8 = w.parse().map_err(|_| format!("invalid --sectors width `{w}`"))?;
                let sy: u8 = h.parse().map_err(|_| format!("invalid --sectors height `{h}`"))?;
                cfg.sectors = Some((sx, sy));
                cfg.sector = true;
            }
            _ => return Err(format!("unknown flag `{flag}`")),
        }
        i += 2;
    }
    Ok(cfg)
}

fn run_serve_command(raw: &[String]) -> ExitCode {
    let cfg = match parse_serve_args(raw) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };
    let store = match cfg.db_path {
        Some(ref p) => match WorldStore::open(p) {
            Ok(s) => Some(s),
            Err(e) => {
                eprintln!("error: {e}");
                return ExitCode::FAILURE;
            }
        },
        None => None,
    };
    let world = if cfg.sector {
        let mut sc = match cfg.sectors {
            Some((sx, sy)) => SectorConfig::multi_sector(sx, sy, SectorConfig::default().seed),
            None => SectorConfig::default(),
        };
        sc.enable_terminal_nodes = cfg.terminal_nodes;
        sc.enable_highway_lairs = cfg.season12;
        sc.enable_portals = !cfg.season12;
        generate_sector_world(sc)
    } else {
        let mut w = build_colony_world(cfg.rooms, UserId(1));
        if cfg.terminal_nodes {
            w.enable_terminal_nodes();
        }
        w
    };
    let room_count = world.rooms.len();
    let server_cfg = ServerConfig {
        enable_director: cfg.director,
        enable_season12: cfg.season12,
        ..ServerConfig::default()
    };
    let state = match ServerState::new(world, store, server_cfg) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };
    println!(
        "overtick server listening on http://{} (tick={}ms, rooms={}, director={}, terminal_nodes={}, season12={})",
        cfg.bind, cfg.tick_ms, room_count, cfg.director, cfg.terminal_nodes, cfg.season12
    );
    let rt = match tokio::runtime::Runtime::new() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("error: failed to start tokio runtime: {e}");
            return ExitCode::FAILURE;
        }
    };
    match rt.block_on(overtick_server::serve(
        state,
        cfg.bind,
        Duration::from_millis(cfg.tick_ms.max(1)),
    )) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn load_wasm_bot(path: &PathBuf) -> Result<overtick_runtime_wasm::WasmBotInstance, String> {
    let bytes = fs::read(path).map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    let engine = WasmEngine::new().map_err(|e| e.to_string())?;
    let module = engine.compile(&bytes).map_err(|e| e.to_string())?;
    module.instantiate(SandboxConfig::default()).map_err(|e| e.to_string())
}

fn print_summary(
    mode: &str,
    ticks: u32,
    rooms: usize,
    elapsed: std::time::Duration,
    world: &overtick_engine::World,
    user: UserId,
) {
    let secs = elapsed.as_secs_f64().max(1e-9);
    let tps = f64::from(ticks) / secs;
    let us_per_tick = (secs * 1_000_000.0) / f64::from(ticks.max(1));
    let creeps: usize = world.rooms.values().map(|r| r.creeps.len()).sum();
    let max_rcl = world
        .rooms
        .values()
        .filter_map(|r| r.controller())
        .filter_map(|c| match c.data {
            StructureData::Controller { level, .. } => Some(level),
            _ => None,
        })
        .max()
        .unwrap_or(0);
    let gcl = world.users.get(&user).map_or(0, |u| u.gcl);

    println!(
        "mode={mode} rooms={rooms} ticks={ticks} elapsed={:.2}ms ({us_per_tick:.1} us/tick, {tps:.0} ticks/s) creeps={creeps} max_rcl={max_rcl} gcl={gcl}",
        secs * 1000.0
    );
}
