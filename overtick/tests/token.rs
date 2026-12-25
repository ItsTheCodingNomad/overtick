use std::process::Command;

use overtick_engine::World;
use overtick_server::{ServerConfig, ServerState, WorldStore};
use overtick_types::UserId;

#[test]
fn token_signs_in_as_a_steam_account() {
    let db = std::env::temp_dir().join(format!("overtick-token-{}.redb", std::process::id()));
    let issue = |user: &str| {
        Command::new(env!("CARGO_BIN_EXE_overtick"))
            .args(["token", user, "--db"])
            .arg(&db)
            .output()
            .expect("overtick runs")
    };
    let serve = |world: World| {
        let store = WorldStore::open(&db).expect("the store opens");
        ServerState::new(world, Some(store), ServerConfig::default()).expect("the server starts")
    };
    let missing = issue("friend");
    assert!(!missing.status.success() && !db.exists(), "{missing:?}");

    let mut world = World::new(1);
    world.register_user(UserId(7), "friend");
    world.register_user(UserId(8), "");
    let state = serve(world);
    state.flush_snapshot().expect("a saved world");
    let running = issue("friend");
    assert!(String::from_utf8_lossy(&running.stderr).contains("stop the server"), "{running:?}");
    drop(state);

    for user in ["nobody", ""] {
        let refused = issue(user);
        assert!(!refused.status.success() && refused.stdout.is_empty(), "{user:?}: {refused:?}");
    }
    let [first, second] = ["Friend", "friend"].map(|user| {
        let issued = issue(user);
        assert!(issued.status.success(), "{issued:?}");
        String::from_utf8(issued.stdout).expect("a printable token")
    });
    assert_ne!(first, second);
    let state = serve(World::new(1));
    for token in [first, second] {
        assert_eq!(state.authenticate(token.trim_end()), Some(UserId(7)));
    }
    drop(state);
    std::fs::remove_file(&db).expect("the database is removed");
}
