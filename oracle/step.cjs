'use strict';

const path = require('path');
process.env.DRIVER_MODULE = path.resolve(__dirname, 'driver.cjs');

const _ = require('lodash');
const driver = require('./driver.cjs');
const C = driver.constants;

const engineRoot = path.dirname(require.resolve('@screeps/engine/package.json'));
const engineSrc = path.join(engineRoot, 'src');

const movement = require(path.join(engineSrc, 'processor/intents/movement'));
const creepIntents = require(path.join(engineSrc, 'processor/intents/creeps/intents'));
const spawnIntents = require(path.join(engineSrc, 'processor/intents/spawns/intents'));
const towerIntents = require(path.join(engineSrc, 'processor/intents/towers/intents'));
const linkIntents = require(path.join(engineSrc, 'processor/intents/links/intents'));
const labIntents = require(path.join(engineSrc, 'processor/intents/labs/intents'));
const roomIntents = require(path.join(engineSrc, 'processor/intents/room/intents'));
const ctrlUnclaim = require(path.join(engineSrc, 'processor/intents/controllers/unclaim'));
const ctrlSafeMode = require(path.join(engineSrc, 'processor/intents/controllers/activateSafeMode'));
const rampartSetPublic = require(path.join(engineSrc, 'processor/intents/ramparts/set-public'));
const powerSpawnIntents = require(path.join(engineSrc, 'processor/intents/power-spawns/intents'));
const nukerLaunch = require(path.join(engineSrc, 'processor/intents/nukers/launch-nuke'));
const factoryProduce = require(path.join(engineSrc, 'processor/intents/factories/produce'));
const nukePretick = require(path.join(engineSrc, 'processor/intents/nukes/pretick'));
const keeperPretick = require(path.join(engineSrc, 'processor/intents/creeps/keepers/pretick'));
const invaderPretick = require(path.join(engineSrc, 'processor/intents/creeps/invaders/pretick'));
const fakeRuntime = require(path.join(engineSrc, 'processor/common/fake-runtime'));
const calcSpawns = require(path.join(engineSrc, 'processor/intents/_calc_spawns'));

driver.pathFinder.make({ RoomPosition: fakeRuntime.RoomPosition });

const tickHandlers = {
  energy: require(path.join(engineSrc, 'processor/intents/energy/tick')),
  source: require(path.join(engineSrc, 'processor/intents/sources/tick')),
  deposit: require(path.join(engineSrc, 'processor/intents/deposits/tick')),
  mineral: require(path.join(engineSrc, 'processor/intents/minerals/tick')),
  extractor: require(path.join(engineSrc, 'processor/intents/extractors/tick')),
  creep: require(path.join(engineSrc, 'processor/intents/creeps/tick')),
  spawn: require(path.join(engineSrc, 'processor/intents/spawns/tick')),
  link: require(path.join(engineSrc, 'processor/intents/links/tick')),
  tombstone: require(path.join(engineSrc, 'processor/intents/tombstones/tick')),
  ruin: require(path.join(engineSrc, 'processor/intents/ruins/tick')),
  road: require(path.join(engineSrc, 'processor/intents/roads/tick')),
  rampart: require(path.join(engineSrc, 'processor/intents/ramparts/tick')),
  container: require(path.join(engineSrc, 'processor/intents/containers/tick')),
  storage: require(path.join(engineSrc, 'processor/intents/storages/tick')),
  terminal: require(path.join(engineSrc, 'processor/intents/terminal/tick')),
  extension: require(path.join(engineSrc, 'processor/intents/extensions/tick')),
  controller: require(path.join(engineSrc, 'processor/intents/controllers/tick')),
  factory: require(path.join(engineSrc, 'processor/intents/factories/tick')),
  keeperLair: require(path.join(engineSrc, 'processor/intents/keeper-lairs/tick')),
  portal: require(path.join(engineSrc, 'processor/intents/portals/tick')),
  constructedWall: require(path.join(engineSrc, 'processor/intents/constructedWalls/tick')),
  invaderCore: require(path.join(engineSrc, 'processor/intents/invader-core/tick')),
  nuke: require(path.join(engineSrc, 'processor/intents/nukes/tick')),
};

const gameMod = require(path.join(engineSrc, 'game/game'));

function terrainStringToUint8(terrainStr) {
  const arr = new Uint8Array(2500);
  for (let i = 0; i < 2500; i++) {
    arr[i] = terrainStr.charCodeAt(i) - 48;
  }
  return arr;
}

