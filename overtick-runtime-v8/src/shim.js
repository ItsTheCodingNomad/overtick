'use strict';

// Official Screeps global constants
const CONSTANTS = {
  OK: 0,
  ERR_NOT_OWNER: -1,
  ERR_NO_PATH: -2,
  ERR_NAME_EXISTS: -3,
  ERR_BUSY: -4,
  ERR_NOT_FOUND: -5,
  ERR_NOT_ENOUGH_ENERGY: -6,
  ERR_NOT_ENOUGH_RESOURCES: -6,
  ERR_INVALID_TARGET: -7,
  ERR_FULL: -8,
  ERR_NOT_IN_RANGE: -9,
  ERR_INVALID_ARGS: -10,
  ERR_TIRED: -11,
  ERR_NO_BODYPART: -12,
  ERR_RCL_NOT_ENOUGH: -14,
  ERR_GCL_NOT_ENOUGH: -15,

  TOP: 1,
  TOP_RIGHT: 2,
  RIGHT: 3,
  BOTTOM_RIGHT: 4,
  BOTTOM: 5,
  BOTTOM_LEFT: 6,
  LEFT: 7,
  TOP_LEFT: 8,

  MOVE: 'move',
  WORK: 'work',
  CARRY: 'carry',
  ATTACK: 'attack',
  RANGED_ATTACK: 'ranged_attack',
  TOUGH: 'tough',
  HEAL: 'heal',
  CLAIM: 'claim',

  RESOURCE_ENERGY: 'energy',
  RESOURCE_POWER: 'power',
  RESOURCE_GHODIUM: 'G',

  STRUCTURE_SPAWN: 'spawn',
  STRUCTURE_EXTENSION: 'extension',
  STRUCTURE_ROAD: 'road',
  STRUCTURE_WALL: 'constructedWall',
  STRUCTURE_RAMPART: 'rampart',
  STRUCTURE_LINK: 'link',
  STRUCTURE_STORAGE: 'storage',
  STRUCTURE_TOWER: 'tower',
  STRUCTURE_OBSERVER: 'observer',
  STRUCTURE_POWER_SPAWN: 'powerSpawn',
  STRUCTURE_EXTRACTOR: 'extractor',
  STRUCTURE_LAB: 'lab',
  STRUCTURE_TERMINAL: 'terminal',
  STRUCTURE_CONTAINER: 'container',
  STRUCTURE_NUKER: 'nuker',
  STRUCTURE_FACTORY: 'factory',
  STRUCTURE_CONTROLLER: 'controller',

  FIND_SOURCES: 105,
  FIND_SOURCES_ACTIVE: 104,
  FIND_CREEPS: 101,
  FIND_MY_CREEPS: 102,
  FIND_HOSTILE_CREEPS: 103,
  FIND_STRUCTURES: 107,
  FIND_MY_STRUCTURES: 108,
  FIND_HOSTILE_STRUCTURES: 109,
  FIND_CONSTRUCTION_SITES: 111,
  FIND_MY_CONSTRUCTION_SITES: 114,
  FIND_MY_SPAWNS: 112,
  FIND_DROPPED_RESOURCES: 106,
  FIND_MINERALS: 116,
  FIND_TOMBSTONES: 118,
  FIND_RUINS: 123,
  FIND_NUKES: 117,
};
Object.assign(globalThis, CONSTANTS);

const BODY_TO_ENUM = {
  move: 'move',
  work: 'work',
  carry: 'carry',
  attack: 'attack',
  ranged_attack: 'ranged_attack',
  tough: 'tough',
  heal: 'heal',
  claim: 'claim',
};

const DIR_TO_ENUM = {
  1: 'Top',
  2: 'TopRight',
  3: 'Right',
  4: 'BottomRight',
  5: 'Bottom',
  6: 'BottomLeft',
  7: 'Left',
  8: 'TopLeft',
};

