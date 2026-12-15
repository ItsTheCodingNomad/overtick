'use strict';

const path = require('path');
process.env.DRIVER_MODULE = path.resolve(__dirname, 'real_driver.cjs');

const _ = require('lodash');
const driver = require('./real_driver.cjs');
const C = driver.constants;

const engineSrc = path.join(path.dirname(require.resolve('@screeps/engine/package.json')), 'src');
// overtick replaces each `Math.random()` roll with a fixed or seeded one (docs/DIVERGENCES.md);
// a stronghold's collapse window is the official one at the midpoint roll.
Math.random = () => 0.5;
// Terminal nodes are opt-in in overtick (docs/DIVERGENCES.md §5); world_step.cjs covers them.
driver.terminalNodes.findNodePosition = () => null;

const { open, find, roomObjects: loadRoomObjects, usersById, runRoom, runGlobal } = driver._oracle;

const gameMod = require(path.join(engineSrc, 'game/game'));
const { invokeIntent, cleanObject, actionLogs } = require('./common.cjs');

function terrainStringToUint8(terrainStr) {
  const arr = new Uint8Array(2500);
  for (let i = 0; i < 2500; i++) {
    arr[i] = terrainStr.charCodeAt(i) - 48;
  }
  return arr;
}

function buildRuntimeForUser(userId, roomName, roomObjects, roomTerrain, users, gameTime, powerCreeps) {
  const runtimeData = {
    time: gameTime,
    user: users[userId] || { _id: userId, username: `u${userId}`, gcl: 0 },
    users,
    rooms: { [roomName]: { _id: roomName, status: 'normal' } },
    roomObjects: _.cloneDeep(roomObjects),
    roomTerrain: { [roomName]: roomTerrain },
    staticTerrainData: { [roomName]: terrainStringToUint8(roomTerrain) },
    flags: [],
    accessibleRooms: JSON.stringify([roomName]),
    roomStatusData: { novice: {}, respawn: {} },
    transactions: { incoming: [], outgoing: [] },
    userPowerCreeps: _.indexBy(powerCreeps.filter((pc) => pc.user === userId), '_id'),
    userCodeTimestamp: 1,
    cpu: 100,
    cpuBucket: 10000,
    customObjectPrototypes: [],
  };

  const recorded = {};
  const intentsApi = {
    set(id, name, data) {
      recorded[id] = recorded[id] || {};
      recorded[id][name] = data;
    },
    push(name, data) {
      recorded.room = recorded.room || {};
      recorded.room[name] = recorded.room[name] || [];
      recorded.room[name].push(data);
    },
    pushByName(id, name, data) {
      recorded[id] = recorded[id] || {};
      recorded[id][name] = recorded[id][name] || [];
      recorded[id][name].push(data);
    },
    remove(id, name) {
      if (recorded[id]) {
        delete recorded[id][name];
      }
    },
    cpu: 0,
  };

  const globals = {
    RoomVisual: function () {},
    PathFinder: { search() { return { path: [], ops: 0, cost: 0, incomplete: false }; } },
  };
  const memory = { get() { return '{}'; }, set() {} };
  const silentConsole = { log() {}, warn() {}, error() {} };
  const cache = gameMod.init(
    globals,
    {},
    runtimeData,
    intentsApi,
    memory,
    silentConsole,
    [],
    1000,
    () => 0,
    undefined,
    (fn) => fn,
    () => ({}),
    () => {},
  );
  return { Game: cache.globals.Game, recorded, globals: cache.globals };
}

// Mirrors the late references of `overtick-engine/tests/oracle/mod.rs`: the newest object of a
// kind on a tile, for what the run created.
const LATE_KINDS = {
  1: (o) => o.type === 'creep',
  2: (o) => o.type === 'tombstone',
  3: (o) => o.type === 'ruin',
  4: (o) => o.type === 'energy',
  5: (o) => !!C.CONSTRUCTION_COST[o.type],
  6: (o) => o.type === 'constructionSite',
};

