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
  findInRange(objects, range, opts) {
    let list = Array.isArray(objects)
      ? objects
      : globalThis.Game && globalThis.Game.rooms[this.roomName]
        ? globalThis.Game.rooms[this.roomName].find(objects, opts)
        : [];
    return list.filter((o) => this.inRangeTo(o, range));
  }
  findPathTo(target, opts) {
    const room = globalThis.Game && globalThis.Game.rooms[this.roomName];
    return room ? room.findPath(this, target, opts) : [];
  }
  look() {
    const room = globalThis.Game && globalThis.Game.rooms[this.roomName];
    return room ? room.lookAt(this) : [];
  }
  lookFor(type) {
    const room = globalThis.Game && globalThis.Game.rooms[this.roomName];
    return room ? room.lookForAt(type, this) : [];
  }
  createFlag(name, color, secondaryColor) {
    const c = color === undefined ? COLOR_WHITE : color;
    const sc = secondaryColor === undefined ? c : secondaryColor;
    const ce = COLOR_TO_ENUM[c];
    const sce = COLOR_TO_ENUM[sc];
    if (!ce || !sce) return ERR_INVALID_ARGS;
    const flagName = name ? String(name) : `Flag${globalThis.Game.time}_${this.x}_${this.y}`;
    const code = submitGlobalIntent({
      Flag: {
        Create: {
          room: this.roomName,
          pos: encodePos(this.x, this.y),
          name: flagName,
          color: ce,
          secondary_color: sce,
        },
      },
    });
    return code === OK ? flagName : code;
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
  const minerals = (raw.minerals || []).map((m) => {
    const o = {
      id: m.id,
      pos: posFromPacked(m.pos, roomName),
      room,
      mineralType: m.mineral_type,
      mineralAmount: m.amount,
      density: m.density,
    };
    objById[o.id] = o;
    return o;
  });
  const deposits = (raw.deposits || []).map((d) => {
    const o = {
      id: d.id,
      pos: posFromPacked(d.pos, roomName),
      room,
      depositType: d.deposit_type,
      lastCooldown: Math.max(0, d.cooldown_time - globalThis.Game.time),
    };
    objById[o.id] = o;
    return o;
  });
  const powerCreeps = (raw.power_creeps || []).map((pc) => {
    const o = wrapRoomPowerCreep(pc, room, myUserId);
    objById[o.id] = o;
    return o;
  });
  const roomFlags = () =>
    Object.values(globalThis.Game.flags || {}).filter((f) => f.pos.roomName === roomName);

  room.visual = new RoomVisual(roomName);
  room.getTerrain = () => globalThis.Game.map.getRoomTerrain(roomName);
  room.getPositionAt = (x, y) =>
    x >= 0 && x <= 49 && y >= 0 && y <= 49 ? new RoomPosition(x, y, roomName) : null;
  room.find = (type, opts) => {
    let list = [];
    if (type === FIND_SOURCES) list = sources;
    else if (type === FIND_SOURCES_ACTIVE) list = sources.filter((s) => s.energy > 0);
    else if (type === FIND_CREEPS) list = creeps;
    else if (type === FIND_MY_CREEPS) list = creeps.filter((c) => c.my);
    else if (type === FIND_HOSTILE_CREEPS) list = creeps.filter((c) => !c.my);
    else if (type === FIND_POWER_CREEPS) list = powerCreeps;
    else if (type === FIND_MY_POWER_CREEPS) list = powerCreeps.filter((c) => c.my);
    else if (type === FIND_HOSTILE_POWER_CREEPS) list = powerCreeps.filter((c) => !c.my);
    else if (type === FIND_STRUCTURES) list = structures;
    else if (type === FIND_MY_STRUCTURES) list = structures.filter((s) => s.my);
    else if (type === FIND_HOSTILE_STRUCTURES) list = structures.filter((s) => !s.my);
    else if (type === FIND_MY_SPAWNS) list = structures.filter((s) => s.my && s.structureType === 'spawn');
    else if (type === FIND_CONSTRUCTION_SITES) list = sites;
    else if (type === FIND_MY_CONSTRUCTION_SITES) list = sites.filter((s) => s.my);
    else if (type === FIND_DROPPED_RESOURCES) list = resources;
    else if (type === FIND_TOMBSTONES) list = tombstones;
    else if (type === FIND_RUINS) list = ruins;
    else if (type === FIND_MINERALS) list = minerals;
    else if (type === FIND_DEPOSITS) list = deposits;
    else if (type === FIND_FLAGS) list = roomFlags();
    if (opts && typeof opts.filter === 'function') return list.filter(opts.filter);
    return list;
  };
  room.lookAt = (first, second) => {
    const x = typeof first === 'object' ? (first.pos ? first.pos.x : first.x) : first;
    const y = typeof first === 'object' ? (first.pos ? first.pos.y : first.y) : second;
    const out = [];
    const at = (o) => o.pos.x === x && o.pos.y === y;
    for (const c of creeps) if (at(c)) out.push({ type: LOOK_CREEPS, creep: c });
    for (const p of powerCreeps) if (at(p)) out.push({ type: LOOK_POWER_CREEPS, powerCreep: p });
    for (const s of structures) if (at(s)) out.push({ type: LOOK_STRUCTURES, structure: s });
    for (const s of sources) if (at(s)) out.push({ type: LOOK_SOURCES, source: s });
    for (const m of minerals) if (at(m)) out.push({ type: LOOK_MINERALS, mineral: m });
    for (const d of deposits) if (at(d)) out.push({ type: LOOK_DEPOSITS, deposit: d });
    for (const r of resources) if (at(r)) out.push({ type: LOOK_RESOURCES, resource: r });
    for (const si of sites) if (at(si)) out.push({ type: LOOK_CONSTRUCTION_SITES, constructionSite: si });
    for (const t of tombstones) if (at(t)) out.push({ type: LOOK_TOMBSTONES, tombstone: t });
    for (const r of ruins) if (at(r)) out.push({ type: LOOK_RUINS, ruin: r });
    for (const f of roomFlags()) if (at(f)) out.push({ type: LOOK_FLAGS, flag: f });
    const tVal = room.getTerrain().get(x, y);
    out.push({ type: LOOK_TERRAIN, terrain: tVal === 1 ? 'wall' : tVal === 2 ? 'swamp' : 'plain' });
    return out;
  };
  room.lookForAt = (type, first, second) =>
    room.lookAt(first, second).filter((e) => e.type === type).map((e) => e[type]);
  room.lookAtArea = (top, left, bottom, right, asArray) => {
    if (asArray) {
      const arr = [];
      for (let y = top; y <= bottom; y++) {
        for (let x = left; x <= right; x++) {
          for (const item of room.lookAt(x, y)) arr.push(Object.assign({ x, y }, item));
        }
      }
      return arr;
    }
    const grid = {};
    for (let y = top; y <= bottom; y++) {
      grid[y] = {};
      for (let x = left; x <= right; x++) grid[y][x] = room.lookAt(x, y);
    }
    return grid;
  };
  room.findPath = (fromPos, toPos, opts) => {
    const fp = fromPos.pos || fromPos;
    const tp = toPos.pos || toPos;
    const range = (opts && opts.range) || 0;
    const res = globalThis.PathFinder.search(fp, { pos: tp, range }, opts);
    const out = [];
    let prev = fp;
    for (const step of res.path) {
      if (step.roomName !== roomName) break;
      out.push({
        x: step.x,
        y: step.y,
        dx: step.x - prev.x,
        dy: step.y - prev.y,
        direction: prev.getDirectionTo(step),
      });
      prev = step;
    }
    return out;
  };
  room.createFlag = (first, second, name, color, secondaryColor) => {
    if (first && typeof first === 'object') {
      const p = first.pos || first;
      return new RoomPosition(p.x, p.y, roomName).createFlag(second, name, color);
    }
    return new RoomPosition(first, second, roomName).createFlag(name, color, secondaryColor);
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

globalThis.COLOR_RED = 1;
globalThis.COLOR_PURPLE = 2;
globalThis.COLOR_BLUE = 3;
globalThis.COLOR_CYAN = 4;
globalThis.COLOR_GREEN = 5;
globalThis.COLOR_YELLOW = 6;
globalThis.COLOR_ORANGE = 7;
globalThis.COLOR_BROWN = 8;
globalThis.COLOR_GREY = 9;
globalThis.COLOR_WHITE = 10;
const COLOR_TO_ENUM = {
  1: 'Red', 2: 'Purple', 3: 'Blue', 4: 'Cyan', 5: 'Green',
  6: 'Yellow', 7: 'Orange', 8: 'Brown', 9: 'Grey', 10: 'White',
};
const ENUM_TO_COLOR = Object.fromEntries(Object.entries(COLOR_TO_ENUM).map(([k, v]) => [v, Number(k)]));

globalThis.FIND_FLAGS = 110;
globalThis.FIND_MINERALS = 116;
globalThis.FIND_POWER_CREEPS = 119;
globalThis.FIND_MY_POWER_CREEPS = 120;
globalThis.FIND_HOSTILE_POWER_CREEPS = 121;
globalThis.FIND_DEPOSITS = 122;

globalThis.LOOK_CREEPS = 'creep';
globalThis.LOOK_RESOURCES = 'resource';
globalThis.LOOK_SOURCES = 'source';
globalThis.LOOK_MINERALS = 'mineral';
globalThis.LOOK_DEPOSITS = 'deposit';
globalThis.LOOK_STRUCTURES = 'structure';
globalThis.LOOK_FLAGS = 'flag';
globalThis.LOOK_CONSTRUCTION_SITES = 'constructionSite';
globalThis.LOOK_TERRAIN = 'terrain';
globalThis.LOOK_TOMBSTONES = 'tombstone';
globalThis.LOOK_POWER_CREEPS = 'powerCreep';
globalThis.LOOK_RUINS = 'ruin';
globalThis.TERRAIN_MASK_WALL = 1;
globalThis.TERRAIN_MASK_SWAMP = 2;

globalThis.POWER_CLASS = { OPERATOR: 'operator' };
globalThis.PWR_GENERATE_OPS = 1;
globalThis.PWR_OPERATE_SPAWN = 2;
globalThis.PWR_OPERATE_TOWER = 3;
globalThis.PWR_OPERATE_STORAGE = 4;
globalThis.PWR_OPERATE_LAB = 5;
globalThis.PWR_OPERATE_EXTENSION = 6;
globalThis.PWR_OPERATE_OBSERVER = 7;
globalThis.PWR_OPERATE_TERMINAL = 8;
globalThis.PWR_DISRUPT_SPAWN = 9;
globalThis.PWR_DISRUPT_TOWER = 10;
globalThis.PWR_DISRUPT_SOURCE = 11;
globalThis.PWR_SHIELD = 12;
globalThis.PWR_REGEN_SOURCE = 13;
globalThis.PWR_REGEN_MINERAL = 14;
globalThis.PWR_DISRUPT_TERMINAL = 15;
globalThis.PWR_OPERATE_POWER = 16;
globalThis.PWR_FORTIFY = 17;
globalThis.PWR_OPERATE_CONTROLLER = 18;
globalThis.PWR_OPERATE_FACTORY = 19;

const POWER_TO_ENUM = {
  1: 'GenerateOps', 2: 'OperateSpawn', 3: 'OperateTower', 4: 'OperateStorage',
  5: 'OperateLab', 6: 'OperateExtension', 7: 'OperateObserver', 8: 'OperateTerminal',
  9: 'DisruptSpawn', 10: 'DisruptTower', 11: 'DisruptSource', 12: 'Shield',
  13: 'RegenSource', 14: 'RegenMineral', 15: 'DisruptTerminal', 16: 'OperatePower',
  17: 'Fortify', 18: 'OperateController', 19: 'OperateFactory',
};
const ENUM_TO_POWER = Object.fromEntries(Object.entries(POWER_TO_ENUM).map(([k, v]) => [v, Number(k)]));

class RoomTerrain {
  constructor(roomName) {
    this.roomName = String(roomName);
    this._raw = __overtick_get_room_terrain(this.roomName) || '0'.repeat(2500);
  }
  get(x, y) {
    if (x < 0 || x > 49 || y < 0 || y > 49) return 0;
    return this._raw.charCodeAt(y * 50 + x) - 48;
  }
  getRawBuffer(dest) {
    const out = dest || new Uint8Array(2500);
    for (let i = 0; i < 2500; i++) out[i] = this._raw.charCodeAt(i) - 48;
    return out;
  }
}
globalThis.RoomTerrain = RoomTerrain;

const __visualStore = Object.create(null);
class RoomVisual {
  constructor(roomName) {
    this.roomName = roomName ? String(roomName) : '';
  }
  _push(obj) {
    if (!__visualStore[this.roomName]) __visualStore[this.roomName] = [];
    __visualStore[this.roomName].push(obj);
    return this;
  }
  circle(x, y, style) { return this._push({ t: 'c', x, y, s: style }); }
  line(x1, y1, x2, y2, style) { return this._push({ t: 'l', x1, y1, x2, y2, s: style }); }
  rect(x, y, w, h, style) { return this._push({ t: 'r', x, y, w, h, s: style }); }
  poly(points, style) { return this._push({ t: 'p', points, s: style }); }
  text(text, x, y, style) { return this._push({ t: 't', text: String(text), x, y, s: style }); }
  clear() { __visualStore[this.roomName] = []; return this; }
  export() { return (__visualStore[this.roomName] || []).map((v) => JSON.stringify(v)).join('\n'); }
  import(val) {
    if (typeof val === 'string' && val.length) {
      for (const line of val.split('\n')) if (line) this._push(JSON.parse(line));
    }
    return this;
  }
  getSize() { return this.export().length; }
}
globalThis.RoomVisual = RoomVisual;

function parseRoomXY(roomName) {
  const m = /^([WE])(\d+)([NS])(\d+)$/.exec(String(roomName));
  if (!m) return null;
  const x = m[1] === 'W' ? -Number(m[2]) - 1 : Number(m[2]);
  const y = m[3] === 'N' ? -Number(m[4]) - 1 : Number(m[4]);
  return [x, y];
}

function hydratePowerMap(rawPowers) {
  const out = {};
  for (const [k, st] of Object.entries(rawPowers || {})) {
    const id = ENUM_TO_POWER[k] || Number(k);
    out[id] = { level: st.level, cooldown: Math.max(0, (st.cooldown_time || 0) - globalThis.Game.time) };
  }
  return out;
}

function wrapRoomPowerCreep(raw, room, myUserId) {
  const pc = {
    id: raw.id,
    name: raw.name,
    className: raw.class,
    my: raw.owner === myUserId,
    pos: posFromPacked(raw.pos, room.name),
    room,
    level: raw.level,
    hits: raw.hits,
    hitsMax: raw.hits_max,
    ticksToLive: Math.max(0, raw.age_time - globalThis.Game.time),
    store: makeStore(raw.store),
    powers: hydratePowerMap(raw.powers),
    memory: (globalThis.Memory.powerCreeps && globalThis.Memory.powerCreeps[raw.name]) || {},
  };
  const act = (action) => submitIntent(room.name, { PowerCreep: { actor: pc.id, action } });
  pc.move = (dir) => {
    const d = DIR_TO_ENUM[dir];
    return d ? act({ Move: d }) : ERR_INVALID_ARGS;
  };
  pc.moveTo = (target, opts) => {
    const p = target && target.pos ? target.pos : target;
    if (!p) return ERR_INVALID_TARGET;
    const range = (opts && opts.range) || 1;
    if (pc.pos.getRangeTo(p) <= range) return OK;
    const res = globalThis.PathFinder.search(pc.pos, { pos: p, range }, opts);
    if (!res.path.length) return ERR_NO_PATH;
    return pc.move(pc.pos.getDirectionTo(res.path[0]));
  };
  pc.enableRoom = (ctrl) => (ctrl && ctrl.id ? act({ EnableRoom: ctrl.id }) : ERR_INVALID_TARGET);
  pc.renew = (target) => (target && target.id ? act({ Renew: target.id }) : ERR_INVALID_TARGET);
  pc.usePower = (power, target) => {
    const pEnum = POWER_TO_ENUM[power];
    if (!pEnum) return ERR_INVALID_ARGS;
    return act({ UsePower: { power: pEnum, target: target && target.id ? target.id : null } });
  };
  pc.transfer = (t, resource, amount) =>
    t && t.id
      ? act({ Transfer: { target: t.id, resource, amount: amount === undefined ? null : amount } })
      : ERR_INVALID_TARGET;
  pc.withdraw = (t, resource, amount) =>
    t && t.id
      ? act({ Withdraw: { target: t.id, resource, amount: amount === undefined ? null : amount } })
      : ERR_INVALID_TARGET;
  pc.pickup = (t) => (t && t.id ? act({ Pickup: t.id }) : ERR_INVALID_TARGET);
  pc.drop = (resource, amount) =>
    act({ Drop: { resource, amount: amount === undefined ? null : amount } });
  pc.say = (msg, isPublic) => act({ Say: { message: String(msg), is_public: !!isPublic } });
  attachPowerCreepGlobalMethods(pc);
  return pc;
}

function attachPowerCreepGlobalMethods(pc) {
  pc.upgrade = (power) => {
    const pEnum = POWER_TO_ENUM[power];
    if (!pEnum) return ERR_INVALID_ARGS;
    return submitGlobalIntent({ PowerCreep: { Upgrade: { id: pc.id, power: pEnum } } });
  };
  pc.spawn = (powerSpawn) =>
    powerSpawn && powerSpawn.id && powerSpawn.pos
      ? submitGlobalIntent({
          PowerCreep: {
            Spawn: { name: pc.name, power_spawn_id: powerSpawn.id, room: powerSpawn.pos.roomName },
          },
        })
      : ERR_INVALID_TARGET;
  pc.suicide = () => submitGlobalIntent({ PowerCreep: { Suicide: pc.id } });
  pc.delete = () => submitGlobalIntent({ PowerCreep: { Delete: { id: pc.id } } });
  pc.rename = (name) => submitGlobalIntent({ PowerCreep: { Rename: { id: pc.id, name: String(name) } } });
}

globalThis.PowerCreep = {
  create(name, className) {
    return submitGlobalIntent({
      PowerCreep: { Create: { name: String(name), class: String(className || 'operator') } },
    });
  },
};

function wrapFlag(raw, rooms) {
  const color = ENUM_TO_COLOR[raw.color] || COLOR_WHITE;
  const secondaryColor = ENUM_TO_COLOR[raw.secondary_color] || color;
  const pos = posFromPacked(raw.pos, raw.room);
  const f = {
    name: raw.name,
    color,
    secondaryColor,
    pos,
    room: rooms[raw.room],
    memory: (globalThis.Memory.flags && globalThis.Memory.flags[raw.name]) || {},
    remove: () => submitGlobalIntent({ Flag: { Remove: { name: raw.name } } }),
    setPosition(first, second) {
      const p = typeof first === 'object' ? (first.pos || first) : new RoomPosition(first, second, pos.roomName);
      return submitGlobalIntent({
        Flag: { SetPosition: { name: raw.name, room: p.roomName, pos: encodePos(p.x, p.y) } },
      });
    },
    setColor(c, sc) {
      const ce = COLOR_TO_ENUM[c];
      const sce = COLOR_TO_ENUM[sc === undefined ? c : sc];
      if (!ce || !sce) return ERR_INVALID_ARGS;
      return submitGlobalIntent({
        Flag: { SetColor: { name: raw.name, color: ce, secondary_color: sce } },
      });
    },
  };
  return f;
}

function findRoomRoute(fromRoom, toRoom, opts) {
  const start = String(fromRoom);
  const goal = String(toRoom);
  if (start === goal) return [];
  const queue = [start];
  const prev = Object.create(null);
  prev[start] = null;
  while (queue.length) {
    const cur = queue.shift();
    const exits = globalThis.Game.map.describeExits(cur);
    if (!exits) continue;
    for (const [dirStr, next] of Object.entries(exits)) {
      if (next in prev) continue;
      if (opts && typeof opts.routeCallback === 'function') {
        if (opts.routeCallback(next, cur) === Infinity) continue;
      }
      prev[next] = { from: cur, exit: Number(dirStr) };
      if (next === goal) {
        const path = [];
        let node = goal;
        while (prev[node]) {
          path.push({ exit: prev[node].exit, room: node });
          node = prev[node].from;
        }
        return path.reverse();
      }
      queue.push(next);
    }
  }
  return ERR_NO_PATH;
}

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
  const flags = Object.create(null);
  const powerCreeps = Object.create(null);
  for (const k of Object.keys(__visualStore)) delete __visualStore[k];

  const gclProgress = snap.user_state ? snap.user_state.gcl || 0 : 0;
  const gplProgress = snap.user_state ? snap.user_state.power || 0 : 0;
  globalThis.Game = {
    time: snap.time,
    cpu: {
      limit: cpuLimit,
      getUsed: () => __overtick_cpu_used(),
    },
    gcl: {
      progress: gclProgress,
      level: Math.floor(Math.pow(gclProgress / 1000000, 1 / 2.4)) + 1,
    },
    gpl: {
      progress: gplProgress,
      level: gplProgress > 0 ? Math.floor(Math.pow(gplProgress / 1000, 0.5)) : 0,
    },
    rooms,
    creeps,
    powerCreeps,
    spawns,
    structures,
    flags,
    map: {
      hasTerminalConnection: (r1, r2) => __overtick_has_terminal_connection(String(r1), String(r2)),
      getRoomTerrain: (roomName) => new RoomTerrain(roomName),
      describeExits: (roomName) => {
        const raw = __overtick_describe_exits(String(roomName));
        return raw ? JSON.parse(raw) : null;
      },
      findRoute: (fromRoom, toRoom, opts) => findRoomRoute(fromRoom, toRoom, opts),
      getRoomLinearDistance: (r1, r2) => {
        const a = parseRoomXY(r1);
        const b = parseRoomXY(r2);
        return a && b ? Math.max(Math.abs(a[0] - b[0]), Math.abs(a[1] - b[1])) : Infinity;
      },
    },
    market: hydrateMarket(snap),
    getObjectById: (id) => objById[id] || null,
  };

  for (const [roomName, rawRoom] of Object.entries(snap.rooms || {})) {
    rooms[roomName] = hydrateRoom(roomName, rawRoom, snap.user, objById, creeps, spawns, structures);
  }
  for (const f of snap.flags || []) {
    flags[f.name] = wrapFlag(f, rooms);
  }
  for (const acc of snap.power_creeps || []) {
    const spawned = objById[acc.id];
    if (spawned) {
      powerCreeps[acc.name] = spawned;
    } else {
      const unspawned = {
        id: acc.id,
        name: acc.name,
        className: acc.class,
        my: true,
        level: acc.level,
        hitsMax: acc.hits_max,
        powers: hydratePowerMap(acc.powers),
        spawnCooldownTime: acc.spawn_cooldown_time,
        room: undefined,
        pos: undefined,
      };
      attachPowerCreepGlobalMethods(unspawned);
      powerCreeps[acc.name] = unspawned;
    }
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