const STRUCT_TO_ENUM = {
  spawn: 'spawn',
  extension: 'extension',
  road: 'road',
  constructedWall: 'constructedWall',
  rampart: 'rampart',
  link: 'link',
  storage: 'storage',
  tower: 'tower',
  observer: 'observer',
  powerSpawn: 'powerSpawn',
  extractor: 'extractor',
  lab: 'lab',
  terminal: 'terminal',
  container: 'container',
  nuker: 'nuker',
  factory: 'factory',
};

function submitIntent(roomName, intentObj) {
  return __overtick_submit_intent(roomName, JSON.stringify(intentObj));
}

function encodePos(x, y) {
  return y * 50 + x;
}

class RoomPosition {
  constructor(x, y, roomName) {
    this.x = x;
    this.y = y;
    this.roomName = roomName;
  }
  getRangeTo(target) {
    const p = target && target.pos ? target.pos : target;
    if (!p || p.roomName !== this.roomName) return Infinity;
    return Math.max(Math.abs(this.x - p.x), Math.abs(this.y - p.y));
  }
  inRangeTo(target, range) {
    return this.getRangeTo(target) <= range;
  }
  isNearTo(target) {
    return this.getRangeTo(target) <= 1;
  }
  isEqualTo(target) {
    const p = target && target.pos ? target.pos : target;
    return !!p && this.x === p.x && this.y === p.y && this.roomName === p.roomName;
  }
  getDirectionTo(target) {
    const p = target && target.pos ? target.pos : target;
    if (!p) return 0;
    const dx = Math.sign(p.x - this.x);
    const dy = Math.sign(p.y - this.y);
    if (dx === 0 && dy === -1) return TOP;
    if (dx === 1 && dy === -1) return TOP_RIGHT;
    if (dx === 1 && dy === 0) return RIGHT;
    if (dx === 1 && dy === 1) return BOTTOM_RIGHT;
    if (dx === 0 && dy === 1) return BOTTOM;
    if (dx === -1 && dy === 1) return BOTTOM_LEFT;
    if (dx === -1 && dy === 0) return LEFT;
    if (dx === -1 && dy === -1) return TOP_LEFT;
    return 0;
  }
  findClosestByRange(objects) {
    let best = null;
    let bestD = Infinity;
    for (const o of objects) {
      const d = this.getRangeTo(o);
      if (d < bestD) {
        bestD = d;
        best = o;
      }
    }
    return best;
  }
}
globalThis.RoomPosition = RoomPosition;

function makeStore(raw) {
  const held = {};
  let total = 0;
  if (raw && Array.isArray(raw.held)) {
    for (const [res, amt] of raw.held) {
      held[res] = amt;
      total += amt;
    }
  }
  const capMode = raw ? raw.capacity : { General: 0 };
  const store = Object.assign({}, held);
  Object.defineProperties(store, {
    getUsedCapacity: {
      value(res) {
        if (res === undefined) return total;
        return held[res] || 0;
      },
    },
    getCapacity: {
      value(res) {
        if (capMode && typeof capMode.General === 'number') return capMode.General;
        if (capMode && Array.isArray(capMode.PerResource)) {
          if (res === undefined) return null;
          const entry = capMode.PerResource.find(([r]) => r === res);
          return entry ? entry[1] : null;
        }
        return 0;
      },
    },
    getFreeCapacity: {
      value(res) {
        const cap = store.getCapacity(res);
        if (cap === null) return null;
        if (capMode && typeof capMode.General === 'number') return Math.max(0, cap - total);
        return Math.max(0, cap - (held[res] || 0));
      },
    },
  });
  return store;
}

function posFromPacked(packed, roomName) {
  return new RoomPosition(packed % 50, Math.floor(packed / 50), roomName);
}

globalThis.PathFinder = {
  search(origin, goals, opts) {
    const goalList = (Array.isArray(goals) ? goals : [goals]).map((g) => {
      const p = g.pos || g;
      return { room: p.roomName, x: p.x, y: p.y, range: g.range || 0 };
    });
    const req = {
      origin: { room: origin.roomName, x: origin.x, y: origin.y },
      goals: goalList,
      opts: opts || {},
    };
    const res = JSON.parse(__overtick_pathfind(JSON.stringify(req)));
    res.path = res.path.map((p) => new RoomPosition(p.x, p.y, p.room));
    return res;
  },
};

