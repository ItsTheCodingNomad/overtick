'use strict';

const path = require('path');
process.env.DRIVER_MODULE = path.resolve(__dirname, 'driver.cjs');

const _ = require('lodash');
const driver = require('./driver.cjs');
const C = driver.constants;

const engineRoot = path.dirname(require.resolve('@screeps/engine/package.json'));
const engineSrc = path.join(engineRoot, 'src');

const gameMod = require(path.join(engineSrc, 'game/game'));
const terminalNetwork = require(path.join(engineSrc, 'terminal-network'));
const creepIntents = require(path.join(engineSrc, 'processor/intents/creeps/intents'));
const towerIntents = require(path.join(engineSrc, 'processor/intents/towers/intents'));
const terminalSend = require(path.join(engineSrc, 'processor/intents/terminal/send'));
const creepTick = require(path.join(engineSrc, 'processor/intents/creeps/tick'));
const ruinTick = require(path.join(engineSrc, 'processor/intents/ruins/tick'));
const nukeTick = require(path.join(engineSrc, 'processor/intents/nukes/tick'));
const nodeRespawn = require(path.join(engineSrc, 'processor/intents/terminal-nodes/respawn'));
const nodeTick = require(path.join(engineSrc, 'processor/intents/terminal-nodes/tick'));
const marketProcessor = require(path.join(engineSrc, 'processor/global-intents/market'));
const movement = require(path.join(engineSrc, 'processor/intents/movement'));

function terrainStringToUint8(terrainStr) {
  const arr = new Uint8Array(2500);
  for (let i = 0; i < 2500; i++) {
    arr[i] = terrainStr.charCodeAt(i) - 48;
  }
  return arr;
}

function buildTerminalGrid(roomsMap, allObjects) {
  const roomNames = Object.keys(roomsMap);
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const name of roomNames) {
    const pos = terminalNetwork.parseRoomName(name);
    if (!pos) continue;
    if (pos.x < minX) minX = pos.x;
    if (pos.y < minY) minY = pos.y;
    if (pos.x > maxX) maxX = pos.x;
    if (pos.y > maxY) maxY = pos.y;
  }
  const activeRooms = [];
  for (const obj of Object.values(allObjects)) {
    if (obj.type === C.STRUCTURE_TERMINAL_NODE && obj.active && obj.hits > 0) {
      activeRooms.push(obj.room);
    }
  }
  return terminalNetwork.buildGrid(activeRooms, {
    x: minX,
    y: minY,
    width: maxX - minX + 1,
    height: maxY - minY + 1,
  });
}

