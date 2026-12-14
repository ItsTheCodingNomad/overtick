'use strict';

// Runs official NPC pretick AI (raid invaders, then the invader core) and prints the merged
// intents per object, in official `processor.js` order and merge semantics.
const path = require('path');
process.env.DRIVER_MODULE = path.resolve(__dirname, 'driver.cjs');

const _ = require('lodash');
const driver = require('./driver.cjs');

const engineSrc = path.join(path.dirname(require.resolve('@screeps/engine/package.json')), 'src');
const invaderPretick = require(path.join(engineSrc, 'processor/intents/creeps/invaders/pretick'));
const corePretick = require(path.join(engineSrc, 'processor/intents/invader-core/pretick'));
const fakeRuntime = require(path.join(engineSrc, 'processor/common/fake-runtime'));

driver.pathFinder.make({ RoomPosition: fakeRuntime.RoomPosition });

const input = JSON.parse(require('fs').readFileSync(0, 'utf8'));
const roomObjects = {};
for (const obj of input.objects) {
  roomObjects[obj._id] = obj;
}
driver._setActiveObjects(roomObjects);

const scope = {
  roomObjects,
  roomTerrain: input.terrain,
  bulk: driver.bulkObjectsWrite(),
  gameTime: input.time,
  roomController: _.find(roomObjects, { type: 'controller' }) || null,
  eventLog: [],
};

const merged = {};
const merge = (intents) => {
  _.forEach(intents, (ii, objId) => {
    merged[objId] = _.assign(ii, merged[objId] || {});
  });
};
for (const obj of Object.values(roomObjects)) {
  if (obj.type === 'creep' && obj.user === '2' && !obj.strongholdId && !obj.spawning) {
    merge(invaderPretick(obj, scope));
  }
}
const core = _.findLast(Object.values(roomObjects), { type: 'invaderCore' });
if (core && core.user) {
  merge(corePretick(core, scope));
}
process.stdout.write(JSON.stringify(merged));