function wrapCreep(raw, room, myUserId) {
  const c = {
    id: raw.id,
    name: raw.name,
    my: raw.owner === myUserId,
    pos: posFromPacked(raw.pos, room.name),
    room,
    body: raw.body,
    hits: raw.hits,
    hitsMax: raw.hits_max,
    fatigue: raw.fatigue,
    spawning: raw.spawning,
    store: makeStore(raw.store),
    ticksToLive: raw.age_time != null ? raw.age_time - globalThis.Game.time : undefined,
    memory: (globalThis.Memory.creeps && globalThis.Memory.creeps[raw.name]) || {},
  };
  const act = (action) => submitIntent(room.name, { Creep: { actor: c.id, action } });
  c.move = (target) => {
    if (typeof target === 'number') {
      const d = DIR_TO_ENUM[target];
      return d ? act({ Move: d }) : ERR_INVALID_ARGS;
    }
    if (target && target.id) return act({ MoveToCreep: target.id });
    return ERR_INVALID_ARGS;
  };
  c.moveTo = (target, opts) => {
    const p = target && target.pos ? target.pos : target;
    if (!p) return ERR_INVALID_TARGET;
    const range = (opts && opts.range) || 1;
    if (c.pos.getRangeTo(p) <= range) return OK;
    const res = globalThis.PathFinder.search(c.pos, { pos: p, range }, opts);
    if (!res.path.length) return ERR_NO_PATH;
    return c.move(c.pos.getDirectionTo(res.path[0]));
  };
  c.pull = (t) => (t && t.id ? act({ Pull: t.id }) : ERR_INVALID_TARGET);
  c.harvest = (t) => (t && t.id ? act({ Harvest: t.id }) : ERR_INVALID_TARGET);
  c.attack = (t) => (t && t.id ? act({ Attack: t.id }) : ERR_INVALID_TARGET);
  c.rangedAttack = (t) => (t && t.id ? act({ RangedAttack: t.id }) : ERR_INVALID_TARGET);
  c.rangedMassAttack = () => act('RangedMassAttack');
  c.heal = (t) => (t && t.id ? act({ Heal: t.id }) : ERR_INVALID_TARGET);
  c.rangedHeal = (t) => (t && t.id ? act({ RangedHeal: t.id }) : ERR_INVALID_TARGET);
  c.build = (t) => (t && t.id ? act({ Build: t.id }) : ERR_INVALID_TARGET);
  c.repair = (t) => (t && t.id ? act({ Repair: t.id }) : ERR_INVALID_TARGET);
  c.dismantle = (t) => (t && t.id ? act({ Dismantle: t.id }) : ERR_INVALID_TARGET);
  c.claimController = (t) => (t && t.id ? act({ ClaimController: t.id }) : ERR_INVALID_TARGET);
  c.upgradeController = (t) => (t && t.id ? act({ UpgradeController: t.id }) : ERR_INVALID_TARGET);
  c.reserveController = (t) => (t && t.id ? act({ ReserveController: t.id }) : ERR_INVALID_TARGET);
  c.attackController = (t) => (t && t.id ? act({ AttackController: t.id }) : ERR_INVALID_TARGET);
  c.generateSafeMode = (t) => (t && t.id ? act({ GenerateSafeMode: t.id }) : ERR_INVALID_TARGET);
  c.signController = (t, text) =>
    t && t.id ? act({ SignController: { target: t.id, text: String(text) } }) : ERR_INVALID_TARGET;
  c.drop = (resource, amount) =>
    act({ Drop: { resource, amount: amount === undefined ? null : amount } });
  c.pickup = (t) => (t && t.id ? act({ Pickup: t.id }) : ERR_INVALID_TARGET);
  c.transfer = (t, resource, amount) =>
    t && t.id
      ? act({ Transfer: { target: t.id, resource, amount: amount === undefined ? null : amount } })
      : ERR_INVALID_TARGET;
  c.withdraw = (t, resource, amount) =>
    t && t.id
      ? act({ Withdraw: { target: t.id, resource, amount: amount === undefined ? null : amount } })
      : ERR_INVALID_TARGET;
  c.say = (msg, isPublic) => act({ Say: { message: String(msg), is_public: !!isPublic } });
  c.suicide = () => act('Suicide');
  return c;
}

