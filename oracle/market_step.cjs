'use strict';

const path = require('path');
process.env.DRIVER_MODULE = path.resolve(__dirname, 'driver.cjs');

const _ = require('lodash');
const driver = require('./driver.cjs');
const C = driver.constants;

const engineRoot = path.dirname(require.resolve('@screeps/engine/package.json'));
const engineSrc = path.join(engineRoot, 'src');

const marketGame = require(path.join(engineSrc, 'game/market'));
const marketProcessor = require(path.join(engineSrc, 'processor/global-intents/market'));
const terminalNetwork = require(path.join(engineSrc, 'terminal-network'));

function buildFullGrid() {
  const rooms = [];
  for (let x = -10; x < 10; x++) {
    for (let y = -10; y < 10; y++) {
      const rx = x < 0 ? `W${-x - 1}` : `E${x}`;
      const ry = y < 0 ? `N${-y - 1}` : `S${y}`;
      rooms.push(`${rx}${ry}`);
    }
  }
  return terminalNetwork.buildGrid(rooms, { x: -10, y: -10, width: 20, height: 20 });
}

const fullGrid = buildFullGrid();

function buildMarketRuntime(userId, state) {
  const allActive = {};
  const myOrders = [];
  for (const order of Object.values(state.orders)) {
    if (order.active) {
      allActive[order._id] = _.cloneDeep(order);
    }
    if (order.user === userId) {
      myOrders.push(_.cloneDeep(order));
    }
  }
  const runtimeData = {
    time: state.time,
    user: state.users[userId] || { _id: userId, username: `u${userId}`, money: 0, resources: {} },
    users: state.users,
    roomObjects: _.cloneDeep(state.objects),
    transactions: { incoming: [], outgoing: [] },
    market: {
      orders: { all: allActive },
      myOrders,
      history: {},
    },
    terminalConnectivity: fullGrid,
  };
  const list = {};
  const intentsApi = {
    list,
    pushByName(id, name, data, maxLen) {
      list[id] = list[id] || {};
      list[id][name] = list[id][name] || [];
      if (maxLen && list[id][name].length >= maxLen) return false;
      list[id][name].push(data);
      return true;
    },
  };
  const register = { wrapFn: (fn) => fn };
  const market = marketGame.make(runtimeData, intentsApi, register);
  return { market, list };
}

function invokeMarketIntent(market, intent) {
  const p = intent.payload || {};
  switch (intent.method) {
    case 'createOrder':
      return market.createOrder(p.type, p.resourceType, p.price, p.totalAmount, p.roomName);
    case 'cancelOrder':
      return market.cancelOrder(p.orderId);
    case 'changeOrderPrice':
      return market.changeOrderPrice(p.orderId, p.newPrice);
    case 'extendOrder':
      return market.extendOrder(p.orderId, p.addAmount);
    case 'deal':
      return market.deal(p.orderId, p.amount, p.targetRoomName);
    default:
      throw new Error(`Unsupported market method: ${intent.method}`);
  }
}

function scaleStoredIntents(rawIntents) {
  const out = _.cloneDeep(rawIntents || {});
  if (out.createOrder) {
    for (const i of out.createOrder) {
      i.price = Math.round(i.price * 1000);
    }
  }
  if (out.changeOrderPrice) {
    for (const i of out.changeOrderPrice) {
      i.newPrice = Math.round(i.newPrice * 1000);
    }
  }
  return out;
}

function stepTick(state, tickIntents) {
  const intentsByUser = new Map();
  for (let i = 0; i < tickIntents.length; i++) {
    const u = tickIntents[i].user;
    if (!intentsByUser.has(u)) intentsByUser.set(u, []);
    intentsByUser.get(u).push({ idx: i, intent: tickIntents[i] });
  }

  const codes = new Array(tickIntents.length);
  const userIntents = [];

  for (const [user, list] of intentsByUser.entries()) {
    const rt = buildMarketRuntime(user, state);
    for (const { idx, intent } of list) {
      codes[idx] = invokeMarketIntent(rt.market, intent);
    }
    if (rt.list.global) {
      userIntents.push({ user, intents: scaleStoredIntents(rt.list.global) });
    }
  }

  const bulkObjects = driver._createBulk(state.objects);
  const bulkUsers = driver._createBulk(state.users);
  const bulkMarketOrders = driver._createBulk(state.orders);
  const bulkMarketIntershardOrders = driver._createBulk({});
  const transactions = {};
  const bulkTransactions = driver._createBulk(transactions);
  const bulkUsersMoney = driver._createBulk({});
  const bulkUsersResources = driver._createBulk({});

  const ordersArr = Object.values(state.orders);
  const roomObjectsByType = _.groupBy(Object.values(state.objects), 'type');

  marketProcessor({
    orders: ordersArr,
    userIntents,
    usersById: state.users,
    gameTime: state.time,
    roomObjectsByType,
    bulkObjects,
    bulkUsers,
    bulkTransactions,
    bulkUsersMoney,
    bulkUsersResources,
    bulkMarketOrders,
    bulkMarketIntershardOrders,
    terminalConnectivity: fullGrid,
  });

  bulkObjects.execute();
  bulkUsers.execute();
  bulkMarketOrders.execute();
  bulkTransactions.execute();

  for (const o of Object.values(state.orders)) {
    delete o._skip;
    delete o._cancelled;
  }

  state.transactions.push(...Object.values(transactions));
  state.time += 1;
  return { codes };
}

function run(input) {
  driver._resetIdCounter(500000);
  const objects = {};
  for (const o of input.objects || []) {
    objects[o._id] = _.cloneDeep(o);
  }
  const orders = {};
  for (const o of input.orders || []) {
    orders[o._id] = _.cloneDeep(o);
  }
  const users = _.cloneDeep(input.users || {});
  const state = {
    time: input.time,
    objects,
    orders,
    users,
    transactions: [],
  };

  const ticks = [];
  for (const batch of input.tickIntents || []) {
    ticks.push(stepTick(state, batch));
  }

  return {
    time: state.time,
    users: state.users,
    objects: Object.values(state.objects).sort((a, b) => a._id.localeCompare(b._id)),
    orders: Object.values(state.orders).sort((a, b) => a._id.localeCompare(b._id)),
    transactions: state.transactions,
    ticks,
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
