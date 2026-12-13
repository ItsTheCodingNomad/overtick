'use strict';

const path = require('path');
process.env.DRIVER_MODULE = path.resolve(__dirname, 'driver.cjs');

const _ = require('lodash');
const driver = require('./driver.cjs');
const C = driver.constants;

const engineRoot = path.dirname(require.resolve('@screeps/engine/package.json'));
const engineSrc = path.join(engineRoot, 'src');

const gameMod = require(path.join(engineSrc, 'game/game'));
const movement = require(path.join(engineSrc, 'processor/intents/movement'));
const pcIntents = require(path.join(engineSrc, 'processor/intents/power-creeps/intents'));
const pcTick = require(path.join(engineSrc, 'processor/intents/power-creeps/tick'));
const sourceTick = require(path.join(engineSrc, 'processor/intents/sources/tick'));
const mineralTick = require(path.join(engineSrc, 'processor/intents/minerals/tick'));
const storageTick = require(path.join(engineSrc, 'processor/intents/storages/tick'));
const rampartTick = require(path.join(engineSrc, 'processor/intents/ramparts/tick'));
const spawnIntents = require(path.join(engineSrc, 'processor/intents/spawns/intents'));
const spawnTick = require(path.join(engineSrc, 'processor/intents/spawns/tick'));
const creepIntents = require(path.join(engineSrc, 'processor/intents/creeps/intents'));
const towerIntents = require(path.join(engineSrc, 'processor/intents/towers/intents'));
const creepTick = require(path.join(engineSrc, 'processor/intents/creeps/tick'));
const powerGlobalProcessor = require(path.join(engineSrc, 'processor/global-intents/power'));

function terrainStringToUint8(terrainStr) {
  const arr = new Uint8Array(2500);
  for (let i = 0; i < 2500; i++) {
    arr[i] = terrainStr.charCodeAt(i) - 48;
  }
  return arr;
}