function structureTypeFromData(data) {
  if (typeof data === 'string') {
    const map = {
      Extension: 'extension',
      ConstructedWall: 'constructedWall',
      Tower: 'tower',
      Storage: 'storage',
      Observer: 'observer',
      PowerSpawn: 'powerSpawn',
    };
    return map[data] || data.toLowerCase();
  }
  const key = Object.keys(data)[0];
  const map = {
    Spawn: 'spawn',
    Road: 'road',
    Rampart: 'rampart',
    Controller: 'controller',
    Link: 'link',
    Container: 'container',
    Lab: 'lab',
    Terminal: 'terminal',
    Extractor: 'extractor',
    Nuker: 'nuker',
    Factory: 'factory',
    KeeperLair: 'keeperLair',
    InvaderCore: 'invaderCore',
    PowerBank: 'powerBank',
    Portal: 'portal',
    TerminalNode: 'terminalNode',
  };
  return map[key] || key.toLowerCase();
}

function wrapStructure(raw, room, myUserId) {
  const stype = structureTypeFromData(raw.data);
  const s = {
    id: raw.id,
    structureType: stype,
    my: raw.owner === myUserId,
    pos: posFromPacked(raw.pos, room.name),
    room,
    hits: raw.hits,
    hitsMax: raw.hits_max,
    store: makeStore(raw.store),
    destroy: () => submitIntent(room.name, { Room: { DestroyStructure: raw.id } }),
  };
  if (raw.data && raw.data.Spawn) {
    s.name = raw.data.Spawn.name;
    s.spawning = raw.data.Spawn.spawning
      ? {
          name: raw.data.Spawn.spawning.name,
          needTime: raw.data.Spawn.spawning.need_time,
          remainingTime: raw.data.Spawn.spawning.spawn_time - globalThis.Game.time,
          cancel: () =>
            submitIntent(room.name, { Spawn: { actor: s.id, action: 'CancelSpawning' } }),
          setDirections: (directions) => {
            const dirs = Array.isArray(directions)
              ? directions.map((d) => DIR_TO_ENUM[d]).filter(Boolean)
              : [];
            return submitIntent(room.name, {
              Spawn: { actor: s.id, action: { SetDirections: dirs } },
            });
          },
        }
      : null;
    s.spawnCreep = (body, name, opts) => {
      const mapped = Array.isArray(body) ? body.map((p) => BODY_TO_ENUM[p]).filter(Boolean) : [];
      const dirs = (opts && opts.directions ? opts.directions : [])
        .map((d) => DIR_TO_ENUM[d])
        .filter(Boolean);
      const structs = (opts && opts.energyStructures ? opts.energyStructures : [])
        .map((e) => (e && e.id ? e.id : e))
        .filter(Boolean);
      return submitIntent(room.name, {
        Spawn: {
          actor: s.id,
          action: {
            SpawnCreep: {
              name: String(name),
              body: mapped,
              directions: dirs,
              energy_structures: structs,
            },
          },
        },
      });
    };
    s.renewCreep = (t) =>
      t && t.id
        ? submitIntent(room.name, { Spawn: { actor: s.id, action: { RenewCreep: t.id } } })
        : ERR_INVALID_TARGET;
    s.recycleCreep = (t) =>
      t && t.id
        ? submitIntent(room.name, { Spawn: { actor: s.id, action: { RecycleCreep: t.id } } })
        : ERR_INVALID_TARGET;
  } else if (raw.data && raw.data.Controller) {
    const c = raw.data.Controller;
    s.level = c.level;
    s.progress = c.progress;
    s.safeMode = c.safe_mode != null ? Math.max(0, c.safe_mode - globalThis.Game.time) : undefined;
    s.safeModeAvailable = c.safe_mode_available;
    s.unclaim = () => submitIntent(room.name, { Controller: { actor: s.id, action: 'Unclaim' } });
    s.activateSafeMode = () =>
      submitIntent(room.name, { Controller: { actor: s.id, action: 'ActivateSafeMode' } });
  } else if (stype === 'tower') {
    s.attack = (t) =>
      t && t.id
        ? submitIntent(room.name, { Tower: { actor: s.id, action: { Attack: t.id } } })
        : ERR_INVALID_TARGET;
    s.heal = (t) =>
      t && t.id
        ? submitIntent(room.name, { Tower: { actor: s.id, action: { Heal: t.id } } })
        : ERR_INVALID_TARGET;
    s.repair = (t) =>
      t && t.id
        ? submitIntent(room.name, { Tower: { actor: s.id, action: { Repair: t.id } } })
        : ERR_INVALID_TARGET;
  } else if (raw.data && raw.data.Link) {
    s.cooldown = raw.data.Link.cooldown;
    s.transferEnergy = (t, amount) =>
      t && t.id
        ? submitIntent(room.name, {
            LinkTransfer: { actor: s.id, target: t.id, amount: amount === undefined ? null : amount },
          })
        : ERR_INVALID_TARGET;
  } else if (raw.data && raw.data.Rampart) {
    s.isPublic = raw.data.Rampart.is_public;
    s.setPublic = (isPublic) =>
      submitIntent(room.name, { SetPublic: { actor: s.id, is_public: !!isPublic } });
  } else if (raw.data && raw.data.Terminal) {
    s.send = (resource, amount, targetRoom) =>
      submitIntent(room.name, {
        TerminalSend: { actor: s.id, resource, amount, target_room: String(targetRoom) },
      });
  } else if (stype === 'observer') {
    s.observeRoom = (targetRoom) =>
      submitIntent(room.name, { ObserveRoom: { actor: s.id, target_room: String(targetRoom) } });
  } else if (stype === 'powerSpawn') {
    s.processPower = () => submitIntent(room.name, { ProcessPower: { actor: s.id } });
  } else if (raw.data && raw.data.Nuker) {
    s.launchNuke = (pos) =>
      pos
        ? submitIntent(room.name, {
            LaunchNuke: {
              actor: s.id,
              target_room: pos.roomName,
              target_pos: encodePos(pos.x, pos.y),
            },
          })
        : ERR_INVALID_ARGS;
  } else if (raw.data && raw.data.Lab) {
    s.cooldown = Math.max(0, raw.data.Lab.cooldown_time - globalThis.Game.time);
    s.runReaction = (l1, l2) =>
      l1 && l1.id && l2 && l2.id
        ? submitIntent(room.name, {
            Lab: { actor: s.id, action: { RunReaction: { lab1: l1.id, lab2: l2.id } } },
          })
        : ERR_INVALID_TARGET;
    s.reverseReaction = (l1, l2) =>
      l1 && l1.id && l2 && l2.id
        ? submitIntent(room.name, {
            Lab: { actor: s.id, action: { ReverseReaction: { lab1: l1.id, lab2: l2.id } } },
          })
        : ERR_INVALID_TARGET;
    s.boostCreep = (creep, bodyPartsCount) =>
      creep && creep.id
        ? submitIntent(room.name, {
            Lab: {
              actor: s.id,
              action: {
                BoostCreep: {
                  target: creep.id,
                  body_parts_count: bodyPartsCount === undefined ? null : bodyPartsCount,
                },
              },
            },
          })
        : ERR_INVALID_TARGET;
    s.unboostCreep = (creep) =>
      creep && creep.id
        ? submitIntent(room.name, { Lab: { actor: s.id, action: { UnboostCreep: creep.id } } })
        : ERR_INVALID_TARGET;
  } else if (raw.data && raw.data.Factory) {
    s.level = raw.data.Factory.level;
    s.produce = (resource) => submitIntent(room.name, { FactoryProduce: { actor: s.id, resource } });
  } else if (raw.data && raw.data.TerminalNode) {
    s.isActive = () => !!raw.data.TerminalNode.active;
  }
  return s;
}

