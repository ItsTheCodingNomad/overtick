'use strict';

// Runs a list of player API calls against the globals `g` of one runtime and reports what
// each returned. Shared verbatim by the official runtime (api_step.cjs) and overtick's V8
// runtime, so neither side can differ in how a call is made or a result written down.
module.exports = function probe(g, ops) {
  const isPos = (v) => v instanceof g.RoomPosition;
  const isRoomObject = (v) => v instanceof g.RoomObject;
  const posKey = (p) => `$pos:${p.x},${p.y},${p.roomName}`;

  function ser(v, depth) {
    if (v === undefined) return '$undefined';
    if (v === null || typeof v === 'boolean' || typeof v === 'string') return v;
    if (typeof v === 'number') return Number.isFinite(v) ? v : `$${v}`;
    if (typeof v === 'function') return '$function';
    if (isPos(v)) return posKey(v);
    if (isRoomObject(v) && depth > 0) return `$obj:${v.id || v.name}`;
    if (depth > 4) return '$deep';
    if (Array.isArray(v)) return v.map((x) => ser(x, depth + 1));
    if (isRoomObject(v)) return props(v);
    // A key holding `undefined` reads like a missing one; only `in` tells them apart.
    const out = {};
    for (const k of Object.keys(v).sort()) if (v[k] !== undefined) out[k] = ser(v[k], depth + 1);
    return out;
  }

  // Every property a script can read, own or inherited, but for methods and internals.
  function props(obj) {
    const keys = new Set();
    for (let o = obj; o && o !== Object.prototype; o = Object.getPrototypeOf(o)) {
      for (const k of Object.getOwnPropertyNames(o)) {
        if (k === 'constructor' || k.startsWith('_')) continue;
        const d = Object.getOwnPropertyDescriptor(o, k);
        if (d && !d.get && typeof d.value === 'function') continue;
        keys.add(k);
      }
    }
    const out = {};
    for (const k of [...keys].sort()) {
      const v = attempt(() => ser(obj[k], 1));
      if (v !== '$undefined') out[k] = v;
    }
    return out;
  }

  // Engine and V8 error messages cannot match word for word; that a call threw must.
  function attempt(f) {
    try {
      return f();
    } catch (e) {
      return '$throw';
    }
  }

  function arg(a) {
    if (Array.isArray(a)) return a.map(arg);
    if (a && typeof a === 'object') {
      if ('$id' in a) return g.Game.getObjectById(a.$id);
      if ('$pos' in a) return new g.RoomPosition(a.$pos[0], a.$pos[1], a.$pos[2]);
      if ('$const' in a) return g[a.$const];
      if ('$undefined' in a) return undefined;
      const out = {};
      for (const k of Object.keys(a)) out[k] = arg(a[k]);
      return out;
    }
    return a;
  }

  const room = () => g.Game.rooms[ops.room];
  const run = {
    props: ([id]) => {
      const o = g.Game.getObjectById(id);
      return o ? props(o) : ser(o, 0);
    },
    call: ([id, method, args]) => {
      const names = method.split('.');
      const last = names.pop();
      const o = names.reduce((x, k) => x && x[k], g.Game.getObjectById(id));
      return o ? o[last](...arg(args)) : '$missing';
    },
    room: ([method, args]) => room()[method](...arg(args)),
    pos: ([x, y, method, args]) => new g.RoomPosition(x, y, ops.room)[method](...arg(args)),
    map: ([method, args]) => g.Game.map[method](...arg(args)),
    game: ([path]) => path.split('.').reduce((o, k) => o[k], g.Game),
    // `Reflect.set` reports what a sloppy-mode assignment would silently do.
    memory: ([key, value]) => {
      const set = key === '=' ? Reflect.set(g, 'Memory', value) : Reflect.set(g.Memory, key, value);
      return { set, memory: g.Memory, saved: g.RawMemory._parsed };
    },
  };
  return ops.steps.map(([kind, ...rest]) => attempt(() => ser(run[kind](rest), 1)));
};