function buildRuntimeForUser(userId, state, grid) {
  const roomsObj = {};
  const roomTerrain = {};
  const staticTerrainData = {};
  for (const [rname, tstr] of Object.entries(state.rooms)) {
    roomsObj[rname] = { _id: rname, status: 'normal' };
    roomTerrain[rname] = tstr;
    staticTerrainData[rname] = terrainStringToUint8(tstr);
  }
  const allActiveOrders = {};
  const myOrders = [];
  for (const order of Object.values(state.orders)) {
    if (order.active) allActiveOrders[order._id] = Object.assign({ id: order._id }, _.cloneDeep(order));
    if (order.user === userId) myOrders.push(Object.assign({ id: order._id }, _.cloneDeep(order)));
  }
  const runtimeData = {
    time: state.time,
    user: state.users[userId] || { _id: userId, username: `u${userId}`, gcl: 0, money: 0, resources: {} },
    users: state.users,
    rooms: roomsObj,
    roomObjects: _.cloneDeep(state.objects),
    roomTerrain,
    staticTerrainData,
    flags: [],
    accessibleRooms: JSON.stringify(Object.keys(state.rooms)),
    roomStatusData: { novice: {}, respawn: {} },
    transactions: { incoming: [], outgoing: [] },
    market: { orders: { all: allActiveOrders }, myOrders, history: {} },
    userPowerCreeps: {},
    userCodeTimestamp: 1,
    cpu: 100,
    cpuBucket: 10000,
    customObjectPrototypes: [],
    terminalConnectivity: grid,
  };

  const recorded = {};
  const intentsApi = {
    list: recorded,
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
  return { Game: cache.globals.Game, recorded };
}

function invokeRoomIntent(Game, intent) {
  const actor = Game.getObjectById(intent.actor);
  if (!actor) return C.ERR_NOT_FOUND;
  const p = intent.payload || {};
  switch (intent.method) {
    case 'attack':
      return actor.attack(Game.getObjectById(p.target));
    case 'repair':
      return actor.repair(Game.getObjectById(p.target));
    case 'dismantle':
      return actor.dismantle(Game.getObjectById(p.target));
    case 'send':
      return actor.send(p.resourceType, p.amount, p.targetRoomName);
    default:
      throw new Error(`Unsupported room method: ${intent.method}`);
  }
}

function invokeGlobalIntent(Game, intent) {
  const p = intent.payload || {};
  switch (intent.method) {
    case 'deal':
      return Game.market.deal(p.orderId, p.amount, p.targetRoomName);
    default:
      throw new Error(`Unsupported global method: ${intent.method}`);
  }
}

function stepTick(state, tickSpec) {
  const grid = buildTerminalGrid(state.rooms, state.objects);
  const queries = tickSpec.queries || {};
  const anyUser = Object.keys(state.users)[0] || 'u10';

  const queryRt = buildRuntimeForUser(anyUser, state, grid);
  const connectionResults = (queries.connections || []).map(([r1, r2]) =>
    queryRt.Game.map.hasTerminalConnection(r1, r2),
  );
  const nodeActiveSnapshot = {};
  for (const obj of Object.values(state.objects)) {
    if (obj.type === C.STRUCTURE_TERMINAL_NODE) {
      const wrapped = queryRt.Game.getObjectById(obj._id);
      nodeActiveSnapshot[obj._id] = wrapped ? wrapped.isActive() : null;
    }
  }
  const ordersForResults = (queries.ordersFor || []).map((q) => {
    const rt = buildRuntimeForUser(q.user || anyUser, state, grid);
    return rt.Game.market.getAllOrders(null, q.roomName).map((o) => o.id).sort();
  });

  // Collect room + global intents per user
  const userSet = new Set();
  const roomIntentsSpec = tickSpec.roomIntents || {};
  for (const list of Object.values(roomIntentsSpec)) {
    for (const item of list) userSet.add(item.user);
  }
  const globalIntentsSpec = tickSpec.globalIntents || [];
  for (const item of globalIntentsSpec) userSet.add(item.user);

  const runtimes = new Map();
  for (const u of userSet) {
    runtimes.set(u, buildRuntimeForUser(u, state, grid));
  }

  const roomCodes = {};
  for (const [rname, list] of Object.entries(roomIntentsSpec)) {
    roomCodes[rname] = list.map((item) => invokeRoomIntent(runtimes.get(item.user).Game, item));
  }
  const globalCodes = globalIntentsSpec.map((item) =>
    invokeGlobalIntent(runtimes.get(item.user).Game, item),
  );

  // Process each room
  for (const [rname, tstr] of Object.entries(state.rooms)) {
    const roomObjects = {};
    const preTickNodes = [];
    let hasNodeRuin = false;
    for (const obj of Object.values(state.objects)) {
      if (obj.room === rname) {
        roomObjects[obj._id] = obj;
        if (obj.type === C.STRUCTURE_TERMINAL_NODE) preTickNodes.push(obj);
        if (obj.type === 'ruin' && obj.structure && obj.structure.type === C.STRUCTURE_TERMINAL_NODE) {
          hasNodeRuin = true;
        }
      }
    }

    driver._setActiveObjects(state.objects);
    const bulk = driver._createBulk(state.objects);
    const bulkUsers = driver._createBulk(state.users);
    const eventLog = [];
    const scope = {
      roomObjects,
      roomTerrain: tstr,
      roomInfo: {},
      gameTime: state.time,
      roomController: Object.values(roomObjects).find((o) => o.type === 'controller') || null,
      bulk,
      bulkUsers,
      stats: driver.getRoomStatsUpdater(rname),
      eventLog,
    };

    if (state.terminalNodesEnabled && !preTickNodes.length && !hasNodeRuin) {
      nodeRespawn(rname, scope);
    }

    movement.init(roomObjects, tstr);

    for (const [, rt] of runtimes.entries()) {
      for (const [objId, objIntents] of Object.entries(rt.recorded)) {
        if (objId === 'global' || objId === 'room') continue;
        const obj = roomObjects[objId];
        if (!obj) continue;
        if (obj.type === 'creep') {
          creepIntents(obj, objIntents, scope);
        } else if (obj.type === 'tower') {
          towerIntents(obj, objIntents, scope);
        } else if (obj.type === 'terminal' && objIntents.send) {
          terminalSend(obj, objIntents.send, scope);
        }
      }
    }

    for (const obj of Object.values(roomObjects)) {
      if (obj.type === 'creep') creepTick(obj, scope);
      if (obj.type === 'ruin') ruinTick(obj, scope);
      if (obj.type === 'nuke') nukeTick(obj, scope);
    }

    for (const node of preTickNodes) {
      if (roomObjects[node._id]) {
        nodeTick(node, scope);
      }
    }

    bulk.execute();
    bulkUsers.execute();
  }

  // Global market + terminal sends using tick-start terminalConnectivity grid
  const userIntents = [];
  for (const [u, rt] of runtimes.entries()) {
    if (rt.recorded.global) {
      userIntents.push({ user: u, intents: rt.recorded.global });
    }
  }
  const bulkObjects = driver._createBulk(state.objects);
  const bulkUsers = driver._createBulk(state.users);
  const bulkMarketOrders = driver._createBulk(state.orders);
  const bulkMarketIntershardOrders = driver._createBulk({});
  const bulkTransactions = driver._createBulk({});
  const bulkUsersMoney = driver._createBulk({});
  const bulkUsersResources = driver._createBulk({});

  marketProcessor({
    orders: Object.values(state.orders),
    userIntents,
    usersById: state.users,
    gameTime: state.time,
    roomObjectsByType: _.groupBy(Object.values(state.objects), 'type'),
    bulkObjects,
    bulkUsers,
    bulkTransactions,
    bulkUsersMoney,
    bulkUsersResources,
    bulkMarketOrders,
    bulkMarketIntershardOrders,
    terminalConnectivity: grid,
  });

  bulkObjects.execute();
  bulkUsers.execute();
  bulkMarketOrders.execute();

  state.time += 1;
  return {
    connections: connectionResults,
    nodeActive: nodeActiveSnapshot,
    ordersFor: ordersForResults,
    roomCodes,
    globalCodes,
  };
}

function run(input) {
  driver._resetIdCounter(600000);
  const objects = {};
  for (const o of input.objects || []) {
    objects[o._id] = _.cloneDeep(o);
  }
  const orders = {};
  for (const o of input.orders || []) {
    orders[o._id] = _.cloneDeep(o);
  }
  const state = {
    time: input.time,
    terminalNodesEnabled: !!input.terminalNodesEnabled,
    rooms: _.cloneDeep(input.rooms || {}),
    users: _.cloneDeep(input.users || {}),
    objects,
    orders,
  };

  const ticks = [];
  for (const spec of input.ticks || []) {
    ticks.push(stepTick(state, spec));
  }

  // Validate any requested positions against official @screeps/common/lib/terminal-nodes.js
  const posChecks = (input.posChecks || []).map((chk) => {
    const tstr = state.rooms[chk.room];
    const roomObjs = Object.values(state.objects).filter((o) => o.room === chk.room);
    const blockers = driver.terminalNodes.getBlockerPositions(roomObjs);
    const valid =
      chk.x >= 1 &&
      chk.x <= 48 &&
      chk.y >= 1 &&
      chk.y <= 48 &&
      (tstr.charCodeAt(chk.y * 50 + chk.x) - 48 & C.TERRAIN_MASK_WALL) !== 0 &&
      (() => {
        let open = false;
        for (let dx = -1; dx <= 1 && !open; dx++) {
          for (let dy = -1; dy <= 1; dy++) {
            if ((dx || dy) && (tstr.charCodeAt((chk.y + dy) * 50 + (chk.x + dx)) - 48 & C.TERRAIN_MASK_WALL) === 0) {
              open = true;
              break;
            }
          }
        }
        return open;
      })() &&
      blockers.every((b) => Math.max(Math.abs(b.x - chk.x), Math.abs(b.y - chk.y)) >= 3);
    return valid;
  });

  return {
    time: state.time,
    users: state.users,
    objects: Object.values(state.objects).sort((a, b) => a._id.localeCompare(b._id)),
    orders: Object.values(state.orders).sort((a, b) => a._id.localeCompare(b._id)),
    ticks,
    posChecks,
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