function hydrateRoom(roomName, raw, myUserId, objById, creepsMap, spawnsMap, structsMap) {
  const room = {
    name: roomName,
    controller: undefined,
    storage: undefined,
    terminal: undefined,
    energyAvailable: 0,
    energyCapacityAvailable: 0,
  };
  const sources = (raw.sources || []).map((src) => {
    const o = {
      id: src.id,
      pos: posFromPacked(src.pos, roomName),
      room,
      energy: src.energy,
      energyCapacity: src.energy_capacity,
    };
    objById[o.id] = o;
    return o;
  });
  const structures = (raw.structures || []).map((st) => {
    const o = wrapStructure(st, room, myUserId);
    objById[o.id] = o;
    if (o.my) structsMap[o.id] = o;
    if (o.structureType === 'controller') room.controller = o;
    if (o.structureType === 'storage') room.storage = o;
    if (o.structureType === 'terminal') room.terminal = o;
    if (o.my && o.structureType === 'spawn') spawnsMap[o.name] = o;
    if (o.my && !st.off && (o.structureType === 'spawn' || o.structureType === 'extension')) {
      room.energyAvailable += o.store.getUsedCapacity(RESOURCE_ENERGY);
      room.energyCapacityAvailable += o.store.getCapacity(RESOURCE_ENERGY) || 0;
    }
    return o;
  });
  const creeps = (raw.creeps || []).map((cr) => {
    const o = wrapCreep(cr, room, myUserId);
    objById[o.id] = o;
    if (o.my) creepsMap[o.name] = o;
    return o;
  });
  const sites = (raw.sites || []).map((si) => {
    const o = {
      id: si.id,
      pos: posFromPacked(si.pos, roomName),
      room,
      my: si.owner === myUserId,
      structureType: si.structure_type,
      progress: si.progress,
      progressTotal: si.progress_total,
      remove: () => submitIntent(roomName, { Room: { RemoveConstructionSite: si.id } }),
    };
    objById[o.id] = o;
    return o;
  });
  const resources = (raw.resources || []).map((r) => {
    const o = {
      id: r.id,
      pos: posFromPacked(r.pos, roomName),
      room,
      resourceType: r.resource_type,
      amount: r.amount,
    };
    objById[o.id] = o;
    return o;
  });
  const tombstones = (raw.tombstones || []).map((t) => {
    const o = { id: t.id, pos: posFromPacked(t.pos, roomName), room, store: makeStore(t.store) };
    objById[o.id] = o;
    return o;
  });
  const ruins = (raw.ruins || []).map((r) => {
    const o = { id: r.id, pos: posFromPacked(r.pos, roomName), room, store: makeStore(r.store) };
    objById[o.id] = o;
    return o;
  });

  room.find = (type, opts) => {
    let list = [];
    if (type === FIND_SOURCES) list = sources;
    else if (type === FIND_SOURCES_ACTIVE) list = sources.filter((s) => s.energy > 0);
    else if (type === FIND_CREEPS) list = creeps;
    else if (type === FIND_MY_CREEPS) list = creeps.filter((c) => c.my);
    else if (type === FIND_HOSTILE_CREEPS) list = creeps.filter((c) => !c.my);
    else if (type === FIND_STRUCTURES) list = structures;
    else if (type === FIND_MY_STRUCTURES) list = structures.filter((s) => s.my);
    else if (type === FIND_HOSTILE_STRUCTURES) list = structures.filter((s) => !s.my);
    else if (type === FIND_MY_SPAWNS) list = structures.filter((s) => s.my && s.structureType === 'spawn');
    else if (type === FIND_CONSTRUCTION_SITES) list = sites;
    else if (type === FIND_MY_CONSTRUCTION_SITES) list = sites.filter((s) => s.my);
    else if (type === FIND_DROPPED_RESOURCES) list = resources;
    else if (type === FIND_TOMBSTONES) list = tombstones;
    else if (type === FIND_RUINS) list = ruins;
    if (opts && typeof opts.filter === 'function') return list.filter(opts.filter);
    return list;
  };
  room.createConstructionSite = (x, y, structureType, name) => {
    const st = STRUCT_TO_ENUM[structureType];
    if (!st) return ERR_INVALID_ARGS;
    return submitIntent(roomName, {
      Room: {
        CreateConstructionSite: {
          pos: encodePos(x, y),
          structure_type: st,
          name: name === undefined ? null : String(name),
        },
      },
    });
  };
  return room;
}

