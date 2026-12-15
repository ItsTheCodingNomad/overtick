'use strict';

// One search by the official native PathFinder. Options arrive already clamped, as
// `@screeps/driver/lib/path-finder.js` passes them; positions are its world coordinates.
const factory = require('@screeps/driver/lib/path-finder.js');
const mod = require('@screeps/driver/native/build/Release/native.node');

const input = JSON.parse(require('fs').readFileSync(0, 'utf8'));
factory.init(mod, input.rooms);

const calls = [];
const cb = input.callbacks === null ? undefined : (xx, yy) => {
  calls.push([xx, yy]);
  const decision = input.callbacks[`${xx},${yy}`];
  if (decision === false) {
    return false;
  }
  if (decision) {
    const bits = new Uint8Array(2500);
    for (const [x, y, cost] of decision) {
      bits[x * 50 + y] = cost;
    }
    return bits;
  }
  return undefined;
};

const o = input.opts;
let out;
try {
  const ret = mod.search(input.origin, input.goals, cb, o.plainCost, o.swampCost, o.maxRooms,
    o.maxOps, o.maxCost, o.flee, o.heuristicWeight);
  if (ret === undefined) {
    out = { path: [], ops: 0, cost: 0, incomplete: false };
  } else if (ret === -1) {
    out = { path: [], ops: 0, cost: 0, incomplete: true };
  } else {
    out = { path: ret.path.reverse(), ops: ret.ops, cost: ret.cost, incomplete: ret.incomplete };
  }
} catch (e) {
  out = { error: e.message };
}
out.calls = calls;
process.stdout.write(JSON.stringify(out));
