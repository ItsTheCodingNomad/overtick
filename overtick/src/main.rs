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
use overtick_runtime_wasm::{SandboxConfig, WasmEngine, WasmError};
use overtick_sdk::NativeBotAdapter;
use overtick_server::{ServerConfig, ServerError, ServerState, StorageError, WorldStore};
use overtick_types::{StructureData, UserId};
use thiserror::Error;

use crate::{bot::MultiRoomBot, scenario::build_colony_world};

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[derive(Debug, Error)]
enum CliError {
    #[error("missing value for `{0}`")]
    MissingValue(String),
    #[error("invalid {flag} `{value}`")]
    InvalidValue { flag: &'static str, value: String },
    #[error("invalid --sectors `{0}`, expected WxH")]
    InvalidSectors(String),
    #[error("unknown flag `{0}`")]
    UnknownFlag(String),
    #[error("failed to read {path}: {source}")]
    ReadFile {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to start compio runtime: {0}")]
    RuntimeInit(#[source] std::io::Error),
    #[error(transparent)]
    Wasm(#[from] WasmError),
    #[error(transparent)]
    Storage(#[from] StorageError),
    #[error(transparent)]
    Server(#[from] ServerError),
}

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
) -> Result<SimArgs, CliError> {
    let mut cfg = SimArgs { ticks: default_ticks, rooms: default_rooms, wasm_path: None };
    let mut i = 0;
    while i < raw.len() {
        let flag = raw[i].as_str();
        let val = raw.get(i + 1).ok_or_else(|| CliError::MissingValue(flag.to_owned()))?;
        match flag {
            "--ticks" => {
                cfg.ticks = val
                    .parse()
                    .map_err(|_| CliError::InvalidValue { flag: "--ticks", value: val.clone() })?;
            }
            "--rooms" => {
                cfg.rooms = val
                    .parse()
                    .map_err(|_| CliError::InvalidValue { flag: "--rooms", value: val.clone() })?;
            }
            "--wasm" => cfg.wasm_path = Some(PathBuf::from(val)),
            _ => return Err(CliError::UnknownFlag(flag.to_owned())),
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

fn parse_serve_args(raw: &[String]) -> Result<ServeArgs, CliError> {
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
        let val = raw.get(i + 1).ok_or_else(|| CliError::MissingValue(flag.to_owned()))?;
        match flag {
            "--bind" => {
                cfg.bind = val
                    .parse()
                    .map_err(|_| CliError::InvalidValue { flag: "--bind", value: val.clone() })?;
            }
            "--db" => cfg.db_path = Some(PathBuf::from(val)),
            "--tick-ms" => {
                cfg.tick_ms = val.parse().map_err(|_| CliError::InvalidValue {
                    flag: "--tick-ms",
                    value: val.clone(),
                })?;
            }
            "--rooms" => {
                cfg.rooms = val
                    .parse()
                    .map_err(|_| CliError::InvalidValue { flag: "--rooms", value: val.clone() })?;
            }
            "--sectors" => {
                let (w, h) =
                    val.split_once('x').ok_or_else(|| CliError::InvalidSectors(val.clone()))?;
                let sx: u8 = w.parse().map_err(|_| CliError::InvalidValue {
                    flag: "--sectors width",
                    value: w.to_owned(),
                })?;
                let sy: u8 = h.parse().map_err(|_| CliError::InvalidValue {
                    flag: "--sectors height",
                    value: h.to_owned(),
                })?;
                cfg.sectors = Some((sx, sy));
                cfg.sector = true;
            }
            _ => return Err(CliError::UnknownFlag(flag.to_owned())),
        }
        i += 2;
    }
    Ok(cfg)
}

fn run_serve_command(raw: &[String]) -> ExitCode {
    match try_run_serve(raw) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn try_run_serve(raw: &[String]) -> Result<(), CliError> {
    let cfg = parse_serve_args(raw)?;
    let store = cfg.db_path.as_ref().map(WorldStore::open).transpose()?;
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
    let state = ServerState::new(world, store, server_cfg)?;
    println!(
        "overtick server listening on http://{} (tick={}ms, rooms={}, director={}, terminal_nodes={}, season12={})",
        cfg.bind, cfg.tick_ms, room_count, cfg.director, cfg.terminal_nodes, cfg.season12
    );
    let rt = compio::runtime::Runtime::new().map_err(CliError::RuntimeInit)?;
    rt.block_on(overtick_server::serve(
        state,
        cfg.bind,
        Duration::from_millis(cfg.tick_ms.max(1)),
    ))?;
    Ok(())
}

fn load_wasm_bot(path: &PathBuf) -> Result<overtick_runtime_wasm::WasmBotInstance, CliError> {
    let bytes =
        fs::read(path).map_err(|source| CliError::ReadFile { path: path.clone(), source })?;
    let engine = WasmEngine::new()?;
    let module = engine.compile(&bytes)?;
    Ok(module.instantiate(SandboxConfig::default())?)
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
