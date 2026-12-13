'use strict';

const EventEmitter = require('events');
const constants = require('@screeps/common/lib/constants');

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

module.exports = {
  constants,
  config: new EventEmitter(),
  pathFinder: { make() {} },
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
  _resetIdCounter: resetIdCounter,
  _setActiveObjects: setActiveObjects,
};
