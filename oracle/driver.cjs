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

function createBulk(collection) {
  const inserted = [];
  const removed = new Set();

  return {
    update(idOrObj, data) {
      const obj =
        typeof idOrObj === 'string' ? collection[idOrObj] : idOrObj;
      if (obj) {
        deepMerge(obj, data);
      }
    },
    inc(idOrObj, key, amount) {
      const obj =
        typeof idOrObj === 'string' ? collection[idOrObj] : idOrObj;
      if (obj) {
        obj[key] = (obj[key] || 0) + amount;
      }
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
      for (const id of removed) {
        delete collection[id];
      }
      for (const obj of inserted) {
        if (!removed.has(obj._id)) {
          collection[obj._id] = obj;
        }
      }
      inserted.length = 0;
      removed.clear();
    },
  };
}

let activeObjects = {};

function setActiveObjects(map) {
  activeObjects = map;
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
    return createBulk(activeObjects);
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
