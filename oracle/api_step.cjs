'use strict';

// One player's tick in the official runtime: `api_probe.js` makes its calls, and what it reports
// comes back with the intents they left.
const path = require('path');
process.env.DRIVER_MODULE = path.resolve(__dirname, 'real_driver.cjs');

const _ = require('lodash');
const driver = require('./real_driver.cjs');

const engineSrc = path.join(path.dirname(require.resolve('@screeps/engine/package.json')), 'src');
const gameMod = require(path.join(engineSrc, 'game/game'));
const probe = require('./api_probe.js');
const { buildGridData, buildTerminalGrid } = require('./common.cjs');

async function main(input) {
  const { roomName, terrain, userId, users } = input;
  await driver._oracle.open({ rooms: [{ room: roomName, terrain }], objects: [], users: [] });
  // `@screeps/driver` runtime/data.js: a user sees the rooms its objects (but flags and sites)
  // stand in or observe, and its own objects anywhere, listed after the others.
  const visible = new Set();
  for (const o of input.objects) {
    if (o.user !== userId || o.type === 'flag' || o.type === 'constructionSite') continue;
    visible.add(o.room);
    if (o.type === 'observer') visible.add(o.observeRoom);
  }
  const [own, others] = _.partition(input.objects, (o) => o.user === userId);
  const seen = [...others.filter((o) => visible.has(o.room)), ...own];
  const runtimeData = {
    time: input.time,
    user: users[userId],
    users,
    rooms: visible.has(roomName) ? { [roomName]: { _id: roomName, status: 'normal' } } : {},
    roomObjects: _.indexBy(seen, '_id'),
    roomTerrain: { [roomName]: terrain },
    staticTerrainData: {
      [roomName]: Uint8Array.from(terrain, (c) => c.charCodeAt(0) - 48),
    },
    flags: [],
    mapGrid: { gridData: buildGridData([{ name: roomName, terrain }]) },
    terminalConnectivity: buildTerminalGrid([roomName], input.objects),
    roomEventLog: {},
    accessibleRooms: JSON.stringify([roomName]),
    roomStatusData: { novice: {}, respawn: {}, closed: {} },
    transactions: { incoming: [], outgoing: [] },
    userPowerCreeps: _.indexBy(input.powerCreeps.filter((pc) => pc.user === userId), '_id'),
    userCodeTimestamp: 1,
    cpu: 100,
    cpuBucket: 10000,
    customObjectPrototypes: [],
  };
  // `@screeps/driver` runtime/runtime.js `intents`: return values and CPU as the driver's.
  const intentCpu = 0.2;
  const freeMethods = { say: true, pull: true };
  const intentsApi = {
    list: Object.create(null),
    cpu: 0,
    set(id, name, data) {
      this.list[id] = this.list[id] || Object.create(null);
      if (!freeMethods[name] && !this.list[id][name]) {
        this.cpu += intentCpu;
      }
      this.list[id][name] = data;
    },
    push(name, data, maxLen) {
      this.list[name] = this.list[name] || [];
      if (maxLen && this.list[name].length >= maxLen) {
        return false;
      }
      this.list[name].push(data);
      this.cpu += intentCpu;
      return true;
    },
    pushByName(id, name, data, maxLen) {
      this.list[id] = this.list[id] || Object.create(null);
      this.list[id][name] = this.list[id][name] || [];
      if (maxLen && this.list[id][name].length >= maxLen) {
        return false;
      }
      this.list[id][name].push(data);
      this.cpu += intentCpu;
      return true;
    },
    remove(id, name) {
      if (this.list[id] && this.list[id][name]) {
        delete this.list[id][name];
        this.cpu -= intentCpu;
        return true;
      }
      return false;
    },
  };
  const memory = { get() { return '{}'; }, set() {} };
  const silentConsole = { log() {}, warn() {}, error() {} };
  const cache = gameMod.init({ RoomVisual: function () {} }, {}, runtimeData, intentsApi, memory,
    silentConsole, [], 1000, () => 0, undefined, (fn) => fn, () => ({}), () => {});
  return { results: probe(cache.globals, input.ops), intents: intentsApi.list };
}

main(JSON.parse(require('fs').readFileSync(0, 'utf8'))).then(
  (out) => process.stdout.write(JSON.stringify(out), () => process.exit(0)),
  (e) => {
    console.error((e && e.stack) || e);
    process.exit(1);
  },
);
