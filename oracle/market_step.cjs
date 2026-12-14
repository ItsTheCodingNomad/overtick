'use strict';

const path = require('path');
process.env.DRIVER_MODULE = path.resolve(__dirname, 'real_driver.cjs');

const driver = require('./real_driver.cjs');
const { open, insert, find, usersById, runGlobal } = driver._oracle;

const engineSrc = path.join(path.dirname(require.resolve('@screeps/engine/package.json')), 'src');
const marketGame = require(path.join(engineSrc, 'game/market'));
const terminalNetwork = require(path.join(engineSrc, 'terminal-network'));
const utils = require(path.join(engineSrc, 'utils'));

// Market scenarios have no terminal nodes; every room in the shard is connected.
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

// Mirrors driver runtime/data.js `market` and runtime.js `intents`.
function buildMarketRuntime(userId, time, users, objects, orders) {
  const all = {};
  for (const order of orders.filter((o) => o.active)) {
    const o = Object.assign({ id: order._id }, order);
    delete o._id;
    all[o.id] = o;
  }
  const runtimeData = {
    time,
    user: users[userId],
    users,
    roomObjects: Object.fromEntries(objects.map((o) => [o._id, o])),
    transactions: { incoming: [], outgoing: [] },
    market: { orders: { all }, myOrders: orders.filter((o) => o.user === userId), history: {} },
    terminalConnectivity: fullGrid,
  };
  const intents = {
    list: {},
    pushByName(id, name, data, maxLen) {
      this.list[id] = this.list[id] || {};
      this.list[id][name] = this.list[id][name] || [];
      if (maxLen && this.list[id][name].length >= maxLen) return false;
      this.list[id][name].push(data);
      return true;
    },
  };
  const market = marketGame.make(runtimeData, intents, { wrapFn: (fn) => fn });
  return { market, intents, runtimeData };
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

async function stepTick(time, tickIntents) {
  const users = await usersById();
  const objects = await find('rooms.objects', {});
  const orders = await find('market.orders', {});
  const codes = [];
  const runtimes = new Map();
  for (const intent of tickIntents) {
    if (!runtimes.has(intent.user)) {
      runtimes.set(intent.user, buildMarketRuntime(intent.user, time, users, objects, orders));
    }
    codes.push(invokeMarketIntent(runtimes.get(intent.user).market, intent));
  }
  for (const [user, rt] of runtimes) {
    const stored = utils.storeIntents(user, rt.intents.list, rt.runtimeData);
    if (stored.global) await insert('users.intents', [{ user, intents: stored.global }]);
  }
  await runGlobal(time);
  return { codes };
}

async function run(input) {
  await open({
    rooms: [],
    objects: input.objects || [],
    users: Object.values(input.users || {}),
    collections: { 'market.orders': input.orders || [] },
    terminalConnectivity: fullGrid,
    idStart: 500000,
  });
  let time = input.time;
  const ticks = [];
  for (const batch of input.tickIntents || []) {
    ticks.push(await stepTick(time, batch));
    time += 1;
  }
  const byId = (a, b) => a._id.localeCompare(b._id);
  return {
    time,
    users: await usersById(),
    objects: (await find('rooms.objects', {})).sort(byId),
    orders: (await find('market.orders', {})).sort(byId),
    transactions: await find('transactions', {}),
    ticks,
  };
}

let buf = '';
process.stdin.setEncoding('utf8');
process.stdin.on('data', (chunk) => {
  buf += chunk;
});
process.stdin.on('end', () => {
  run(JSON.parse(buf)).then(
    (result) => process.stdout.write(JSON.stringify(result), () => process.exit(0)),
    (e) => {
      console.error((e && e.stack) || e);
      process.exit(1);
    },
  );
});
