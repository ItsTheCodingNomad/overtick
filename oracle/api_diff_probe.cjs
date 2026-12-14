'use strict';

const fs = require('fs');
const path = require('path');
process.env.DRIVER_MODULE = path.resolve(__dirname, 'real_driver.cjs');

const _ = require('lodash');
const engineRoot = path.dirname(require.resolve('@screeps/engine/package.json'));
const engineSrc = path.join(engineRoot, 'src');
const gameMod = require(path.join(engineSrc, 'game/game'));
const utils = require(path.join(engineSrc, 'utils'));
const { open } = require('./real_driver.cjs')._oracle;

function terrainStringToUint8(terrainStr) {
  const arr = new Uint8Array(2500);
  for (let i = 0; i < 2500; i++) arr[i] = terrainStr.charCodeAt(i) - 48;
  return arr;
}

function normalizeUndefinedToNull(val) {
  if (val === undefined) return null;
  if (val === null || typeof val !== 'object') return val;
  if (Array.isArray(val)) return val.map(normalizeUndefinedToNull);
  const out = {};
  for (const k of Object.keys(val)) {
    out[k] = normalizeUndefinedToNull(val[k]);
  }
  return out;
}

// Port of driver runtime/mapgrid.js `_buildGridData`: plain edge tiles per side.
function buildGridData(rooms) {
  const sides = { t: [0, 0, 1, 0], r: [49, 0, 0, 1], b: [0, 49, 1, 0], l: [0, 0, 0, 1] };
  const gridData = {};
  for (const room of rooms) {
    const data = {};
    for (const [side, [sx, sy, dx, dy]] of Object.entries(sides)) {
      let exits = 0;
      for (let i = 0; i < 50; i++) if (room.terrain[(sy + dy * i) * 50 + sx + dx * i] === '0') exits++;
      if (exits > 0) data[side] = exits;
    }
    const [x, y] = utils.roomNameToXY(room.name);
    gridData[`${x},${y}`] = data;
  }
  return gridData;
}

function runGetDiff(req) {
  const raw = utils.getDiff(req.prev, req.next);
  return normalizeUndefinedToNull(raw);
}

async function runGameApi(req) {
  const roomName = req.roomName;
  const userId = req.userId;
  const allRooms = [{ name: roomName, terrain: req.terrain }, ...(req.extraRooms || [])];
  await open({ rooms: allRooms.map((r) => ({ room: r.name, terrain: r.terrain })), objects: [], users: [] });
  const byRoom = (f) => Object.fromEntries(allRooms.map((r) => [r.name, f(r)]));
  const runtimeData = {
    time: req.time,
    user: req.users[userId],
    users: req.users,
    rooms: byRoom((r) => ({ _id: r.name, status: 'normal' })),
    roomObjects: _.cloneDeep(req.roomObjects),
    roomTerrain: byRoom((r) => r.terrain),
    staticTerrainData: byRoom((r) => terrainStringToUint8(r.terrain)),
    flags: req.flags || [],
    mapGrid: { gridData: buildGridData(allRooms) },
    accessibleRooms: JSON.stringify(allRooms.map((r) => r.name)),
    roomStatusData: { novice: {}, respawn: {} },
    transactions: { incoming: [], outgoing: [] },
    userPowerCreeps: req.userPowerCreeps || {},
    userCodeTimestamp: 1,
    cpu: 100,
    cpuBucket: 10000,
    customObjectPrototypes: [],
  };
  const intentsApi = {
    set() {},
    push() {},
    pushByName() {},
    remove() {},
    cpu: 0,
  };
  const globals = { RoomVisual: function () {} };
  const memory = { get() { return '{}'; }, set() {} };
  const silentConsole = { log() {}, warn() {}, error() {} };
  const cache = gameMod.init(
    globals,
    {},
    runtimeData,
    intentsApi,
    memory,
    undefined,
    undefined,
    undefined,
    undefined,
    silentConsole,
    undefined,
  );
  // Expose all official globals (`Game`, constants, prototypes, `_`) to the probe function.
  const keys = Object.keys(globals);
  const vals = keys.map((k) => globals[k]);
  const fn = new Function(...keys, `return (${req.probeFn})();`);
  const result = fn(...vals);
  void cache;
  return result;
}

const input = JSON.parse(fs.readFileSync(0, 'utf8'));
Promise.resolve(input.mode === 'get_diff' ? runGetDiff(input) : runGameApi(input)).then(
  (output) => process.stdout.write(JSON.stringify(output), () => process.exit(0)),
  (e) => {
    console.error((e && e.stack) || e);
    process.exit(1);
  },
);