function resolveLateRefs(value, roomObjects) {
  if (typeof value === 'string' && value.length === 24 && value.startsWith('1a7e')) {
    const kind = LATE_KINDS[parseInt(value.slice(18, 20), 16)];
    const x = parseInt(value.slice(20, 22), 16), y = parseInt(value.slice(22, 24), 16);
    const ids = Object.values(roomObjects).filter((o) => kind && kind(o) && o.x === x && o.y === y).map((o) => o._id);
    return ids.length ? ids.sort().pop() : value;
  }
  if (Array.isArray(value)) return value.map((v) => resolveLateRefs(v, roomObjects));
  if (value && typeof value === 'object') return _.mapValues(value, (v) => resolveLateRefs(v, roomObjects));
  return value;
}

async function stepTick(state, tickIntents) {
  const { roomName, roomTerrain } = state;
  const gameTime = state.time;
  const roomObjects = await loadRoomObjects(roomName);
  const users = await usersById();
  const powerCreeps = await find('users.power_creeps', {});

  tickIntents = resolveLateRefs(tickIntents, roomObjects);

  // 1. Validate intents per user through the official game API.
  const intentsByUser = new Map();
  for (let i = 0; i < tickIntents.length; i++) {
    const user = tickIntents[i].user;
    if (!intentsByUser.has(user)) {
      intentsByUser.set(user, []);
    }
    intentsByUser.get(user).push({ idx: i, intent: tickIntents[i] });
  }
  const codes = new Array(tickIntents.length);
  const recorded = [];
  for (const [user, list] of intentsByUser.entries()) {
    const rt = buildRuntimeForUser(user, roomName, roomObjects, roomTerrain, users, gameTime, powerCreeps);
    let firstOk = Infinity;
    for (const { idx, intent } of list) {
      try {
        codes[idx] = invokeIntent(rt.Game, rt.globals, roomName, intent);
      } catch (e) {
        // An official API that throws records nothing; the Rust side must report an error code.
        if (!(e instanceof TypeError)) throw e;
        codes[idx] = 'throw';
      }
      if (codes[idx] === 0) firstOk = Math.min(firstOk, idx);
    }
    // Official user order is whichever runtime saved first; overtick orders users by their
    // first accepted intent, and a user with none saves nothing.
    if (firstOk !== Infinity) recorded.push([firstOk, user, rt.recorded]);
  }
  recorded.sort((a, b) => a[0] - b[0]);
  const intents = Object.fromEntries(recorded.map(([, user, r]) => [user, r]));

  const eventLog = await runRoom(roomName, gameTime, intents, roomObjects);
  await runGlobal(gameTime);
  state.time += 1;
  // overtick grants observer vision through its outbox rather than an object field.
  const observed = Object.values(await loadRoomObjects(roomName))
    .filter((o) => o.type === 'observer' && o.observeRoom)
    .map((o) => [o.user, o.observeRoom]);
  return { codes, eventLog, observed, actionLogs: actionLogs(await loadRoomObjects(roomName)) };
}

async function run(input) {
  const roomName = input.roomName;
  await open({
    rooms: [{ room: roomName, terrain: input.terrain }],
    objects: input.objects.map((o) => Object.assign({ room: roomName }, _.cloneDeep(o))),
    users: Object.entries(input.users || {}).map(([id, u]) => Object.assign({ _id: id }, u)),
    collections: { 'users.power_creeps': input.userPowerCreeps || [] },
  });
  const state = { time: input.time, roomName, roomTerrain: input.terrain };

  const tickResults = [];
  const batches = input.tickIntents || [input.intents || []];
  for (const batch of batches) {
    tickResults.push(await stepTick(state, batch));
  }

  const objects = (await find('rooms.objects', { room: roomName }))
    .map(cleanObject)
    .sort((a, b) => a._id.localeCompare(b._id));

  return { time: state.time, objects, users: await usersById(), ticks: tickResults };
}

let buf = '';
process.stdin.setEncoding('utf8');
process.stdin.on('data', (chunk) => {
  buf += chunk;
});
process.stdin.on('end', () => {
  run(JSON.parse(buf)).then(
    (result) => process.stdout.write(JSON.stringify(result), () => process.exit(0)),
    (e) => {
      console.error((e && e.stack) || e);
      process.exit(1);
    },
  );
});
