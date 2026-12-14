'use strict';

// Runs one official `processRoom` with no player intents and prints the invader pretick
// intents (raid invaders, then the invader core) as processor.js merged them.
const path = require('path');
process.env.DRIVER_MODULE = path.resolve(__dirname, 'real_driver.cjs');

const { open, runRoom } = require('./real_driver.cjs')._oracle;

async function run(input) {
  const room = input.objects[0].room;
  await open({
    rooms: [{ room, terrain: input.terrain }],
    objects: input.objects,
    users: [...new Set(input.objects.map((o) => o.user).filter(Boolean))].map((_id) => ({ _id })),
  });
  // processRoom merges pretick intents into these very `objects` maps.
  const invader = {};
  await runRoom(room, input.time, { 2: invader });
  return invader;
}

run(JSON.parse(require('fs').readFileSync(0, 'utf8'))).then(
  (out) => process.stdout.write(JSON.stringify(out), () => process.exit(0)),
  (e) => {
    console.error((e && e.stack) || e);
    process.exit(1);
  },
);