// Persistent JS heap state + official RawMemory bridge + CommonJS module loader
let __memoryHydrated = false;
let __rawMemoryWrittenThisTick = false;

globalThis.Memory = { creeps: {} };
globalThis.RawMemory = {
  get() {
    return __overtick_get_raw_memory();
  },
  set(value) {
    const str = String(value);
    const code = __overtick_set_raw_memory(str);
    if (code !== 0) {
      throw new RangeError('RawMemory exceeds 2 MB limit');
    }
    __rawMemoryWrittenThisTick = true;
  },
};
globalThis.console = {
  log(...args) {
    __overtick_log(args.map((a) => (typeof a === 'string' ? a : JSON.stringify(a))).join(' '));
  },
};

const __modules = Object.create(null);
const __moduleCache = Object.create(null);

globalThis.__overtick_register_module = function (name, source) {
  __modules[name] = source;
  delete __moduleCache[name];
};

globalThis.require = function (name) {
  const clean = name.replace(/^\.\//, '').replace(/\.js$/, '');
  if (__moduleCache[clean]) return __moduleCache[clean].exports;
  const src = __modules[clean];
  if (typeof src !== 'string') throw new Error(`Unknown module: ${name}`);
  const mod = { exports: {} };
  __moduleCache[clean] = mod;
  const fn = new Function('require', 'module', 'exports', src);
  fn(globalThis.require, mod, mod.exports);
  return mod.exports;
};

globalThis.STRUCTURE_TERMINAL_NODE = 'terminalNode';
globalThis.TERMINAL_NODE_HITS = 2000000;
globalThis.TERMINAL_NODE_REPAIR_PER_TICK = 400;
globalThis.ORDER_BUY = 'buy';
globalThis.ORDER_SELL = 'sell';
globalThis.MARKET_FEE = 0.05;

function submitGlobalIntent(intent) {
  return __overtick_submit_global_intent(JSON.stringify(intent));
}

function hydrateMarket(snap) {
  const allOrders = (snap.orders || []).map((o) => ({
    id: o.id,
    created: o.created,
    active: o.active,
    type: o.order_type,
    resourceType: o.resource_type,
    roomName: o.room_name,
    amount: o.amount,
    remainingAmount: o.remaining_amount,
    totalAmount: o.total_amount,
    price: o.price_milli / 1000,
    _owner: o.user,
  }));
  const myOrders = Object.create(null);
  for (const o of allOrders) {
    if (o._owner === snap.user) myOrders[o.id] = o;
  }
  return {
    credits: snap.user_state ? (snap.user_state.credits_milli || 0) / 1000 : 0,
    orders: myOrders,
    getAllOrders(filter, roomName) {
      let active = allOrders.filter((o) => o.active);
      if (filter) {
        active =
          typeof filter === 'function'
            ? active.filter(filter)
            : active.filter((o) => Object.entries(filter).every(([k, v]) => o[k] === v));
      }
      if (roomName !== undefined && roomName !== null) {
        active = active.filter((o) => __overtick_has_terminal_connection(String(roomName), o.roomName));
      }
      return active;
    },
    getOrderById(id) {
      return allOrders.find((o) => o.id === id) || null;
    },
    createOrder(params, resourceType, price, totalAmount, roomName) {
      const p =
        params && typeof params === 'object'
          ? params
          : { type: params, resourceType, price, totalAmount, roomName };
      const priceMilli = Math.round(Number(p.price) * 1000);
      const total = Math.trunc(Number(p.totalAmount));
      if (!Number.isFinite(priceMilli) || priceMilli <= 0 || !Number.isFinite(total) || total <= 0) {
        return ERR_INVALID_ARGS;
      }
      return submitGlobalIntent({
        Market: {
          CreateOrder: {
            order_type: p.type,
            resource_type: p.resourceType,
            price_milli: priceMilli,
            total_amount: total,
            room_name: String(p.roomName || ''),
          },
        },
      });
    },
    cancelOrder(orderId) {
      return submitGlobalIntent({ Market: { CancelOrder: String(orderId) } });
    },
    changeOrderPrice(orderId, newPrice) {
      const priceMilli = Math.round(Number(newPrice) * 1000);
      if (!Number.isFinite(priceMilli) || priceMilli <= 0) return ERR_INVALID_ARGS;
      return submitGlobalIntent({
        Market: { ChangeOrderPrice: { order_id: String(orderId), new_price_milli: priceMilli } },
      });
    },
    extendOrder(orderId, addAmount) {
      const add = Math.trunc(Number(addAmount));
      if (!Number.isFinite(add) || add <= 0) return ERR_INVALID_ARGS;
      return submitGlobalIntent({
        Market: { ExtendOrder: { order_id: String(orderId), add_amount: add } },
      });
    },
    deal(orderId, amount, targetRoomName) {
      const amt = Math.trunc(Number(amount));
      if (!Number.isFinite(amt) || amt <= 0) return ERR_INVALID_ARGS;
      return submitGlobalIntent({
        Market: {
          Deal: {
            order_id: String(orderId),
            amount: amt,
            target_room: String(targetRoomName || ''),
          },
        },
      });
    },
  };
}

globalThis.__overtick_run_tick = function (snapshotJson, cpuLimit) {
  __rawMemoryWrittenThisTick = false;
  if (!__memoryHydrated) {
    __memoryHydrated = true;
    const raw = __overtick_get_raw_memory();
    if (raw && raw.length > 0) {
      try {
        const parsed = JSON.parse(raw);
        if (parsed && typeof parsed === 'object') {
          if (!parsed.creeps) parsed.creeps = {};
          globalThis.Memory = parsed;
        }
      } catch (_) {}
    }
  }

  const snap = JSON.parse(snapshotJson);
  const objById = Object.create(null);
  const rooms = Object.create(null);
  const creeps = Object.create(null);
  const spawns = Object.create(null);
  const structures = Object.create(null);

  globalThis.Game = {
    time: snap.time,
    cpu: {
      limit: cpuLimit,
      getUsed: () => __overtick_cpu_used(),
    },
    gcl: {
      progress: snap.user_state ? snap.user_state.gcl : 0,
      level: 1,
    },
    rooms,
    creeps,
    spawns,
    structures,
    map: {
      hasTerminalConnection: (r1, r2) => __overtick_has_terminal_connection(String(r1), String(r2)),
    },
    market: hydrateMarket(snap),
    getObjectById: (id) => objById[id] || null,
  };

  for (const [roomName, rawRoom] of Object.entries(snap.rooms || {})) {
    rooms[roomName] = hydrateRoom(roomName, rawRoom, snap.user, objById, creeps, spawns, structures);
  }

  const mainMod = globalThis.require('main');
  if (mainMod && typeof mainMod.loop === 'function') {
    mainMod.loop();
  }

  if (!__rawMemoryWrittenThisTick) {
    try {
      __overtick_set_raw_memory(JSON.stringify(globalThis.Memory));
    } catch (_) {}
  }
};
