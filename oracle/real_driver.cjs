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

const bulk = require('@screeps/driver/lib/bulk.js');
const pathFinderFactory = require('@screeps/driver/lib/path-finder.js');
const nativePathFinder = require('@screeps/driver/native/build/Release/native.node');

const COLLECTIONS = ['rooms.objects', 'rooms.flags', 'rooms', 'users', 'users.power_creeps'];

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

const driver = {
  constants: require('@screeps/common/lib/constants'),
  terminalNodes: require('@screeps/common/lib/terminal-nodes'),
  strongholds: require('@screeps/common/lib/strongholds'),
  config: Object.assign(new EventEmitter(), { historyChunkSize: 20 }),
  pathFinder: pathFinderFactory.create(nativePathFinder),
  bulkObjectsWrite: () => bulk('rooms.objects'),
  bulkFlagsWrite: () => bulk('rooms.flags'),
  bulkRoomsWrite: () => bulk('rooms'),
  bulkUsersWrite: () => bulk('users'),
  bulkUsersPowerCreeps: () => bulk('users.power_creeps'),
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

// Loads the official processor.js unchanged, only exposing its module-private processRoom.
function loadProcessRoom() {
  const file = require.resolve('@screeps/engine/src/processor.js');
  const m = new Module(file, module);
  m.filename = file;
  m.paths = Module._nodeModulePaths(path.dirname(file));
  m._compile(`${fs.readFileSync(file, 'utf8')}\nmodule.exports.processRoom = processRoom;\n`, file);
  return m.exports.processRoom;
}

async function open({ rooms, objects, users, idStart = 100000 }) {
  nextId = idStart;
  await storageConfig.loadDb();
  for (const name of COLLECTIONS) await dbCall('dbBulk', name, []);
  await dbCall('dbBulk', 'rooms.objects', objects.map((data) => ({ op: 'insert', data })));
  await dbCall('dbBulk', 'users', users.map((data) => ({ op: 'insert', data })));
  pathFinderFactory.init(nativePathFinder, rooms);
}

async function find(collection, query) {
  return (await dbCall('dbRequest', collection, 'find', [query])).map(stripStored);
}

module.exports = driver;
driver._oracle = { open, find, loadProcessRoom, saved };
