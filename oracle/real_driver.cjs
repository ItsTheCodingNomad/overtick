'use strict';

// The processor-side driver of the official server, assembled from the real pieces:
// `@screeps/driver` bulk.js and native pathfinder over `@screeps/storage` db.js on an
// in-memory loki. Use as DRIVER_MODULE; oracle helpers live under `_oracle`.

const fs = require('fs');
const path = require('path');
const Module = require('module');
const EventEmitter = require('events');
const q = require('q');
const loki = require('lokijs');
const _ = require('lodash');
const common = require('@screeps/common');

const storageConfig = common.configManager.config.storage || {};
common.configManager.config.storage = storageConfig;
const db = require('@screeps/storage/lib/db.js');
Object.assign(storageConfig, {
  dbOptions: {},
  getDb() {
    const mem = new loki('oracle.db', { adapter: new loki.LokiMemoryAdapter() });
    mem.addCollection('env');
    return mem;
  },
});

// Official `remove()` of a same-batch insert decrements `insertCnt`, so the next insert
// overwrites another pending one and loses it; overtick keeps both (docs/DIVERGENCES.md).
const bulk = compilePatched('@screeps/driver/lib/bulk.js', (src) => src.replace(/\n\s*insertCnt--;/, ''));
const pathFinderFactory = require('@screeps/driver/lib/path-finder.js');
const nativePathFinder = require('@screeps/driver/native/build/Release/native.node');

const COLLECTIONS = [
  'rooms.objects',
  'rooms.flags',
  'rooms',
  'users',
  'users.power_creeps',
  'users.intents',
  'users.money',
  'users.resources',
  'market.orders',
  'transactions',
];

function dbCall(fn, ...args) {
  return q.Promise((resolve, reject) =>
    db[fn](...args, (err, res) => (err ? reject(new Error(err)) : resolve(res))),
  );
}

// Real ids are random (`genId`); pre-assigning a counter keeps runs reproducible while
// objects still have no `_id` until the bulk is executed, as on the real server.
let nextId = 100000;
function assignIds(ops) {
  for (const op of ops) {
    if (op.op === 'insert' && !op.data._id) {
      op.data._id = (nextId++).toString(16).padStart(24, '0');
    }
  }
  return ops;
}

common.storage.db = {};
for (const name of COLLECTIONS) {
  common.storage.db[name] = { bulk: (ops) => dbCall('dbBulk', name, assignIds(ops)) };
}

const saved = { eventLog: [], roomInfo: null };
const world = { gameTime: 0, terrain: {}, terminalConnectivity: null };

// overtick's roll for a respawned node (`find_terminal_node_position`), over the official choices.
function nodeRoll() {
  const [, h, x, v, y] = /^([WE])(\d+)([NS])(\d+)$/.exec(world.roomName);
  const u64 = (n) => BigInt.asUintN(64, n);
  const wx = BigInt.asUintN(16, BigInt(h === 'W' ? -x - 1 : +x));
  const wy = BigInt.asUintN(16, BigInt(v === 'N' ? -y - 1 : +y));
  let r = u64(((wx << 48n) | (wy << 32n) | BigInt(world.gameTime)) + 2n * 0x9e3779b97f4a7c15n);
  r = u64((r ^ (r >> 30n)) * 0xbf58476d1ce4e5b9n);
  r = u64((r ^ (r >> 27n)) * 0x94d049bb133111ebn);
  return Number((r ^ (r >> 31n)) >> 11n) / 2 ** 53;
}

const officialNodes = require('@screeps/common/lib/terminal-nodes');

const driver = {
  constants: require('@screeps/common/lib/constants'),
  terminalNodes: {
    ...officialNodes,
    findNodePosition: (terrain, blockers, options = { attempts: 0, random: nodeRoll }) =>
      officialNodes.findNodePosition(terrain, blockers, options),
  },
  strongholds: require('@screeps/common/lib/strongholds'),
  system: require('@screeps/common/lib/system'),
  config: Object.assign(new EventEmitter(), { historyChunkSize: 20 }),
  pathFinder: pathFinderFactory.create(nativePathFinder),
  getWorldSize: () => common.calcWorldSize(Object.keys(world.terrain).map((_id) => ({ _id }))),
  bulkObjectsWrite: () => bulk('rooms.objects'),
  bulkFlagsWrite: () => bulk('rooms.flags'),
  bulkRoomsWrite: () => bulk('rooms'),
  bulkUsersWrite: () => bulk('users'),
  bulkUsersPowerCreeps: () => bulk('users.power_creeps'),
  bulkTransactionsWrite: () => bulk('transactions'),
  bulkUsersMoney: () => bulk('users.money'),
  bulkUsersResources: () => bulk('users.resources'),
  bulkMarketOrders: () => bulk('market.orders'),
  bulkMarketIntershardOrders: () => bulk('market.orders'),
  getRoomStatsUpdater: () => ({ inc() {}, merge() {} }),
  mapViewSave: () => q.when(),
  saveRoomEventLog(roomId, eventLog) {
    saved.eventLog = eventLog;
    return q.when();
  },
  saveRoomInfo(roomId, roomInfo) {
    saved.roomInfo = roomInfo;
    return q.when();
  },
  activateRoom() {},
  roomsStatsSave() {},
  sendNotification() {},
  addRoomToUser: (roomId, user, b) => b.addToSet(user, 'rooms', roomId),
  removeRoomFromUser: (roomId, user, b) => b.pull(user, 'rooms', roomId),
  history: { saveTick: () => q.when(), upload: () => q.when() },
  // Mirrors driver `getInterRoom`; engine 4.4 also expects the terminal connectivity grid.
  getInterRoom: async () => {
    const [creeps, rooms, objects, orders, userPowerCreeps, userIntents] = await Promise.all([
      find('rooms.objects', { $and: [{ type: { $in: ['creep', 'powerCreep'] } }, { interRoom: { $ne: null } }] }),
      find('rooms', { status: 'normal' }),
      find('rooms.objects', { type: { $in: ['terminal', 'powerSpawn', 'powerCreep'] } }),
      find('market.orders', {}),
      find('users.power_creeps', {}),
      find('users.intents', {}),
    ]);
    const ids = new Set([...orders, ...userPowerCreeps, ...userIntents].map((i) => i.user));
    const users = (await find('users', {})).filter((u) => ids.has(u._id));
    const accessibleRooms = Object.fromEntries(rooms.map((r) => [r._id, r]));
    return [
      world.gameTime,
      creeps,
      accessibleRooms,
      objects,
      { orders, users, userPowerCreeps, userIntents, shardName: 'shard0' },
      world.terminalConnectivity,
    ];
  },
  clearGlobalIntents: async () => {
    const intents = await find('users.intents', {});
    await dbCall('dbBulk', 'users.intents', intents.map((i) => ({ op: 'remove', id: i._id })));
  },
  // processor.js starts its queue loop on load; the oracle drives `processRoom` itself.
  connect: () => new Promise(() => {}),
  queue: {},
};