function buildRuntime(userId, state) {
  const userPcs = {};
  for (const [id, pc] of Object.entries(state.userPowerCreeps)) {
    if (pc.user === userId) {
      userPcs[id] = _.cloneDeep(pc);
    }
  }
  const runtimeData = {
    time: state.time,
    user: state.users[userId] || { _id: userId, username: `u${userId}`, power: 0 },
    users: state.users,
    rooms: { [state.roomName]: { _id: state.roomName, status: 'normal' } },
    roomObjects: _.cloneDeep(state.objects),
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

function stepTick(state, tickSpec) {
  const gameTime = state.time;
  const roomIntents = tickSpec.roomIntents || [];
  const globalIntents = tickSpec.globalIntents || [];

  const usersSet = new Set();
  for (const i of roomIntents) usersSet.add(i.user);
  for (const i of globalIntents) usersSet.add(i.user);

  const byUser = new Map();
  const roomCodes = new Array(roomIntents.length);
  const globalCodes = new Array(globalIntents.length);

  for (const u of usersSet) {
    const rt = buildRuntime(u, state);
    byUser.set(u, rt);
    for (let i = 0; i < roomIntents.length; i++) {
      if (roomIntents[i].user === u) {
        roomCodes[i] = invokeRoomIntent(rt.Game, roomIntents[i]);
      }
    }
    for (let i = 0; i < globalIntents.length; i++) {
      if (globalIntents[i].user === u) {
        globalCodes[i] = invokeGlobalIntent(rt.Game, rt.globals, globalIntents[i]);
      }
    }
  }

  // 1. Room processor phase
  driver._setActiveObjects(state.objects);
  const bulk = driver._createBulk(state.objects);
  const eventLog = [];
  let roomController = null;
  for (const obj of Object.values(state.objects)) {
    if (!obj) continue;
    if (obj.type === 'controller') roomController = obj;
    if (obj.type === 'powerCreep') {
      obj._actionLog = obj.actionLog;
      obj.actionLog = { spawned: null, attack: null, attacked: null, healed: null, power: null, say: null };
    }
    if (obj.type === 'tower') {
      obj._actionLog = obj.actionLog;
      obj.actionLog = { attack: null, heal: null, repair: null };
    }
    if (obj.type === 'creep') {
      obj._actionLog = obj.actionLog;
      obj._ticksToLive = obj.ageTime ? obj.ageTime - gameTime : undefined;
      obj.actionLog = { attacked: null, healed: null };
    }
  }
  const scope = {
    roomObjects: state.objects,
    roomTerrain: state.terrain,
    bulk,
    bulkUsers: driver._createBulk(state.users),
    bulkUsersPowerCreeps: driver._createBulk(state.userPowerCreeps),
    gameTime,
    roomInfo: { _id: state.roomName },
    users: state.users,
    stats: driver.getRoomStatsUpdater(state.roomName),
    energyAvailable: 300,
    eventLog,
    roomController,
  };

  movement.init(state.objects, state.terrain);
  for (const [userId, { recorded }] of byUser.entries()) {
    for (const [objectId, objectIntents] of Object.entries(recorded)) {
      if (objectId === 'global' || objectId === 'room') continue;
      const obj = state.objects[objectId];
      if (!obj || (obj.user && obj.user !== userId)) continue;
      if (obj.type === 'powerCreep') pcIntents(obj, objectIntents, scope);
      if (obj.type === 'creep') creepIntents(obj, objectIntents, scope);
      if (obj.type === 'spawn') spawnIntents(obj, objectIntents, scope);
      if (obj.type === 'tower') towerIntents(obj, objectIntents, scope);
    }
  }
  movement.check(
    roomController && roomController.safeMode > gameTime ? roomController.user : false,
  );
  for (const obj of Object.values(state.objects)) {
    if (!obj) continue;
    if (obj.type === 'powerCreep') pcTick(obj, scope);
    if (obj.type === 'source') sourceTick(obj, scope);
    if (obj.type === 'mineral') mineralTick(obj, scope);
    if (obj.type === 'creep') creepTick(obj, scope);
    if (obj.type === 'spawn') spawnTick(obj, scope);
    if (obj.type === 'storage') storageTick(obj, scope);
    if (obj.type === 'rampart') rampartTick(obj, scope);
  }
  bulk.execute();

  // 2. Global power phase
  const globalUserIntents = [];
  for (const [userId, { recorded }] of byUser.entries()) {
    if (recorded.global) {
      globalUserIntents.push({ user: userId, intents: recorded.global });
    }
  }
  const bulkObjectsG = driver._createBulk(state.objects);
  const bulkUsersG = driver._createBulk(state.users);
  const bulkUsersPcG = driver._createBulk(state.userPowerCreeps);
  const roomObjectsByType = _.groupBy(Object.values(state.objects), 'type');
  powerGlobalProcessor({
    userIntents: globalUserIntents,
    usersById: state.users,
    roomObjects: state.objects,
    roomObjectsByType,
    userPowerCreeps: Object.values(state.userPowerCreeps),
    gameTime,
    bulkObjects: bulkObjectsG,
    bulkUsers: bulkUsersG,
    bulkUsersPowerCreeps: bulkUsersPcG,
    shardName: 'shard0',
  });
  bulkObjectsG.execute();
  bulkUsersG.execute();
  bulkUsersPcG.execute();

  // Strip transient fields
  for (const u of Object.values(state.users)) delete u._usedPowerLevels;
  for (const obj of Object.values(state.objects)) {
    if (!obj) continue;
    for (const k of Object.keys(obj)) {
      if (k.startsWith('_') && k !== '_id') delete obj[k];
    }
  }

  state.time += 1;
  return { roomCodes, globalCodes, eventLog };
}

function run(input) {
  driver._resetIdCounter(700000);
  const objects = {};
  for (const o of input.objects || []) objects[o._id] = _.cloneDeep(o);
  const userPowerCreeps = {};
  for (const pc of input.userPowerCreeps || []) userPowerCreeps[pc._id] = _.cloneDeep(pc);
  const state = {
    time: input.time,
    roomName: input.roomName,
    terrain: input.terrain,
    users: _.cloneDeep(input.users || {}),
    objects,
    userPowerCreeps,
  };
  const ticks = [];
  for (const spec of input.ticks || []) {
    ticks.push(stepTick(state, spec));
  }
  return {
    time: state.time,
    objects: Object.values(state.objects).sort((a, b) => a._id.localeCompare(b._id)),
    userPowerCreeps: Object.values(state.userPowerCreeps).sort((a, b) => a.name.localeCompare(b.name)),
    ticks,
  };
}

let buf = '';
process.stdin.setEncoding('utf8');
process.stdin.on('data', (chunk) => {
  buf += chunk;
});
process.stdin.on('end', () => {
  const input = JSON.parse(buf);
  const result = run(input);
  process.stdout.write(JSON.stringify(result));
});
