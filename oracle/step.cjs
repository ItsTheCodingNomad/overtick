'use strict';

const path = require('path');
process.env.DRIVER_MODULE = path.resolve(__dirname, 'real_driver.cjs');

const _ = require('lodash');
const driver = require('./real_driver.cjs');
const C = driver.constants;

const engineSrc = path.join(path.dirname(require.resolve('@screeps/engine/package.json')), 'src');
const { open, find, roomObjects: loadRoomObjects, usersById, runRoom, runGlobal } = driver._oracle;

const gameMod = require(path.join(engineSrc, 'game/game'));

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

function invokeIntent(Game, globals, roomName, intent) {
  const p = intent.payload || {};
  if (intent.method === 'createConstructionSite') {
    const room = Game.rooms[roomName];
    return room ? room.createConstructionSite(p.x, p.y, p.structureType, p.name) : C.ERR_NOT_FOUND;
  }
  if (intent.method === 'removeConstructionSite') {
    const site = Game.getObjectById(p.id);
    return site ? site.remove() : C.ERR_NOT_FOUND;
  }
  if (intent.method === 'destroyStructure') {
    const st = Game.getObjectById(p.id);
    return st ? st.destroy() : C.ERR_NOT_FOUND;
  }
  const actor = Game.getObjectById(intent.actor);
  if (!actor) {
    return C.ERR_NOT_FOUND;
  }
  switch (intent.method) {
    case 'move':
      return actor.move(p.direction);
    case 'usePower':
      return actor.usePower(p.power, p.id ? Game.getObjectById(p.id) : undefined);
    case 'enableRoom':
      return actor.enableRoom(Game.getObjectById(p.id));
    case 'renew':
      return actor.renew(Game.getObjectById(p.id));
    case 'moveToCreep':
      return actor.move(Game.getObjectById(p.id));
    case 'pull':
      return actor.pull(Game.getObjectById(p.id));
    case 'harvest':
      return actor.harvest(Game.getObjectById(p.id));
    case 'attack':
      return actor.attack(Game.getObjectById(p.id));
    case 'rangedAttack':
      return actor.rangedAttack(Game.getObjectById(p.id));
    case 'rangedMassAttack':
      return actor.rangedMassAttack();
    case 'heal':
      return actor.heal(Game.getObjectById(p.id));
    case 'rangedHeal':
      return actor.rangedHeal(Game.getObjectById(p.id));
    case 'drop':
      return actor.drop(p.resourceType, p.amount);
    case 'pickup':
      return actor.pickup(Game.getObjectById(p.id));
    case 'transfer':
      return actor.transfer(Game.getObjectById(p.id), p.resourceType, p.amount);
    case 'withdraw':
      return actor.withdraw(Game.getObjectById(p.id), p.resourceType, p.amount);
    case 'build':
      return actor.build(Game.getObjectById(p.id));
    case 'repair':
      return actor.repair(Game.getObjectById(p.id));
    case 'dismantle':
      return actor.dismantle(Game.getObjectById(p.id));
    case 'claimController':
      return actor.claimController(Game.getObjectById(p.id));
    case 'upgradeController':
      return actor.upgradeController(Game.getObjectById(p.id));
    case 'reserveController':
      return actor.reserveController(Game.getObjectById(p.id));
    case 'attackController':
      return actor.attackController(Game.getObjectById(p.id));
    case 'generateSafeMode':
      return actor.generateSafeMode(Game.getObjectById(p.id));
    case 'signController':
      return actor.signController(Game.getObjectById(p.id), p.text);
    case 'runReaction':
      return actor.runReaction(Game.getObjectById(p.lab1), Game.getObjectById(p.lab2));
    case 'reverseReaction':
      return actor.reverseReaction(Game.getObjectById(p.lab1), Game.getObjectById(p.lab2));
    case 'boostCreep':
      return actor.boostCreep(Game.getObjectById(p.id), p.bodyPartsCount);
    case 'unboostCreep':
      return actor.unboostCreep(Game.getObjectById(p.id));
    case 'unclaim':
      return actor.unclaim();
    case 'activateSafeMode':
      return actor.activateSafeMode();
    case 'suicide':
      return actor.suicide();
    case 'say':
      return actor.say(p.message, p.isPublic);
    case 'spawnCreep': {
      const opts = {};
      if (Array.isArray(p.directions)) {
        opts.directions = p.directions;
      }
      if (Array.isArray(p.energyStructures)) {
        opts.energyStructures = p.energyStructures.map((id) => Game.getObjectById(id));
      }
      return actor.spawnCreep(p.body, p.name, opts);
    }
    case 'cancelSpawning':
      return actor.spawning ? actor.spawning.cancel() : C.ERR_INVALID_TARGET;
    case 'setDirections':
      return actor.spawning ? actor.spawning.setDirections(p.directions) : C.ERR_INVALID_TARGET;
    case 'renewCreep':
      return actor.renewCreep(Game.getObjectById(p.id));
    case 'recycleCreep':
      return actor.recycleCreep(Game.getObjectById(p.id));
    case 'towerAttack':
      return actor.attack(Game.getObjectById(p.id));
    case 'towerHeal':
      return actor.heal(Game.getObjectById(p.id));
    case 'towerRepair':
      return actor.repair(Game.getObjectById(p.id));
    case 'linkTransfer':
      return actor.transferEnergy(Game.getObjectById(p.id), p.amount);
    case 'processPower':
      return actor.processPower();
    case 'launchNuke':
      return actor.launchNuke(new globals.RoomPosition(p.x, p.y, p.roomName));
    case 'produce':
      return actor.produce(p.resourceType);
    case 'setPublic':
      return actor.setPublic(p.isPublic);
    default:
      throw new Error(`Unsupported oracle intent method: ${intent.method}`);
  }
}

// overtick paths NPCs live each tick and keeps only `lastMove` (docs/DIVERGENCES.md §2,
// NPC pathing and `walkTo` swap rows), so the cached path is dropped before every tick.
async function dropNpcPathCache(roomName) {
  const cached = Object.values(await loadRoomObjects(roomName))
    .filter((o) => o.memory_move && (o.memory_move.path || o.memory_move.dest))
    .map((o) => [o, o.memory_move.lastMove]);
  if (!cached.length) return;
  const clear = driver.bulkObjectsWrite();
  for (const [o] of cached) clear.update(o, { memory_move: null });
  await clear.execute();
  const keep = driver.bulkObjectsWrite();
  for (const [o, lastMove] of cached) {
    if (lastMove) keep.update(o, { memory_move: { lastMove } });
  }
  await keep.execute();
}

async function stepTick(state, tickIntents) {
  const { roomName, roomTerrain } = state;
  const gameTime = state.time;
  await dropNpcPathCache(roomName);
  const roomObjects = await loadRoomObjects(roomName);
  const users = await usersById();
  const powerCreeps = await find('users.power_creeps', {});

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
  return { codes, eventLog };
}

function cleanObject(obj) {
  const out = {};
  for (const [k, v] of Object.entries(obj)) {
    if (k.startsWith('_') && k !== '_id') continue;
    if (k === 'actionLog' || k === 'room') continue;
    if (k === 'body' && Array.isArray(v)) {
      out.body = v.map(({ type, hits, boost }) => (boost ? { type, hits, boost } : { type, hits }));
    } else {
      out[k] = v;
    }
  }
  return out;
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

  return { time: state.time, objects, ticks: tickResults };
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
