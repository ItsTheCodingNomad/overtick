'use strict';

// The options `@screeps/driver/lib/path-finder.js` hands the native search, one line per input
// line of `plainCost swampCost flee maxOps maxRooms maxCost heuristicWeight range` (`-`: left out).
const factory = require('@screeps/driver/lib/path-finder.js');

let got;
const pf = factory.create({ search: (...args) => { got = args; } });
pf.make({ RoomPosition: class {} });

const out = [];
for (const line of require('fs').readFileSync(0, 'utf8').split('\n').filter(Boolean)) {
  const v = line.split(' ').map((t) => (t === '-' ? undefined : t === 'true' || t === 'false' ? t === 'true' : Number(t)));
  const at = { x: 1, y: 1, roomName: 'W1N1' };
  pf.search(at, { pos: at, range: v[7] }, {
    plainCost: v[0], swampCost: v[1], flee: v[2], maxOps: v[3], maxRooms: v[4], maxCost: v[5], heuristicWeight: v[6],
  });
  const [, goals, , plain, swamp, rooms, ops, cost, flee, weight] = got;
  out.push([plain, swamp, flee, ops, rooms, cost, weight, goals[0].range].join(' '));
}
process.stdout.write(out.join('\n'));