function stripStored(o) {
  const c = JSON.parse(JSON.stringify(o));
  delete c.meta;
  delete c.$loki;
  return c;
}

function compilePatched(id, patch) {
  const file = require.resolve(id);
  const m = new Module(file, module);
  m.filename = file;
  m.paths = Module._nodeModulePaths(path.dirname(file));
  const source = fs.readFileSync(file, 'utf8');
  const patched = patch(source);
  if (patched === source) throw new Error(`oracle patch for ${id} no longer applies`);
  m._compile(patched, file);
  return m.exports;
}

// Loads the official processor.js unchanged, only exposing its module-private processRoom.
function loadProcessRoom() {
  return compilePatched('@screeps/engine/src/processor.js',
    (src) => `${src}\nmodule.exports.processRoom = processRoom;\n`).processRoom;
}

async function insert(collection, docs) {
  await dbCall('dbBulk', collection, docs.map((data) => ({ op: 'insert', data })));
}

// `rooms`: [{ room, terrain, status? }] where terrain is the 2500-char official string.
async function open({ rooms, objects, users, collections = {}, terminalConnectivity = null, idStart = 100000 }) {
  nextId = idStart;
  world.terminalConnectivity = terminalConnectivity;
  await storageConfig.loadDb();
  for (const name of COLLECTIONS) await dbCall('dbBulk', name, []);
  await insert('rooms', rooms.map((r) => ({ _id: r.room, status: r.status || 'normal' })));
  await insert('rooms.objects', objects);
  await insert('users', users);
  for (const [name, docs] of Object.entries(collections)) await insert(name, docs);
  world.terrain = Object.fromEntries(rooms.map((r) => [r.room, r.terrain]));
  pathFinderFactory.init(nativePathFinder, rooms);
}

async function find(collection, query) {
  return (await dbCall('dbRequest', collection, 'find', [query])).map(stripStored);
}

// MMO's MongoDB returns objects in ObjectId (creation) order; loki's index reorders them on
// every update, which would leak into tie-breaks such as spawn energy draw order.
async function roomObjects(roomName) {
  const out = {};
  for (const o of _.sortBy(await find('rooms.objects', { room: roomName }), '_id')) out[o._id] = o;
  return out;
}

async function usersById() {
  return Object.fromEntries((await find('users', {})).map((u) => [u._id, u]));
}

let processRoom = null;

// One official room tick; `intents` is `{ [userId]: { [objectId]: {...} } }`.
async function runRoom(roomName, gameTime, intents, objects = null) {
  processRoom = processRoom || loadProcessRoom();
  world.gameTime = gameTime;
  world.roomName = roomName;
  saved.eventLog = [];
  const users = {};
  for (const [user, objs] of Object.entries(intents)) users[user] = { objects: objs };
  await processRoom(roomName, {
    intents: { users },
    roomObjects: objects || (await roomObjects(roomName)),
    users: await usersById(),
    roomTerrain: { [roomName]: { terrain: world.terrain[roomName] } },
    gameTime,
    roomInfo: { _id: roomName, status: 'normal' },
    flags: await find('rooms.flags', { room: roomName }),
  });
  return saved.eventLog;
}

let runGlobalIntents = null;

async function runGlobal(gameTime) {
  runGlobalIntents = runGlobalIntents || require('@screeps/engine/src/processor/global.js');
  world.gameTime = gameTime;
  await runGlobalIntents();
}

// The grid the main loop caches at tick start (engine 4.4 `getTerminalGrid`).
function setTerminalConnectivity(grid) {
  world.terminalConnectivity = grid;
}

module.exports = driver;
driver._oracle = { open, setTerminalConnectivity, insert, find, roomObjects, usersById, runRoom, runGlobal, loadProcessRoom, saved };
