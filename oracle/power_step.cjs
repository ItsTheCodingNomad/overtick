'use strict';

const path = require('path');
process.env.DRIVER_MODULE = path.resolve(__dirname, 'real_driver.cjs');

const _ = require('lodash');
const driver = require('./real_driver.cjs');
const C = driver.constants;

const engineSrc = path.join(path.dirname(require.resolve('@screeps/engine/package.json')), 'src');
const { open, insert, find, roomObjects: loadRoomObjects, usersById, runRoom, runGlobal } = driver._oracle;

const gameMod = require(path.join(engineSrc, 'game/game'));
const { actionLogs } = require('./common.cjs');

function terrainStringToUint8(terrainStr) {
  const arr = new Uint8Array(2500);
  for (let i = 0; i < 2500; i++) {
    arr[i] = terrainStr.charCodeAt(i) - 48;
  }
  return arr;
}

function buildRuntime(userId, state, roomObjects, users, userPowerCreeps) {
  const userPcs = {};
  for (const pc of userPowerCreeps) {
    if (pc.user === userId) {
      userPcs[pc._id] = pc;
    }
  }
  const runtimeData = {
    time: state.time,
    user: users[userId] || { _id: userId, username: `u${userId}`, power: 0 },
    users,
    rooms: { [state.roomName]: { _id: state.roomName, status: 'normal' } },
    roomObjects: _.cloneDeep(roomObjects),
    roomTerrain: { [state.roomName]: state.terrain },
    staticTerrainData: { [state.roomName]: terrainStringToUint8(state.terrain) },
    flags: [],
    accessibleRooms: JSON.stringify([state.roomName]),
    roomStatusData: { novice: {}, respawn: {} },
    transactions: { incoming: [], outgoing: [] },
    userPowerCreeps: userPcs,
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
    pushByName(id, name, data, maxLen) {
      recorded[id] = recorded[id] || {};
      recorded[id][name] = recorded[id][name] || [];
      if (maxLen && recorded[id][name].length >= maxLen) return false;
      recorded[id][name].push(data);
      return true;
    },
    remove(id, name) {
      if (recorded[id]) delete recorded[id][name];
    },
    cpu: 0,
  };
  const globals = {
    RoomVisual: function () {},
    PathFinder: { search() { return { path: [], ops: 0, cost: 0, incomplete: false }; } },
  };
  const memory = { get() { return '{}'; }, set() {} };
  const cache = gameMod.init(
    globals,
    {},
    runtimeData,
    intentsApi,
    memory,
    console,
    [],
    1000,
    () => 0,
    undefined,
    (fn) => fn,
    () => ({}),
    () => {},
  );
  return { Game: cache.globals.Game, globals: cache.globals, recorded };
}

function invokeGlobalIntent(Game, globals, intent) {
  const p = intent.payload || {};
  switch (intent.method) {
    case 'createPowerCreep':
      return globals.PowerCreep.create(p.name, p.className);
    case 'upgradePowerCreep': {
      const pc = Object.values(Game.powerCreeps).find((c) => c.id === p.id);
      return pc ? pc.upgrade(p.power) : C.ERR_INVALID_TARGET;
    }
    case 'spawnPowerCreep': {
      const pc = Game.powerCreeps[p.name];
      if (!pc) return C.ERR_NOT_OWNER;
      return pc.spawn(Game.getObjectById(p.powerSpawnId));
    }
    case 'suicidePowerCreep': {
      const pc = Object.values(Game.powerCreeps).find((c) => c.id === p.id);
      return pc ? pc.suicide() : C.ERR_INVALID_TARGET;
    }
    case 'deletePowerCreep': {
      const pc = Object.values(Game.powerCreeps).find((c) => c.id === p.id);
      return pc ? pc.delete(false) : C.ERR_INVALID_TARGET;
    }
    case 'renamePowerCreep': {
      const pc = Object.values(Game.powerCreeps).find((c) => c.id === p.id);
      return pc ? pc.rename(p.name) : C.ERR_INVALID_TARGET;
    }
    default:
      throw new Error(`Unsupported global power intent: ${intent.method}`);
  }
}