function buildRuntimeForUser(userId, roomName, roomObjects, roomTerrain, users, gameTime) {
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
    userPowerCreeps: {},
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

function stepTick(state, tickIntents) {
  const { roomName, roomTerrain, users } = state;
  const gameTime = state.time;
  // Each tick reloads from the store, as the real driver does: in-memory edits without a
  // `bulk` write are lost.
  const db = state.roomObjects;
  const roomObjects = _.cloneDeep(db);

  driver._setActiveObjects(roomObjects, db);

  // 1. Validate intents grouped per user (game/*.js keeps module-level runtime state)
  const intentsByUser = new Map();
  for (let i = 0; i < tickIntents.length; i++) {
    const user = tickIntents[i].user;
    if (!intentsByUser.has(user)) {
      intentsByUser.set(user, []);
    }
    intentsByUser.get(user).push({ idx: i, intent: tickIntents[i] });
  }

  const byUser = new Map();
  const codes = new Array(tickIntents.length);

  for (const [user, list] of intentsByUser.entries()) {
    const rt = buildRuntimeForUser(user, roomName, roomObjects, roomTerrain, users, gameTime);
    byUser.set(user, rt);
    for (const { idx, intent } of list) {
      codes[idx] = invokeIntent(rt.Game, rt.globals, roomName, intent);
    }
  }

  // 2. Run official @screeps/engine room processor pipeline
  const bulk = driver.bulkObjectsWrite();
  const eventLog = [];
  const roomSpawns = [];
  const roomExtensions = [];
  let roomController = null;

  for (const obj of Object.values(roomObjects)) {
    if (!obj) continue;
    if (obj.type === 'creep') {
      obj._actionLog = obj.actionLog;
      obj._ticksToLive = obj.ageTime ? obj.ageTime - gameTime : undefined;
      obj.actionLog = {
        attacked: null,
        healed: null,
        attack: null,
        rangedAttack: null,
        rangedMassAttack: null,
        rangedHeal: null,
        harvest: null,
        heal: null,
        repair: null,
        build: null,
        say: null,
        upgradeController: null,
        reserveController: null,
      };
    }
    if (obj.type === 'controller') roomController = obj;
    if (obj.type === 'spawn') roomSpawns.push(obj);
    if (obj.type === 'extension') roomExtensions.push(obj);
    if (obj.type === 'tower') {
      obj._actionLog = obj.actionLog;
      obj.actionLog = { attack: null, heal: null, repair: null };
    }
    if (obj.type === 'link') {
      obj._actionLog = obj.actionLog;
      obj.actionLog = { transferEnergy: null };
    }
    if (obj.type === 'lab') {
      obj._actionLog = obj.actionLog;
      obj.actionLog = { runReaction: null, reverseReaction: null };
    }
    if (obj.type === 'factory') {
      obj._actionLog = obj.actionLog;
      obj.actionLog = { produce: null };
    }
  }

  const scope = {
    roomObjects,
    roomTerrain,
    bulk,
    bulkUsers: driver.bulkUsersWrite(),
    bulkFlags: driver.bulkFlagsWrite(),
    bulkUsersPowerCreeps: driver.bulkUsersPowerCreeps(),
    stats: driver.getRoomStatsUpdater(roomName),
    flags: [],
    gameTime,
    roomInfo: { _id: roomName },
    users,
    eventLog,
    roomController,
  };

  if (roomSpawns.length || roomExtensions.length) {
    calcSpawns(roomSpawns, roomExtensions, scope);
  }
  driver.pathFinder.make({ RoomPosition: fakeRuntime.RoomPosition });

  const usersIntentWrap = { users: {} };
  for (const [userId, { recorded }] of byUser.entries()) {
    usersIntentWrap.users[userId] = { objects: recorded };
  }
  for (const obj of Object.values(roomObjects)) {
    if (obj && obj.type === 'nuke') {
      nukePretick(obj, usersIntentWrap, scope);
    }
  }

  for (const obj of Object.values(roomObjects)) {
    if (!obj || obj.type !== 'creep' || obj.spawning) continue;
    let npcIntents = null;
    if (obj.user === '3') {
      npcIntents = keeperPretick(obj, scope);
    } else if (obj.user === '2') {
      npcIntents = invaderPretick(obj, scope);
    }
    if (npcIntents && Object.keys(npcIntents).length > 0) {
      usersIntentWrap.users[obj.user] = usersIntentWrap.users[obj.user] || { objects: {} };
      const targetObjs = usersIntentWrap.users[obj.user].objects;
      for (const [oid, ii] of Object.entries(npcIntents)) {
        targetObjs[oid] = Object.assign(ii, targetObjs[oid] || {});
      }
    }
  }

  movement.init(roomObjects, roomTerrain);

  // Match official `processor.js:241`: iterate plain JS object `intents.users` (integer keys
  // `"2"` Invader and `"3"` SourceKeeper precede non-integer player IDs in ES2015 property order).
  for (const [userId, userIntents] of Object.entries(usersIntentWrap.users)) {
    const recorded = userIntents.objects || {};
    for (const [objectId, objectIntents] of Object.entries(recorded)) {
      if (objectId === 'room') {
        roomIntents(userId, objectIntents, scope);
        continue;
      }
      const object = roomObjects[objectId];
      if (!object || object._skip || (object.user && object.user !== userId)) {
        continue;
      }
      if (object.type === 'creep') {
        creepIntents(object, objectIntents, scope);
      } else if (object.type === 'spawn') {
        spawnIntents(object, objectIntents, scope);
      } else if (object.type === 'tower') {
        towerIntents(object, objectIntents, scope);
      } else if (object.type === 'link') {
        linkIntents(object, objectIntents, scope);
      } else if (object.type === 'lab') {
        labIntents(object, objectIntents, scope);
      } else if (object.type === 'controller') {
        if (objectIntents.unclaim) ctrlUnclaim(object, objectIntents.unclaim, scope);
        if (objectIntents.activateSafeMode) ctrlSafeMode(object, objectIntents.activateSafeMode, scope);
      } else if (object.type === 'powerSpawn') {
        powerSpawnIntents(object, objectIntents, scope);
      } else if (object.type === 'nuker' && objectIntents.launchNuke) {
        nukerLaunch(object, objectIntents.launchNuke, scope);
      } else if (object.type === 'factory' && objectIntents.produce) {
        factoryProduce(object, objectIntents.produce, scope);
      } else if (object.type === 'rampart' && objectIntents.setPublic) {
        rampartSetPublic(object, objectIntents.setPublic, scope);
      }
    }
  }

  movement.check(
    roomController && roomController.safeMode > gameTime ? roomController.user : false,
  );

  scope.energyAvailable = _.sum(
    _.filter(roomObjects, (i) => !i.off && (i.type === 'spawn' || i.type === 'extension')),
    (i) => (i.store ? i.store.energy || 0 : 0),
  );

  _.forEach(roomObjects, (obj) => {
    if (!obj || obj._skip) return;
    const handler = tickHandlers[obj.type];
    if (handler) {
      handler(obj, scope);
    }
    if (
      (obj.type === 'powerBank' || obj.type === 'deposit') &&
      obj.decayTime &&
      gameTime >= obj.decayTime - 1
    ) {
      bulk.remove(obj._id);
      delete roomObjects[obj._id];
    }
  });

  bulk.execute();
  for (const key of Object.keys(db)) {
    const obj = db[key];
    if (obj) {
      for (const field of Object.keys(obj)) {
        if (field.startsWith('_') && field !== '_id') {
          delete obj[field];
        }
      }
    }
  }
  state.time += 1;

  return { codes, eventLog };
}

function cleanObject(obj) {
  const out = {};
  for (const [k, v] of Object.entries(obj)) {
    if (k.startsWith('_') && k !== '_id') continue;
    if (k === 'actionLog') continue;
    if (k === 'body' && Array.isArray(v)) {
      out.body = v.map(({ type, hits, boost }) => (boost ? { type, hits, boost } : { type, hits }));
    } else {
      out[k] = v;
    }
  }
  return out;
}

function run(input) {
  driver._resetIdCounter(100000);
  const roomObjects = {};
  for (const obj of input.objects) {
    roomObjects[obj._id] = _.cloneDeep(obj);
  }
  const state = {
    time: input.time,
    roomName: input.roomName,
    roomTerrain: input.terrain,
    users: input.users || {},
    roomObjects,
  };

  const tickResults = [];
  const batches = input.tickIntents || [input.intents || []];
  for (const batch of batches) {
    tickResults.push(stepTick(state, batch));
  }

  const objects = Object.values(state.roomObjects)
    .map(cleanObject)
    .sort((a, b) => a._id.localeCompare(b._id));

  return {
    time: state.time,
    objects,
    ticks: tickResults,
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
