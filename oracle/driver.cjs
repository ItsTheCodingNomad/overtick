'use strict';

const EventEmitter = require('events');
const constants = require('@screeps/common/lib/constants');
const terminalNodes = require('@screeps/common/lib/terminal-nodes');

let nextIdCounter = 1;

function resetIdCounter(start = 1) {
  nextIdCounter = start;
}

function allocId() {
  const hex = nextIdCounter.toString(16).padStart(24, '0');
  nextIdCounter += 1;
  return hex;
}

function deepMerge(target, patch) {
  for (const [k, v] of Object.entries(patch)) {
    if (
      v !== null &&
      typeof v === 'object' &&
      !Array.isArray(v) &&
      target[k] !== null &&
      typeof target[k] === 'object' &&
      !Array.isArray(target[k])
    ) {
      deepMerge(target[k], v);
    } else {
      target[k] = v;
    }
  }
}

// Mirrors `@screeps/driver/lib/bulk.js`: only an object reference is updated in memory; every
// write reaches the store (`db`, or `collection` when there is none) only at `execute()`.
function createBulk(collection, db = null) {
  const store = db || collection;
  const inserted = [];
  const removed = new Set();
  const ops = [];

  return {
    update(idOrObj, data) {
      if (typeof idOrObj === 'string') {
        ops.push([idOrObj, (target) => deepMerge(target, data)]);
        return;
      }
      deepMerge(idOrObj, data);
      if (db) {
        const set = {};
        for (const k of Object.keys(data)) set[k] = cloneValue(idOrObj[k]);
        ops.push([idOrObj._id, (target) => Object.assign(target, set)]);
      }
    },
    inc(idOrObj, key, amount) {
      if (typeof idOrObj !== 'string') {
        idOrObj[key] = (idOrObj[key] || 0) + amount;
        if (!db) return;
      }
      const id = typeof idOrObj === 'string' ? idOrObj : idOrObj._id;
      ops.push([id, (target) => { target[key] = (target[key] || 0) + amount; }]);
    },
    insert(obj) {
      const id = obj._id || allocId();
      obj._id = id;
      inserted.push(obj);
      return id;
    },
    remove(id) {
      removed.add(id);
    },
    execute() {
      for (const [id, apply] of ops) {
        if (store[id]) apply(store[id]);
      }
      ops.length = 0;
      for (const id of removed) {
        delete collection[id];
        delete store[id];
      }
      for (const obj of inserted) {
        if (!removed.has(obj._id)) {
          collection[obj._id] = obj;
          store[obj._id] = obj;
        }
      }
      inserted.length = 0;
      removed.clear();
    },
  };
}

function cloneValue(v) {
  return v !== null && typeof v === 'object' ? JSON.parse(JSON.stringify(v)) : v;
}

let activeObjects = {};
let activeDb = null;

function setActiveObjects(map, db = null) {
  activeObjects = map;
  activeDb = db;
}

let PathRoomPosition = null;

module.exports = {
  constants,
  terminalNodes,
  strongholds: { templates: {}, coreRewards: {}, coreAmounts: {}, coreDensities: [] },
  config: new EventEmitter(),
  pathFinder: {
    make(runtime) {
      if (runtime && runtime.RoomPosition) {
        PathRoomPosition = runtime.RoomPosition;
      }
    },
    search(origin, goal, opts) {
      const makePos = (x, y, r) =>
        PathRoomPosition ? new PathRoomPosition(x, y, r) : { x, y, roomName: r };
      const goals = Array.isArray(goal) ? goal : [goal];
      if (!goals.length) return { path: [], ops: 0, cost: 0, incomplete: true };
      const g = goals[0].pos || goals[0];
      const range = goals[0].range || 0;
      const dx = Math.sign(g.x - origin.x);
      const dy = Math.sign(g.y - origin.y);
      if (opts && opts.flee) {
        const nx = Math.max(0, Math.min(49, origin.x - (dx || 1)));
        const ny = Math.max(0, Math.min(49, origin.y - dy));
        return { path: [makePos(nx, ny, origin.roomName)], ops: 1, cost: 1, incomplete: false };
      }
      if (Math.max(Math.abs(g.x - origin.x), Math.abs(g.y - origin.y)) <= range) {
        return { path: [], ops: 0, cost: 0, incomplete: false };
      }
      const path = [];
      let cx = origin.x;
      let cy = origin.y;
      for (let i = 0; i < 50; i++) {
        if (Math.max(Math.abs(g.x - cx), Math.abs(g.y - cy)) <= range) break;
        cx += Math.sign(g.x - cx);
        cy += Math.sign(g.y - cy);
        path.push(makePos(cx, cy, origin.roomName));
      }
      return { path, ops: path.length, cost: path.length, incomplete: false };
    },
  },
  bulkObjectsWrite() {
    return createBulk(activeObjects, activeDb);
  },
  bulkUsersWrite() {
    return createBulk({});
  },
  bulkFlagsWrite() {
    return createBulk({});
  },
  bulkUsersPowerCreeps() {
    return createBulk({});
  },
  getRoomStatsUpdater() {
    return { inc() {}, merge() {} };
  },
  sendNotification() {},
  addRoomToUser() {},
  removeRoomFromUser() {},
  clearMarketIntents() {},
  _createBulk: createBulk,
  _resetIdCounter: resetIdCounter,
  _setActiveObjects: setActiveObjects,
};