function invokeRoomIntent(Game, intent) {
  const p = intent.payload || {};
  const actor = Game.getObjectById(intent.actor);
  if (!actor) return C.ERR_NOT_FOUND;
  switch (intent.method) {
    case 'move':
      return actor.move(p.direction);
    case 'enableRoom':
      return actor.enableRoom(Game.getObjectById(p.id));
    case 'renew':
      return actor.renew(Game.getObjectById(p.id));
    case 'usePower':
      return actor.usePower(p.power, p.id ? Game.getObjectById(p.id) : undefined);
    case 'transfer':
      return actor.transfer(Game.getObjectById(p.id), p.resourceType, p.amount);
    case 'withdraw':
      return actor.withdraw(Game.getObjectById(p.id), p.resourceType, p.amount);
    case 'pickup':
      return actor.pickup(Game.getObjectById(p.id));
    case 'drop':
      return actor.drop(p.resourceType, p.amount);
    case 'say':
      return actor.say(p.message, p.isPublic);
    case 'towerAttack':
      return actor.attack(Game.getObjectById(p.id));
    case 'towerHeal':
      return actor.heal(Game.getObjectById(p.id));
    case 'attack':
      return actor.attack(Game.getObjectById(p.id));
    case 'rangedAttack':
      return actor.rangedAttack(Game.getObjectById(p.id));
    case 'rangedMassAttack':
      return actor.rangedMassAttack();
    case 'heal':
      return actor.heal(Game.getObjectById(p.id));
    case 'spawnCreep':
      return actor.spawnCreep(p.body, p.name);
    case 'upgradeController':
      return actor.upgradeController(Game.getObjectById(p.id));
    case 'observeRoom':
      return actor.observeRoom(p.roomName);
    default:
      throw new Error(`Unsupported room power intent: ${intent.method}`);
  }
}

async function stepTick(state, tickSpec) {
  const gameTime = state.time;
  const roomIntents = tickSpec.roomIntents || [];
  const globalIntents = tickSpec.globalIntents || [];
  const roomObjects = await loadRoomObjects(state.roomName);
  const users = await usersById();
  const userPowerCreeps = await find('users.power_creeps', {});

  const roomCodes = new Array(roomIntents.length);
  const globalCodes = new Array(globalIntents.length);
  const intents = {};
  const userGlobalIntents = [];
  for (const u of new Set([...roomIntents, ...globalIntents].map((i) => i.user))) {
    const rt = buildRuntime(u, state, roomObjects, users, userPowerCreeps);
    roomIntents.forEach((intent, i) => {
      if (intent.user === u) roomCodes[i] = invokeRoomIntent(rt.Game, intent);
    });
    globalIntents.forEach((intent, i) => {
      if (intent.user === u) globalCodes[i] = invokeGlobalIntent(rt.Game, rt.globals, intent);
    });
    const { global, ...objects } = rt.recorded;
    intents[u] = objects;
    if (global) userGlobalIntents.push({ user: u, intents: global });
  }

  const eventLog = await runRoom(state.roomName, gameTime, intents, roomObjects);
  await insert('users.intents', userGlobalIntents);
  await runGlobal(gameTime);

  state.time += 1;
  return { roomCodes, globalCodes, eventLog, actionLogs: actionLogs(await loadRoomObjects(state.roomName)) };
}

async function run(input) {
  const roomName = input.roomName;
  await open({
    rooms: [{ room: roomName, terrain: input.terrain }],
    objects: (input.objects || []).map((o) => Object.assign({ room: roomName }, o)),
    users: Object.entries(input.users || {}).map(([id, u]) => Object.assign({ _id: id }, u)),
    collections: { 'users.power_creeps': input.userPowerCreeps || [] },
  });
  const state = { time: input.time, roomName, terrain: input.terrain };
  const ticks = [];
  for (const spec of input.ticks || []) {
    ticks.push(await stepTick(state, spec));
  }
  return {
    time: state.time,
    objects: _.sortBy(await find('rooms.objects', { room: roomName }), '_id'),
    userPowerCreeps: _.sortBy(await find('users.power_creeps', {}), 'name'),
    ticks,
  };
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
