'use strict';

// Official Screeps/Node alias: bots store isolate caches on `global.*`
globalThis.global = globalThis;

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
  RESOURCE_OPS: 'ops',
  RESOURCE_HYDROGEN: 'H',
  RESOURCE_OXYGEN: 'O',
  RESOURCE_UTRIUM: 'U',
  RESOURCE_LEMERGIUM: 'L',
  RESOURCE_KEANIUM: 'K',
  RESOURCE_ZYNTHIUM: 'Z',
  RESOURCE_CATALYST: 'X',
  RESOURCE_GHODIUM: 'G',
  RESOURCE_SILICON: 'silicon',
  RESOURCE_METAL: 'metal',
  RESOURCE_BIOMASS: 'biomass',
  RESOURCE_MIST: 'mist',
  RESOURCE_HYDROXIDE: 'OH',
  RESOURCE_ZYNTHIUM_KEANITE: 'ZK',
  RESOURCE_UTRIUM_LEMERGITE: 'UL',
  RESOURCE_UTRIUM_HYDRIDE: 'UH',
  RESOURCE_UTRIUM_OXIDE: 'UO',
  RESOURCE_KEANIUM_HYDRIDE: 'KH',
  RESOURCE_KEANIUM_OXIDE: 'KO',
  RESOURCE_LEMERGIUM_HYDRIDE: 'LH',
  RESOURCE_LEMERGIUM_OXIDE: 'LO',
  RESOURCE_ZYNTHIUM_HYDRIDE: 'ZH',
  RESOURCE_ZYNTHIUM_OXIDE: 'ZO',
  RESOURCE_GHODIUM_HYDRIDE: 'GH',
  RESOURCE_GHODIUM_OXIDE: 'GO',
  RESOURCE_UTRIUM_ACID: 'UH2O',
  RESOURCE_UTRIUM_ALKALIDE: 'UHO2',
  RESOURCE_KEANIUM_ACID: 'KH2O',
  RESOURCE_KEANIUM_ALKALIDE: 'KHO2',
  RESOURCE_LEMERGIUM_ACID: 'LH2O',
  RESOURCE_LEMERGIUM_ALKALIDE: 'LHO2',
  RESOURCE_ZYNTHIUM_ACID: 'ZH2O',
  RESOURCE_ZYNTHIUM_ALKALIDE: 'ZHO2',
  RESOURCE_GHODIUM_ACID: 'GH2O',
  RESOURCE_GHODIUM_ALKALIDE: 'GHO2',
  RESOURCE_CATALYZED_UTRIUM_ACID: 'XUH2O',
  RESOURCE_CATALYZED_UTRIUM_ALKALIDE: 'XUHO2',
  RESOURCE_CATALYZED_KEANIUM_ACID: 'XKH2O',
  RESOURCE_CATALYZED_KEANIUM_ALKALIDE: 'XKHO2',
  RESOURCE_CATALYZED_LEMERGIUM_ACID: 'XLH2O',
  RESOURCE_CATALYZED_LEMERGIUM_ALKALIDE: 'XLHO2',
  RESOURCE_CATALYZED_ZYNTHIUM_ACID: 'XZH2O',
  RESOURCE_CATALYZED_ZYNTHIUM_ALKALIDE: 'XZHO2',
  RESOURCE_CATALYZED_GHODIUM_ACID: 'XGH2O',
  RESOURCE_CATALYZED_GHODIUM_ALKALIDE: 'XGHO2',
  RESOURCE_UTRIUM_BAR: 'utrium_bar',
  RESOURCE_LEMERGIUM_BAR: 'lemergium_bar',
  RESOURCE_ZYNTHIUM_BAR: 'zynthium_bar',
  RESOURCE_KEANIUM_BAR: 'keanium_bar',
  RESOURCE_GHODIUM_MELT: 'ghodium_melt',
  RESOURCE_OXIDANT: 'oxidant',
  RESOURCE_REDUCTANT: 'reductant',
  RESOURCE_PURIFIER: 'purifier',
  RESOURCE_BATTERY: 'battery',
  RESOURCE_COMPOSITE: 'composite',
  RESOURCE_CRYSTAL: 'crystal',
  RESOURCE_LIQUID: 'liquid',
  RESOURCE_WIRE: 'wire',
  RESOURCE_SWITCH: 'switch',
  RESOURCE_TRANSISTOR: 'transistor',
  RESOURCE_MICROCHIP: 'microchip',
  RESOURCE_CIRCUIT: 'circuit',
  RESOURCE_DEVICE: 'device',
  RESOURCE_CELL: 'cell',
  RESOURCE_PHLEGM: 'phlegm',
  RESOURCE_TISSUE: 'tissue',
  RESOURCE_MUSCLE: 'muscle',
  RESOURCE_ORGANOID: 'organoid',
  RESOURCE_ORGANISM: 'organism',
  RESOURCE_ALLOY: 'alloy',
  RESOURCE_TUBE: 'tube',
  RESOURCE_FIXTURES: 'fixtures',
  RESOURCE_FRAME: 'frame',
  RESOURCE_HYDRAULICS: 'hydraulics',
  RESOURCE_MACHINE: 'machine',
  RESOURCE_CONDENSATE: 'condensate',
  RESOURCE_CONCENTRATE: 'concentrate',
  RESOURCE_EXTRACT: 'extract',
  RESOURCE_SPIRIT: 'spirit',
  RESOURCE_EMANATION: 'emanation',
  RESOURCE_ESSENCE: 'essence',

  STRUCTURE_SPAWN: 'spawn',
  STRUCTURE_EXTENSION: 'extension',
  STRUCTURE_ROAD: 'road',
  STRUCTURE_WALL: 'constructedWall',
  STRUCTURE_RAMPART: 'rampart',
  STRUCTURE_KEEPER_LAIR: 'keeperLair',
  STRUCTURE_PORTAL: 'portal',
  STRUCTURE_LINK: 'link',
  STRUCTURE_STORAGE: 'storage',
  STRUCTURE_TOWER: 'tower',
  STRUCTURE_OBSERVER: 'observer',
  STRUCTURE_POWER_BANK: 'powerBank',
  STRUCTURE_POWER_SPAWN: 'powerSpawn',
  STRUCTURE_EXTRACTOR: 'extractor',
  STRUCTURE_LAB: 'lab',
  STRUCTURE_TERMINAL: 'terminal',
  STRUCTURE_CONTAINER: 'container',
  STRUCTURE_NUKER: 'nuker',
  STRUCTURE_FACTORY: 'factory',
  STRUCTURE_INVADER_CORE: 'invaderCore',
  STRUCTURE_CONTROLLER: 'controller',

  FIND_EXIT_TOP: 1,
  FIND_EXIT_RIGHT: 3,
  FIND_EXIT_BOTTOM: 5,
  FIND_EXIT_LEFT: 7,
  FIND_EXIT: 10,
  FIND_SOURCES: 105,
  FIND_SOURCES_ACTIVE: 104,
  FIND_CREEPS: 101,
  FIND_MY_CREEPS: 102,
  FIND_HOSTILE_CREEPS: 103,
  FIND_STRUCTURES: 107,
  FIND_MY_STRUCTURES: 108,
  FIND_HOSTILE_STRUCTURES: 109,
  FIND_CONSTRUCTION_SITES: 111,
  FIND_MY_SPAWNS: 112,
  FIND_HOSTILE_SPAWNS: 113,
  FIND_MY_CONSTRUCTION_SITES: 114,
  FIND_HOSTILE_CONSTRUCTION_SITES: 115,
  FIND_DROPPED_RESOURCES: 106,
  FIND_MINERALS: 116,
  FIND_NUKES: 117,
  FIND_TOMBSTONES: 118,
  FIND_RUINS: 123,
  ERR_ACCESS_DENIED: -16,
  EVENT_ATTACK: 1,
  EVENT_OBJECT_DESTROYED: 2,
  EVENT_ATTACK_CONTROLLER: 3,
  EVENT_BUILD: 4,
  EVENT_HARVEST: 5,
  EVENT_HEAL: 6,
  EVENT_REPAIR: 7,
  EVENT_RESERVE_CONTROLLER: 8,
  EVENT_UPGRADE_CONTROLLER: 9,
  EVENT_EXIT: 10,
  EVENT_POWER: 11,
  EVENT_TRANSFER: 12,
};
Object.assign(globalThis, CONSTANTS);
// Official `@screeps/common` RESOURCES_ALL ordering.
globalThis.RESOURCES_ALL = [
  'energy', 'power',
  'H', 'O', 'U', 'K', 'L', 'Z', 'X', 'G',
  'OH', 'ZK', 'UL', 'UH', 'UO', 'KH', 'KO', 'LH', 'LO', 'ZH', 'ZO', 'GH', 'GO',
  'UH2O', 'UHO2', 'KH2O', 'KHO2', 'LH2O', 'LHO2', 'ZH2O', 'ZHO2', 'GH2O', 'GHO2',
  'XUH2O', 'XUHO2', 'XKH2O', 'XKHO2', 'XLH2O', 'XLHO2', 'XZH2O', 'XZHO2', 'XGH2O', 'XGHO2',
  'ops',
  'silicon', 'metal', 'biomass', 'mist',
  'utrium_bar', 'lemergium_bar', 'zynthium_bar', 'keanium_bar', 'ghodium_melt',
  'oxidant', 'reductant', 'purifier', 'battery',
  'composite', 'crystal', 'liquid',
  'wire', 'switch', 'transistor', 'microchip', 'circuit', 'device',
  'cell', 'phlegm', 'tissue', 'muscle', 'organoid', 'organism',
  'alloy', 'tube', 'fixtures', 'frame', 'hydraulics', 'machine',
  'condensate', 'concentrate', 'extract', 'spirit', 'emanation', 'essence',
];
const RESOURCES_SET = new Set(globalThis.RESOURCES_ALL);

globalThis.__overtick_init_constants = function (jsonStr) {
  const tables = JSON.parse(jsonStr);
  Object.assign(globalThis, tables);
};

// Official Screeps prototype class hierarchy (enables `instanceof` & `Creep.prototype.xxx` extensions)
class Room {}
class RoomObject {
  constructor(x, y, roomName, effects) {
    if (x !== undefined) {
      this.room = globalThis.Game && globalThis.Game.rooms ? globalThis.Game.rooms[roomName] : undefined;
      this.pos = new RoomPosition(x, y, roomName);
      if (effects) {
        const now = globalThis.Game ? globalThis.Game.time : 0;
        this.effects = effects
          .map((i) => ({
            power: i.power,
            effect: i.effect,
            level: i.level,
            ticksRemaining: i.endTime - now,
          }))
          .filter((i) => i.ticksRemaining > 0);
      }
    }
  }
}
class Creep extends RoomObject {}
class PowerCreep extends RoomObject {}
class Flag extends RoomObject {}
class Source extends RoomObject {}
class Mineral extends RoomObject {}
class Deposit extends RoomObject {}
class Resource extends RoomObject {}
class Tombstone extends RoomObject {}
class Ruin extends RoomObject {}
class ConstructionSite extends RoomObject {}
class Nuke extends RoomObject {}
class Structure extends RoomObject {}
class OwnedStructure extends Structure {}
class StructureSpawn extends OwnedStructure {}
class StructureExtension extends OwnedStructure {}
class StructureLink extends OwnedStructure {}
class StructureStorage extends OwnedStructure {}
class StructureTower extends OwnedStructure {}
class StructureObserver extends OwnedStructure {}
class StructurePowerSpawn extends OwnedStructure {}
class StructureExtractor extends OwnedStructure {}
class StructureLab extends OwnedStructure {}
class StructureTerminal extends OwnedStructure {}
class StructureNuker extends OwnedStructure {}
class StructureFactory extends OwnedStructure {}
class StructureController extends OwnedStructure {}
class StructureRampart extends OwnedStructure {}
class StructureInvaderCore extends OwnedStructure {}
class StructureKeeperLair extends OwnedStructure {}
class StructurePowerBank extends OwnedStructure {}
class StructureRoad extends Structure {}
class StructureWall extends Structure {}
class StructureContainer extends Structure {}
class StructurePortal extends Structure {}
class StructureTerminalNode extends Structure {}

class Store {}

Object.assign(globalThis, {
  Room, RoomObject, Creep, PowerCreep, Flag, Source, Mineral, Deposit, Resource,
  Tombstone, Ruin, ConstructionSite, Nuke, Structure, OwnedStructure, Store,
  StructureSpawn, StructureExtension, StructureLink, StructureStorage, StructureTower,
  StructureObserver, StructurePowerSpawn, StructureExtractor, StructureLab, StructureTerminal,
  StructureNuker, StructureFactory, StructureController, StructureRampart, StructureInvaderCore,
  StructureKeeperLair, StructurePowerBank, StructureRoad, StructureWall, StructureContainer,
  StructurePortal, StructureTerminalNode,
  Spawn: StructureSpawn,
  Energy: Resource,
});

const STRUCTURE_PROTOTYPES = {
  spawn: StructureSpawn.prototype,
  extension: StructureExtension.prototype,
  link: StructureLink.prototype,
  storage: StructureStorage.prototype,
  tower: StructureTower.prototype,
  observer: StructureObserver.prototype,
  powerSpawn: StructurePowerSpawn.prototype,
  extractor: StructureExtractor.prototype,
  lab: StructureLab.prototype,
  terminal: StructureTerminal.prototype,
  nuker: StructureNuker.prototype,
  factory: StructureFactory.prototype,
  controller: StructureController.prototype,
  rampart: StructureRampart.prototype,
  invaderCore: StructureInvaderCore.prototype,
  keeperLair: StructureKeeperLair.prototype,
  powerBank: StructurePowerBank.prototype,
  road: StructureRoad.prototype,
  constructedWall: StructureWall.prototype,
  container: StructureContainer.prototype,
  portal: StructurePortal.prototype,
  terminalNode: StructureTerminalNode.prototype,
};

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
const ENUM_TO_DIR = Object.fromEntries(Object.entries(DIR_TO_ENUM).map(([k, v]) => [v, Number(k)]));
let __usernames = Object.create(null);
function usernameOf(uid) {
  if (uid == null) return undefined;
  const key = String(uid);
  if (__usernames[key]) return __usernames[key];
  if (uid === 2) return 'Invader';
  if (uid === 3) return 'Source Keeper';
  return key;
}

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
  const xi = Math.trunc(x);
  const yi = Math.trunc(y);
  if (!Number.isFinite(xi) || !Number.isFinite(yi) || xi < 0 || xi > 49 || yi < 0 || yi > 49) {
    return null;
  }
  return yi * 50 + xi;
}

function resolveXY(first, second, defaultRoom) {
  if (typeof first === 'number' && typeof second === 'number') {
    return { x: first, y: second, roomName: defaultRoom };
  }
  const p = first && first.pos ? first.pos : first;
  if (p && typeof p.x === 'number' && typeof p.y === 'number') {
    return { x: p.x, y: p.y, roomName: p.roomName || defaultRoom };
  }
  return null;
}

function getOfficialDirection(dx, dy) {
  const adx = Math.abs(dx);
  const ady = Math.abs(dy);
  if (adx > ady * 2) return dx > 0 ? RIGHT : LEFT;
  if (ady > adx * 2) return dy > 0 ? BOTTOM : TOP;
  if (dx > 0 && dy > 0) return BOTTOM_RIGHT;
  if (dx > 0 && dy < 0) return TOP_RIGHT;
  if (dx < 0 && dy > 0) return BOTTOM_LEFT;
  if (dx < 0 && dy < 0) return TOP_LEFT;
  return 0;
}

function bindEntityMemory(obj, bucket, key, enforceOwner) {
  Object.defineProperty(obj, 'memory', {
    enumerable: true,
    configurable: true,
    get() {
      if (enforceOwner && !this.my) return undefined;
      if (!globalThis.Memory || typeof globalThis.Memory !== 'object') globalThis.Memory = {};
      if (!globalThis.Memory[bucket] || typeof globalThis.Memory[bucket] !== 'object') {
        globalThis.Memory[bucket] = {};
      }
      if (globalThis.Memory[bucket][key] === undefined) {
        globalThis.Memory[bucket][key] = {};
      }
      return globalThis.Memory[bucket][key];
    },
    set(val) {
      if (enforceOwner && !this.my) {
        throw new Error(`Could not set memory of non-owned ${bucket}`);
      }
      if (!globalThis.Memory || typeof globalThis.Memory !== 'object') globalThis.Memory = {};
      if (!globalThis.Memory[bucket] || typeof globalThis.Memory[bucket] !== 'object') {
        globalThis.Memory[bucket] = {};
      }
      globalThis.Memory[bucket][key] = val;
    },
  });
}

function hydrateEffects(rawEffects, id) {
  const list = rawEffects && rawEffects[id];
  if (!Array.isArray(list) || list.length === 0) return [];
  const now = globalThis.Game.time;
  return list
    .filter((e) => e.end_time > now)
    .map((e) => {
      const out = { effect: e.id, ticksRemaining: Math.max(0, e.end_time - now) };
      if (e.id < 1000) {
        out.power = e.id;
        out.level = e.level;
      }
      return out;
    });
}

const INDESTRUCTIBLE_OBSTACLES = new Set([
  'controller', 'nuker', 'factory', 'invaderCore', 'portal',
]);
const WALKABLE_STRUCTS = new Set(['road', 'container', 'rampart']);

function buildDefaultCostMatrix(roomName, opts) {
  const cm = new CostMatrix();
  const room = globalThis.Game && globalThis.Game.rooms && globalThis.Game.rooms[roomName];
  if (!room) return cm;
  const ignoreRoads = !!(opts && opts.ignoreRoads);
  const ignoreDestructible = !!(opts && opts.ignoreDestructibleStructures);
  const ignoreCreeps = !!(opts && opts.ignoreCreeps);
  const mySafeMode = !!(room.controller && room.controller.my && room.controller.safeMode);
  for (const s of room.find(FIND_SOURCES)) cm.set(s.pos.x, s.pos.y, 255);
  for (const m of room.find(FIND_MINERALS)) cm.set(m.pos.x, m.pos.y, 255);
  for (const d of room.find(FIND_DEPOSITS)) cm.set(d.pos.x, d.pos.y, 255);
  for (const s of room.find(FIND_STRUCTURES)) {
    if (s.structureType === STRUCTURE_ROAD) {
      if (!ignoreRoads && cm.get(s.pos.x, s.pos.y) === 0) cm.set(s.pos.x, s.pos.y, 1);
    } else if (s.structureType === STRUCTURE_RAMPART) {
      if (!ignoreDestructible && !s.my && !s.isPublic) cm.set(s.pos.x, s.pos.y, 255);
    } else if (s.structureType === STRUCTURE_PORTAL) {
      cm.set(s.pos.x, s.pos.y, 255);
    } else if (
      s.structureType !== STRUCTURE_CONTAINER
      && s.structureType !== STRUCTURE_KEEPER_LAIR
      && s.structureType !== STRUCTURE_EXTRACTOR
      && s.structureType !== STRUCTURE_TERMINAL_NODE
    ) {
      if (!ignoreDestructible || INDESTRUCTIBLE_OBSTACLES.has(s.structureType)) {
        cm.set(s.pos.x, s.pos.y, 255);
      }
    }
  }
  if (!ignoreDestructible) {
    for (const si of room.find(FIND_MY_CONSTRUCTION_SITES)) {
      if (!WALKABLE_STRUCTS.has(si.structureType) && si.structureType !== STRUCTURE_EXTRACTOR) {
        cm.set(si.pos.x, si.pos.y, 255);
      }
    }
  }
  if (!ignoreCreeps) {
    for (const c of room.find(FIND_CREEPS)) {
      if (!mySafeMode || c.my) cm.set(c.pos.x, c.pos.y, 255);
    }
    for (const pc of room.find(FIND_POWER_CREEPS)) {
      if (!mySafeMode || pc.my) cm.set(pc.pos.x, pc.pos.y, 255);
    }
  }
  return cm;
}

class RoomPosition {
  constructor(x, y, roomName) {
    this.x = x | 0;
    this.y = y | 0;
    this.roomName = String(roomName);
  }
  toString() {
    return `[room ${this.roomName} pos ${this.x},${this.y}]`;
  }
  getRangeTo(first, second) {
    const p = resolveXY(first, second, this.roomName);
    if (!p || p.roomName !== this.roomName) return Infinity;
    return Math.max(Math.abs(this.x - p.x), Math.abs(this.y - p.y));
  }
  inRangeTo(first, second, third) {
    const isXY = typeof first === 'number' && typeof second === 'number';
    const range = isXY ? third : second;
    const p = resolveXY(first, isXY ? second : undefined, this.roomName);
    if (!p || p.roomName !== this.roomName) return false;
    return Math.max(Math.abs(this.x - p.x), Math.abs(this.y - p.y)) <= range;
  }
  isNearTo(first, second) {
    return this.getRangeTo(first, second) <= 1;
  }
  isEqualTo(first, second) {
    const p = resolveXY(first, second, this.roomName);
    return !!p && this.x === p.x && this.y === p.y && this.roomName === p.roomName;
  }
  getDirectionTo(first, second) {
    const p = resolveXY(first, second, this.roomName);
    if (!p) return 0;
    if (p.roomName === this.roomName) {
      return getOfficialDirection(p.x - this.x, p.y - this.y);
    }
    const a = parseRoomXY(this.roomName);
    const b = parseRoomXY(p.roomName);
    if (!a || !b) return 0;
    return getOfficialDirection(b[0] * 50 + p.x - (a[0] * 50 + this.x), b[1] * 50 + p.y - (a[1] * 50 + this.y));
  }
  findClosestByRange(objects, opts) {
    let list = Array.isArray(objects)
      ? (opts && opts.filter ? globalThis._.filter(objects, opts.filter) : objects)
      : globalThis.Game && globalThis.Game.rooms[this.roomName]
        ? globalThis.Game.rooms[this.roomName].find(objects, opts)
        : [];
    let best = null;
    let bestD = Infinity;
    for (const o of list) {
      const d = this.getRangeTo(o);
      if (d < bestD) {
        bestD = d;
        best = o;
      }
    }
    return best;
  }
  findClosestByPath(objects, opts) {
    if (objects === undefined || objects === null) return null;
    const list = Array.isArray(objects)
      ? (opts && opts.filter ? globalThis._.filter(objects, opts.filter) : objects)
      : globalThis.Game && globalThis.Game.rooms[this.roomName]
        ? globalThis.Game.rooms[this.roomName].find(objects, opts)
        : [];
    if (!list.length) return null;
    const onSquare = list.find((o) => this.isEqualTo(o));
    if (onSquare) return onSquare;
    const range = opts && opts.range !== undefined ? opts.range : 1;
    const goals = list.map((o) => ({ pos: o.pos || o, range }));
    const searchOpts = {
      plainCost: (opts && opts.plainCost) || (opts && opts.ignoreRoads ? 1 : 2),
      swampCost: (opts && opts.swampCost) || (opts && opts.ignoreRoads ? 5 : 10),
      maxOps: opts && opts.maxOps !== undefined ? opts.maxOps : 2000,
      maxRooms: 1,
      roomCallback: (rn) => {
        let cm = buildDefaultCostMatrix(rn, opts);
        if (opts && typeof opts.costCallback === 'function') {
          const ret = opts.costCallback(rn, cm);
          if (ret instanceof CostMatrix) cm = ret;
        }
        return cm;
      },
    };
    const res = globalThis.PathFinder.search(this, goals, searchOpts);
    if (res.incomplete) return null;
    const endPos = res.path.length ? res.path[res.path.length - 1] : this;
    let result = null;
    for (const obj of list) {
      if (endPos.inRangeTo(obj, range)) result = obj;
    }
    return result;
  }
  findInRange(objects, range, opts) {
    let list = Array.isArray(objects)
      ? (opts && opts.filter ? globalThis._.filter(objects, opts.filter) : objects)
      : globalThis.Game && globalThis.Game.rooms[this.roomName]
        ? globalThis.Game.rooms[this.roomName].find(objects, opts)
        : [];
    return list.filter((o) => this.inRangeTo(o, range));
  }
  findPathTo(first, second, third) {
    const room = globalThis.Game && globalThis.Game.rooms[this.roomName];
    if (!room) return [];
    const isXY = typeof first === 'number' && typeof second === 'number';
    const target = isXY ? new RoomPosition(first, second, this.roomName) : first;
    const opts = isXY ? third : second;
    return room.findPath(this, target, opts);
  }
  look() {
    const room = globalThis.Game && globalThis.Game.rooms[this.roomName];
    return room ? room.lookAt(this) : [];
  }
  lookFor(type) {
    const room = globalThis.Game && globalThis.Game.rooms[this.roomName];
    if (room) return room.lookForAt(type, this);
    if (type === LOOK_TERRAIN) {
      const tVal = globalThis.Game.map.getRoomTerrain(this.roomName).get(this.x, this.y);
      return [tVal === 1 ? 'wall' : tVal === 2 ? 'swamp' : 'plain'];
    }
    return [];
  }
  createConstructionSite(structureType, name) {
    const room = globalThis.Game && globalThis.Game.rooms[this.roomName];
    return room ? room.createConstructionSite(this.x, this.y, structureType, name) : ERR_INVALID_TARGET;
  }
  createFlag(name, color, secondaryColor) {
    const c = color === undefined ? COLOR_WHITE : color;
    const sc = secondaryColor === undefined ? c : secondaryColor;
    const ce = COLOR_TO_ENUM[c];
    const sce = COLOR_TO_ENUM[sc];
    if (!ce || !sce) return ERR_INVALID_ARGS;
    const encoded = encodePos(this.x, this.y);
    if (encoded === null) return ERR_INVALID_ARGS;
    let flagName = name ? String(name) : '';
    if (!flagName) {
      let n = 1;
      while (globalThis.Game && globalThis.Game.flags && globalThis.Game.flags[`Flag${n}`]) n++;
      flagName = `Flag${n}`;
    }
    const code = submitGlobalIntent({
      Flag: {
        Create: {
          room: this.roomName,
          pos: encoded,
          name: flagName,
          color: ce,
          secondary_color: sce,
        },
      },
    });
    if (code === OK && globalThis.Game && globalThis.Game.flags) {
      globalThis.Game.flags[flagName] = wrapFlag(
        { name: flagName, room: this.roomName, pos: encoded, color: ce, secondary_color: sce },
        globalThis.Game.rooms,
      );
    }
    return code === OK ? flagName : code;
  }
}
globalThis.RoomPosition = RoomPosition;

function makeStore(raw, isLab) {
  const held = {};
  let total = 0;
  if (raw && Array.isArray(raw.held)) {
    for (const [res, amt] of raw.held) {
      if (amt > 0) {
        held[res] = amt;
        total += amt;
      }
    }
  }
  const capMode = raw ? raw.capacity : { General: 0 };
  const isGeneral = !!(capMode && typeof capMode.General === 'number');
  const perRes = capMode && Array.isArray(capMode.PerResource) ? capMode.PerResource : null;
  const labMineralKey = isLab ? Object.keys(held).find((k) => k !== RESOURCE_ENERGY) : undefined;
  const target = Object.assign(Object.create(Store.prototype), held);
  Object.defineProperties(target, {
    getCapacity: {
      value(res) {
        if (isGeneral) return capMode.General > 0 ? capMode.General : null;
        if (perRes) {
          if (res === undefined) return null;
          const entry = perRes.find(([r]) => r === res);
          if (entry) return entry[1] > 0 ? entry[1] : null;
          if (isLab && res !== RESOURCE_ENERGY && !labMineralKey && RESOURCES_SET.has(res)) {
            return LAB_MINERAL_CAPACITY || 3000;
          }
          return null;
        }
        return null;
      },
    },
    getUsedCapacity: {
      value(res) {
        if (res === undefined) return isGeneral ? total : null;
        if (isGeneral) return held[res] || 0;
        if (target.getCapacity(res) === null && held[res] === undefined) return null;
        return held[res] || 0;
      },
    },
    getFreeCapacity: {
      value(res) {
        const cap = target.getCapacity(res);
        if (cap === null) return null;
        if (isGeneral) return cap - total;
        return cap - (held[res] || 0);
      },
    },
  });
  return new Proxy(target, {
    get(obj, prop, receiver) {
      if (prop in obj) return Reflect.get(obj, prop, receiver);
      if (typeof prop === 'string' && RESOURCES_SET.has(prop)) return 0;
      return undefined;
    },
  });
}

function posFromPacked(packed, roomName) {
  return new RoomPosition(packed % 50, Math.floor(packed / 50), roomName);
}

class CostMatrix {
  constructor() {
    this._bits = new Uint8Array(2500);
  }
  set(x, y, cost) {
    this._bits[(x | 0) * 50 + (y | 0)] = Math.min(Math.max(0, Math.trunc(cost)), 255);
  }
  get(x, y) {
    return this._bits[(x | 0) * 50 + (y | 0)];
  }
  clone() {
    const next = new CostMatrix();
    next._bits.set(this._bits);
    return next;
  }
  serialize() {
    return Array.from(new Uint32Array(this._bits.buffer));
  }
  static deserialize(data) {
    const cm = new CostMatrix();
    cm._bits = new Uint8Array(new Uint32Array(data).buffer);
    return cm;
  }
}

function sanitizeNumOpt(val, upperBound) {
  if (val === undefined || val === null) return undefined;
  const n = Number(val);
  if (Number.isNaN(n)) return undefined;
  if (!Number.isFinite(n)) return n > 0 ? upperBound : undefined;
  return n;
}

globalThis.PathFinder = {
  CostMatrix,
  use() {},
  search(origin, goals, opts) {
    if (!goals || (Array.isArray(goals) && goals.length === 0)) {
      return { path: [], ops: 0, cost: 0, incomplete: false };
    }
    const goalList = (Array.isArray(goals) ? goals : [goals])
      .filter(Boolean)
      .map((g) => {
        const p = g.pos || g;
        return { room: p.roomName, x: p.x | 0, y: p.y | 0, range: Number(g.range) || 0 };
      });
    if (!goalList.length) return { path: [], ops: 0, cost: 0, incomplete: false };
    const cleanOpts = {};
    let roomCb;
    if (opts && typeof opts === 'object') {
      if (typeof opts.roomCallback === 'function') roomCb = opts.roomCallback;
      const pc = sanitizeNumOpt(opts.plainCost, 254);
      const sc = sanitizeNumOpt(opts.swampCost, 254);
      const mo = sanitizeNumOpt(opts.maxOps, 0xffffffff);
      const mr = sanitizeNumOpt(opts.maxRooms, 64);
      const mc = sanitizeNumOpt(opts.maxCost, 0xffffffff);
      const hw = sanitizeNumOpt(opts.heuristicWeight, 9.0);
      if (pc !== undefined) cleanOpts.plainCost = pc;
      if (sc !== undefined) cleanOpts.swampCost = sc;
      if (opts.flee !== undefined) cleanOpts.flee = !!opts.flee;
      if (mo !== undefined) cleanOpts.maxOps = mo;
      if (mr !== undefined) cleanOpts.maxRooms = mr;
      if (mc !== undefined) cleanOpts.maxCost = mc;
      if (hw !== undefined) cleanOpts.heuristicWeight = hw;
    }
    const req = {
      origin: { room: origin.roomName, x: origin.x | 0, y: origin.y | 0 },
      goals: goalList,
      opts: cleanOpts,
    };
    const res = JSON.parse(__overtick_pathfind(JSON.stringify(req), roomCb));
    res.path = res.path.map((p) => new RoomPosition(p.x, p.y, p.room));
    return res;
  },
};

function actorMoveByPath(actor, path) {
  if (typeof path === 'string') path = Room.deserializePath(path);
  else if (!Array.isArray(path)) return ERR_INVALID_ARGS;
  if (!path.length) return ERR_NOT_FOUND;
  if (path[0] instanceof RoomPosition) {
    const idx = path.findIndex((p) => p.isEqualTo(actor.pos));
    const next = idx >= 0 ? path[idx + 1] : path[0];
    if (!next) return ERR_NOT_FOUND;
    if (idx < 0 && !actor.pos.isNearTo(next)) return ERR_NOT_FOUND;
    return actor.move(actor.pos.getDirectionTo(next));
  }
  const step = path.find(
    (s) =>
      (!s.roomName || s.roomName === actor.pos.roomName)
      && s.x - (s.dx || 0) === actor.pos.x
      && s.y - (s.dy || 0) === actor.pos.y,
  );
  if (!step) return ERR_NOT_FOUND;
  return actor.move(step.direction || actor.pos.getDirectionTo(step.x, step.y));
}

function drawMoveVisual(actor, pathSteps, style) {
  if (!style || !actor.room || !actor.room.visual || !pathSteps.length) return;
  const merged = Object.assign(
    { fill: 'transparent', stroke: '#fff', lineStyle: 'dashed', strokeWidth: 0.15, opacity: 0.1 },
    style,
  );
  const pts = [[actor.pos.x, actor.pos.y]];
  for (const p of pathSteps) {
    if (p.roomName && p.roomName !== actor.pos.roomName) break;
    pts.push([p.x, p.y]);
  }
  if (pts.length > 1) actor.room.visual.poly(pts, merged);
}

function actorMoveTo(actor, firstArg, secondArg, thirdArg) {
  if (!actor.my) return ERR_NOT_OWNER;
  if (actor.spawning) return ERR_BUSY;
  if (actor instanceof Creep && actor.getActiveBodyparts(MOVE) === 0) return ERR_NO_BODYPART;
  const isXY = typeof firstArg === 'number' && typeof secondArg === 'number';
  const targetPos = isXY
    ? new RoomPosition(firstArg, secondArg, actor.pos.roomName)
    : firstArg && firstArg.pos
      ? firstArg.pos
      : firstArg;
  const opts = isXY ? thirdArg : secondArg;
  if (!targetPos || typeof targetPos.x !== 'number' || typeof targetPos.y !== 'number') {
    return ERR_INVALID_TARGET;
  }
  const destRoom = targetPos.roomName || actor.pos.roomName;
  const dest = new RoomPosition(targetPos.x, targetPos.y, destRoom);
  const range = opts && opts.range !== undefined ? Math.max(0, Number(opts.range) || 0) : 0;
  if (actor.pos.getRangeTo(dest) <= range) return OK;

  const reuse = opts && opts.reusePath !== undefined ? Number(opts.reusePath) : 5;
  const serializeMem = !(opts && opts.serializeMemory === false);
  const mem = reuse > 0 && actor.my && actor.memory && typeof actor.memory === 'object' ? actor.memory : null;
  if (mem && mem._move) {
    const mv = mem._move;
    const validCache =
      mv.dest
      && mv.dest.x === dest.x
      && mv.dest.y === dest.y
      && mv.dest.room === dest.roomName
      && mv.room === actor.pos.roomName
      && globalThis.Game.time <= mv.time + reuse;
    if (validCache) {
      const steps = typeof mv.path === 'string' ? Room.deserializePath(mv.path) : Array.isArray(mv.path) ? mv.path : [];
      if (steps.length) {
        if (opts && opts.visualizePathStyle) drawMoveVisual(actor, steps, opts.visualizePathStyle);
        if (actor.fatigue > 0) return ERR_TIRED;
        const code = actorMoveByPath(actor, steps);
        if (code === OK) return OK;
      }
    }
    delete mem._move;
  }
  if (actor.fatigue > 0) return ERR_TIRED;
  if (opts && opts.noPathFinding) return ERR_NOT_FOUND;

  const searchOpts = {
    plainCost: (opts && opts.plainCost) || (opts && opts.ignoreRoads ? 1 : 2),
    swampCost: (opts && opts.swampCost) || (opts && opts.ignoreRoads ? 5 : 10),
    maxOps:
      opts && opts.maxOps !== undefined
        ? opts.maxOps
        : destRoom !== actor.pos.roomName && (!opts || opts.maxRooms !== 1)
          ? 20000
          : 2000,
    maxRooms: opts && opts.maxRooms !== undefined ? opts.maxRooms : 16,
    roomCallback: (rn) => {
      let cm = buildDefaultCostMatrix(rn, opts);
      if (opts && typeof opts.costCallback === 'function') {
        const ret = opts.costCallback(rn, cm);
        if (ret instanceof CostMatrix) cm = ret;
      }
      return cm;
    },
  };
  const searchRange = Math.max(1, range);
  const res = globalThis.PathFinder.search(actor.pos, { pos: dest, range: searchRange }, searchOpts);
  if (
    !range
    && ((res.path.length
      && res.path[res.path.length - 1].isNearTo(dest)
      && !res.path[res.path.length - 1].isEqualTo(dest))
      || (!res.path.length && actor.pos.isNearTo(dest)))
  ) {
    res.path.push(dest);
  }
  if (!res.path.length) return ERR_NO_PATH;

  if (opts && opts.visualizePathStyle) drawMoveVisual(actor, res.path, opts.visualizePathStyle);
  if (mem) {
    const localSteps = [];
    let prevX = actor.pos.x;
    let prevY = actor.pos.y;
    for (const p of res.path) {
      if (p.roomName !== actor.pos.roomName) break;
      const dx = p.x - prevX;
      const dy = p.y - prevY;
      const direction = new RoomPosition(prevX, prevY, actor.pos.roomName).getDirectionTo(p.x, p.y);
      localSteps.push({ x: p.x, y: p.y, dx, dy, direction });
      prevX = p.x;
      prevY = p.y;
    }
    if (localSteps.length) {
      mem._move = {
        dest: { x: dest.x, y: dest.y, room: dest.roomName },
        time: globalThis.Game.time,
        path: serializeMem ? Room.serializePath(localSteps) : localSteps,
        room: actor.pos.roomName,
      };
    }
  }
  return actor.move(actor.pos.getDirectionTo(res.path[0]));
}

function creepAct(creep, action) {
  return submitIntent(creep.room.name, { Creep: { actor: creep.id, action } });
}

Object.assign(Creep.prototype, {
  getActiveBodyparts(type) {
    let n = 0;
    for (let i = 0; i < this.body.length; i++) {
      if (this.body[i].type === type && this.body[i].hits > 0) n++;
    }
    return n;
  },
  notifyWhenAttacked(enabled) {
    if (!this.my) return ERR_NOT_OWNER;
    if (this.spawning) return ERR_BUSY;
    if (typeof enabled !== 'boolean') return ERR_INVALID_ARGS;
    return OK;
  },
  cancelOrder(methodName) {
    return this.room ? __overtick_cancel_order(this.room.name, this.id, String(methodName)) : ERR_NOT_FOUND;
  },
  toString() { return `[creep ${this.name}]`; },
  move(target) {
    if (typeof target === 'number') {
      const d = DIR_TO_ENUM[target];
      return d ? creepAct(this, { Move: d }) : ERR_INVALID_ARGS;
    }
    if (target && target.id) return creepAct(this, { MoveToCreep: target.id });
    return ERR_INVALID_ARGS;
  },
  moveTo(first, second, third) { return actorMoveTo(this, first, second, third); },
  moveByPath(path) { return actorMoveByPath(this, path); },
  pull(t) { return t && t.id ? creepAct(this, { Pull: t.id }) : ERR_INVALID_TARGET; },
  harvest(t) { return t && t.id ? creepAct(this, { Harvest: t.id }) : ERR_INVALID_TARGET; },
  attack(t) { return t && t.id ? creepAct(this, { Attack: t.id }) : ERR_INVALID_TARGET; },
  rangedAttack(t) { return t && t.id ? creepAct(this, { RangedAttack: t.id }) : ERR_INVALID_TARGET; },
  rangedMassAttack() { return creepAct(this, 'RangedMassAttack'); },
  heal(t) { return t && t.id ? creepAct(this, { Heal: t.id }) : ERR_INVALID_TARGET; },
  rangedHeal(t) { return t && t.id ? creepAct(this, { RangedHeal: t.id }) : ERR_INVALID_TARGET; },
  build(t) { return t && t.id ? creepAct(this, { Build: t.id }) : ERR_INVALID_TARGET; },
  repair(t) { return t && t.id ? creepAct(this, { Repair: t.id }) : ERR_INVALID_TARGET; },
  dismantle(t) { return t && t.id ? creepAct(this, { Dismantle: t.id }) : ERR_INVALID_TARGET; },
  claimController(t) { return t && t.id ? creepAct(this, { ClaimController: t.id }) : ERR_INVALID_TARGET; },
  upgradeController(t) { return t && t.id ? creepAct(this, { UpgradeController: t.id }) : ERR_INVALID_TARGET; },
  reserveController(t) { return t && t.id ? creepAct(this, { ReserveController: t.id }) : ERR_INVALID_TARGET; },
  attackController(t) { return t && t.id ? creepAct(this, { AttackController: t.id }) : ERR_INVALID_TARGET; },
  generateSafeMode(t) { return t && t.id ? creepAct(this, { GenerateSafeMode: t.id }) : ERR_INVALID_TARGET; },
  signController(t, text) {
    return t && t.id
      ? creepAct(this, { SignController: { target: t.id, text: String(text) } })
      : ERR_INVALID_TARGET;
  },
  drop(resource, amount) {
    return creepAct(this, { Drop: { resource, amount: amount === undefined ? null : amount } });
  },
  pickup(t) { return t && t.id ? creepAct(this, { Pickup: t.id }) : ERR_INVALID_TARGET; },
  transfer(t, resource, amount) {
    return t && t.id
      ? creepAct(this, { Transfer: { target: t.id, resource, amount: amount === undefined ? null : amount } })
      : ERR_INVALID_TARGET;
  },
  withdraw(t, resource, amount) {
    return t && t.id
      ? creepAct(this, { Withdraw: { target: t.id, resource, amount: amount === undefined ? null : amount } })
      : ERR_INVALID_TARGET;
  },
  say(msg, isPublic) { return creepAct(this, { Say: { message: String(msg), is_public: !!isPublic } }); },
  suicide() { return creepAct(this, 'Suicide'); },
});

Object.assign(Structure.prototype, {
  isActive() { return !this._off; },
  notifyWhenAttacked(enabled) {
    if (this.my === false) return ERR_NOT_OWNER;
    if (typeof enabled !== 'boolean') return ERR_INVALID_ARGS;
    return OK;
  },
  destroy() { return submitIntent(this.room.name, { Room: { DestroyStructure: this.id } }); },
  toString() { return `[structure (${this.structureType}) #${this.id}]`; },
});

function Spawning(spawn, rawSpawning, now) {
  this.name = rawSpawning.name;
  this.needTime = rawSpawning.need_time;
  this.remainingTime = rawSpawning.spawn_time - now;
  this.directions = rawSpawning.directions && rawSpawning.directions.length
    ? rawSpawning.directions.map((d) => ENUM_TO_DIR[d] || d)
    : undefined;
  Object.defineProperty(this, 'spawn', { value: spawn, enumerable: false, configurable: true });
}
Spawning.prototype.cancel = function () {
  return submitIntent(this.spawn.room.name, { Spawn: { actor: this.spawn.id, action: 'CancelSpawning' } });
};
Spawning.prototype.setDirections = function (directions) {
  if (!Array.isArray(directions) || !directions.length) return ERR_INVALID_ARGS;
  const dirs = [];
  for (const d of directions) {
    const mapped = DIR_TO_ENUM[d];
    if (!mapped) return ERR_INVALID_ARGS;
    dirs.push(mapped);
  }
  return submitIntent(this.spawn.room.name, { Spawn: { actor: this.spawn.id, action: { SetDirections: dirs } } });
};
StructureSpawn.Spawning = Spawning;

Object.assign(StructureSpawn.prototype, {
  toString() { return `[spawn ${this.name}]`; },
  spawnCreep(body, name, opts) {
    if (!Array.isArray(body) || !body.length || body.length > 50 || typeof name !== 'string' || !name || name.length > 100) {
      if (!this.my) return ERR_NOT_OWNER;
      return ERR_INVALID_ARGS;
    }
    const mapped = [];
    for (const p of body) {
      const m = BODY_TO_ENUM[p];
      if (!m) return ERR_INVALID_ARGS;
      mapped.push(m);
    }
    const dirs = [];
    if (opts && opts.directions !== undefined) {
      if (!Array.isArray(opts.directions) || !opts.directions.length) return ERR_INVALID_ARGS;
      for (const d of opts.directions) {
        const m = DIR_TO_ENUM[d];
        if (!m) return ERR_INVALID_ARGS;
        dirs.push(m);
      }
    }
    let structs = [];
    if (opts && opts.energyStructures !== undefined) {
      if (!Array.isArray(opts.energyStructures)) return ERR_INVALID_ARGS;
      structs = opts.energyStructures.map((e) => (e && e.id ? e.id : e)).filter(Boolean);
    }
    if (opts && opts.dryRun) {
      if (!this.my) return ERR_NOT_OWNER;
      if (this.spawning) return ERR_BUSY;
      if (!this.isActive()) return ERR_RCL_NOT_ENOUGH;
      if (globalThis.Game.creeps[name]) return ERR_NAME_EXISTS;
      const cost = mapped.reduce((a, p) => a + (globalThis.BODYPART_COST[p] || 0), 0);
      let avail = this.room.energyAvailable;
      if (opts.energyStructures !== undefined) {
        avail = 0;
        const seen = new Set();
        for (const e of opts.energyStructures) {
          if (e && e.id && !seen.has(e.id) && e.store) {
            seen.add(e.id);
            avail += e.store[RESOURCE_ENERGY] || 0;
          }
        }
      }
      return avail >= cost ? OK : ERR_NOT_ENOUGH_ENERGY;
    }
    const code = submitIntent(this.room.name, {
      Spawn: {
        actor: this.id,
        action: {
          SpawnCreep: { name, body: mapped, directions: dirs, energy_structures: structs },
        },
      },
    });
    if (code === OK) {
      if (!globalThis.Memory.creeps) globalThis.Memory.creeps = {};
      if (opts && opts.memory && typeof opts.memory === 'object') {
        globalThis.Memory.creeps[name] = opts.memory;
      } else if (!globalThis.Memory.creeps[name]) {
        globalThis.Memory.creeps[name] = {};
      }
      const placeholder = Object.create(Creep.prototype);
      const cap = mapped.filter((p) => p === CARRY).length * 50;
      const pStore = makeStore({ held: [], capacity: { General: cap } }, false);
      Object.assign(placeholder, {
        name,
        spawning: true,
        my: true,
        owner: this.owner,
        pos: this.pos,
        room: this.room,
        body: mapped.map((type) => ({ type, hits: 100 })),
        ticksToLive: globalThis.CREEP_LIFE_TIME || 1500,
        hits: mapped.length * 100,
        hitsMax: mapped.length * 100,
        fatigue: 0,
        store: pStore,
        carry: pStore,
        carryCapacity: cap,
        saying: undefined,
        effects: [],
      });
      bindEntityMemory(placeholder, 'creeps', name, true);
      globalThis.Game.creeps[name] = placeholder;
    }
    return code;
  },
  canCreateCreep(body, name) {
    return this.spawnCreep(body, name || `Creep_${globalThis.Game.time}`, { dryRun: true });
  },
  createCreep(body, name, memory) {
    const cname = name || `Creep_${globalThis.Game.time}_${Math.floor(Math.random() * 10000)}`;
    const code = this.spawnCreep(body, cname, { memory });
    return code === OK ? cname : code;
  },
  renewCreep(t) {
    return t && t.id
      ? submitIntent(this.room.name, { Spawn: { actor: this.id, action: { RenewCreep: t.id } } })
      : ERR_INVALID_TARGET;
  },
  recycleCreep(t) {
    return t && t.id
      ? submitIntent(this.room.name, { Spawn: { actor: this.id, action: { RecycleCreep: t.id } } })
      : ERR_INVALID_TARGET;
  },
});

Object.assign(StructureController.prototype, {
  unclaim() { return submitIntent(this.room.name, { Controller: { actor: this.id, action: 'Unclaim' } }); },
  activateSafeMode() { return submitIntent(this.room.name, { Controller: { actor: this.id, action: 'ActivateSafeMode' } }); },
});
Object.assign(StructureTower.prototype, {
  attack(t) { return t && t.id ? submitIntent(this.room.name, { Tower: { actor: this.id, action: { Attack: t.id } } }) : ERR_INVALID_TARGET; },
  heal(t) { return t && t.id ? submitIntent(this.room.name, { Tower: { actor: this.id, action: { Heal: t.id } } }) : ERR_INVALID_TARGET; },
  repair(t) { return t && t.id ? submitIntent(this.room.name, { Tower: { actor: this.id, action: { Repair: t.id } } }) : ERR_INVALID_TARGET; },
});
Object.assign(StructureLink.prototype, {
  transferEnergy(t, amount) {
    return t && t.id
      ? submitIntent(this.room.name, { LinkTransfer: { actor: this.id, target: t.id, amount: amount === undefined ? null : amount } })
      : ERR_INVALID_TARGET;
  },
});
Object.assign(StructureRampart.prototype, {
  setPublic(isPublic) { return submitIntent(this.room.name, { SetPublic: { actor: this.id, is_public: !!isPublic } }); },
});
Object.assign(StructureTerminal.prototype, {
  send(resource, amount, targetRoom, description) {
    if (description !== undefined && (typeof description !== 'string' || description.length > 100)) return ERR_INVALID_ARGS;
    return submitIntent(this.room.name, { TerminalSend: { actor: this.id, resource, amount, target_room: String(targetRoom) } });
  },
});
Object.assign(StructureObserver.prototype, {
  observeRoom(targetRoom) { return submitIntent(this.room.name, { ObserveRoom: { actor: this.id, target_room: String(targetRoom) } }); },
});
Object.assign(StructurePowerSpawn.prototype, {
  processPower() { return submitIntent(this.room.name, { ProcessPower: { actor: this.id } }); },
});
Object.assign(StructureNuker.prototype, {
  launchNuke(pos) {
    if (!pos) return ERR_INVALID_ARGS;
    const encoded = encodePos(pos.x, pos.y);
    if (encoded === null) return ERR_INVALID_ARGS;
    return submitIntent(this.room.name, { LaunchNuke: { actor: this.id, target_room: pos.roomName, target_pos: encoded } });
  },
});
Object.assign(StructureLab.prototype, {
  runReaction(l1, l2) {
    return l1 && l1.id && l2 && l2.id
      ? submitIntent(this.room.name, { Lab: { actor: this.id, action: { RunReaction: { lab1: l1.id, lab2: l2.id } } } })
      : ERR_INVALID_TARGET;
  },
  reverseReaction(l1, l2) {
    return l1 && l1.id && l2 && l2.id
      ? submitIntent(this.room.name, { Lab: { actor: this.id, action: { ReverseReaction: { lab1: l1.id, lab2: l2.id } } } })
      : ERR_INVALID_TARGET;
  },
  boostCreep(creep, bodyPartsCount) {
    return creep && creep.id
      ? submitIntent(this.room.name, { Lab: { actor: this.id, action: { BoostCreep: { target: creep.id, body_parts_count: bodyPartsCount === undefined ? null : bodyPartsCount } } } })
      : ERR_INVALID_TARGET;
  },
  unboostCreep(creep) {
    return creep && creep.id
      ? submitIntent(this.room.name, { Lab: { actor: this.id, action: { UnboostCreep: creep.id } } })
      : ERR_INVALID_TARGET;
  },
});
Object.assign(StructureFactory.prototype, {
  produce(resource) { return submitIntent(this.room.name, { FactoryProduce: { actor: this.id, resource } }); },
});
Object.assign(StructureTerminalNode.prototype, {
  isActive() { return !!this._nodeActive; },
});
Object.assign(ConstructionSite.prototype, {
  remove() { return submitIntent(this.room.name, { Room: { RemoveConstructionSite: this.id } }); },
  toString() { return `[construction site (${this.structureType}) #${this.id}]`; },
});
Object.assign(Source.prototype, { toString() { return `[source #${this.id}]`; } });
Object.assign(Mineral.prototype, { toString() { return `[mineral (${this.mineralType}) #${this.id}]`; } });
Object.assign(Deposit.prototype, { toString() { return `[deposit (${this.depositType}) #${this.id}]`; } });
Object.assign(Resource.prototype, { toString() { return `[resource (${this.resourceType}) #${this.id}]`; } });
Object.assign(Tombstone.prototype, { toString() { return `[tombstone #${this.id}]`; } });
Object.assign(Ruin.prototype, { toString() { return `[ruin (${this.structure && this.structure.structureType}) #${this.id}]`; } });
Object.assign(Nuke.prototype, { toString() { return `[nuke #${this.id}]`; } });
Object.assign(Store.prototype, { toString() { return '[store]'; } });
Object.assign(Flag.prototype, {
  toString() { return `[flag ${this.name}]`; },
  remove() { return submitGlobalIntent({ Flag: { Remove: { name: this.name } } }); },
  setPosition(first, second) {
    const p = typeof first === 'object' ? (first.pos || first) : new RoomPosition(first, second, this.pos.roomName);
    const encoded = encodePos(p.x, p.y);
    if (encoded === null) return ERR_INVALID_ARGS;
    return submitGlobalIntent({ Flag: { SetPosition: { name: this.name, room: p.roomName, pos: encoded } } });
  },
  setColor(c, sc) {
    const ce = COLOR_TO_ENUM[c];
    const sce = COLOR_TO_ENUM[sc === undefined ? c : sc];
    if (!ce || !sce) return ERR_INVALID_ARGS;
    return submitGlobalIntent({ Flag: { SetColor: { name: this.name, color: ce, secondary_color: sce } } });
  },
});

const STORE_STRUCTURE_TYPES = new Set([
  'container', 'extension', 'lab', 'link', 'powerSpawn', 'storage', 'terminal', 'tower', 'spawn', 'nuker', 'factory',
]);

function wrapCreep(raw, room, myUserId, rawEffects) {
  const c = Object.create(Creep.prototype);
  const store = makeStore(raw.store, false);
  const body = (raw.body || []).map((p) => {
    const part = { type: p.kind, hits: p.hits };
    if (p.boost != null) part.boost = p.boost;
    return part;
  });
  Object.assign(c, {
    id: raw.id,
    name: raw.name,
    my: raw.owner === myUserId,
    owner: { username: usernameOf(raw.owner) },
    pos: posFromPacked(raw.pos, room.name),
    room,
    body,
    hits: raw.hits,
    hitsMax: raw.hits_max,
    fatigue: raw.fatigue,
    spawning: raw.spawning,
    store,
    carry: store,
    carryCapacity: store.getCapacity() || 0,
    saying: raw.say && (raw.say.is_public || raw.owner === myUserId) ? raw.say.message : undefined,
    effects: hydrateEffects(rawEffects, raw.id),
    ticksToLive: raw.age_time != null ? raw.age_time - globalThis.Game.time : undefined,
  });
  bindEntityMemory(c, 'creeps', raw.name, true);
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

function wrapStructure(raw, room, myUserId, rawEffects, powerEnabled) {
  const stype = structureTypeFromData(raw.data);
  const s = Object.create(STRUCTURE_PROTOTYPES[stype] || Structure.prototype);
  const hasStore = STORE_STRUCTURE_TYPES.has(stype);
  const store = makeStore(raw.store, stype === 'lab');
  const now = globalThis.Game.time;
  const indestructible = stype === 'controller' || stype === 'keeperLair' || stype === 'portal';
  Object.assign(s, {
    id: raw.id,
    structureType: stype,
    my: raw.owner == null ? undefined : raw.owner === myUserId,
    owner: raw.owner != null ? { username: usernameOf(raw.owner) } : undefined,
    pos: posFromPacked(raw.pos, room.name),
    room,
    hits: indestructible ? undefined : raw.hits,
    hitsMax: indestructible ? undefined : raw.hits_max,
    effects: hydrateEffects(rawEffects, raw.id),
  });
  if (hasStore) s.store = store;
  Object.defineProperty(s, '_off', { value: !!raw.off, enumerable: false, configurable: true });
  if (raw.data && raw.data.Spawn) {
    s.name = raw.data.Spawn.name;
    s.energy = store[RESOURCE_ENERGY] || 0;
    s.energyCapacity = store.getCapacity(RESOURCE_ENERGY) || 0;
    bindEntityMemory(s, 'spawns', s.name, true);
    s.spawning = raw.data.Spawn.spawning ? new Spawning(s, raw.data.Spawn.spawning, now) : null;
  } else if (raw.data && raw.data.Controller) {
    const c = raw.data.Controller;
    s.level = c.level;
    s.progress = c.level > 0 ? c.progress : undefined;
    s.progressTotal = globalThis.CONTROLLER_LEVELS && globalThis.CONTROLLER_LEVELS[c.level];
    s.ticksToDowngrade = c.downgrade_time != null ? Math.max(0, c.downgrade_time - now) : undefined;
    s.safeMode = c.safe_mode != null && c.safe_mode > now ? c.safe_mode - now : undefined;
    s.safeModeAvailable = c.safe_mode_available;
    s.safeModeCooldown = c.safe_mode_cooldown != null && c.safe_mode_cooldown > now ? c.safe_mode_cooldown - now : undefined;
    s.upgradeBlocked = c.upgrade_blocked != null && c.upgrade_blocked > now ? c.upgrade_blocked - now : undefined;
    s.reservation = c.reservation
      ? { username: usernameOf(c.reservation.user), ticksToEnd: Math.max(0, c.reservation.end_time - now) }
      : undefined;
    s.sign = c.sign
      ? { username: usernameOf(c.sign.user), text: c.sign.text, time: c.sign.time, datetime: new Date(c.sign.time * 1000) }
      : undefined;
    s.isPowerEnabled = !!powerEnabled;
  } else if (stype === 'tower') {
    s.energy = store[RESOURCE_ENERGY] || 0;
    s.energyCapacity = store.getCapacity(RESOURCE_ENERGY) || 0;
  } else if (raw.data && raw.data.Link) {
    s.energy = store[RESOURCE_ENERGY] || 0;
    s.energyCapacity = store.getCapacity(RESOURCE_ENERGY) || 0;
    s.cooldown = raw.data.Link.cooldown;
  } else if (raw.data && raw.data.Rampart) {
    s.isPublic = raw.data.Rampart.is_public;
    s.ticksToDecay = Math.max(0, raw.data.Rampart.next_decay_time - now);
  } else if (raw.data && raw.data.Road) {
    s.ticksToDecay = Math.max(0, raw.data.Road.next_decay_time - now);
  } else if (raw.data && raw.data.Container) {
    s.ticksToDecay = Math.max(0, raw.data.Container.next_decay_time - now);
    s.storeCapacity = store.getCapacity() || 0;
  } else if (stype === 'storage') {
    s.storeCapacity = store.getCapacity() || 0;
  } else if (raw.data && raw.data.Terminal) {
    s.cooldown = Math.max(0, raw.data.Terminal.cooldown_time - now);
    s.storeCapacity = store.getCapacity() || 0;
  } else if (stype === 'powerSpawn') {
    s.energy = store[RESOURCE_ENERGY] || 0;
    s.energyCapacity = store.getCapacity(RESOURCE_ENERGY) || 0;
    s.power = store[RESOURCE_POWER] || 0;
    s.powerCapacity = store.getCapacity(RESOURCE_POWER) || 0;
  } else if (raw.data && raw.data.Nuker) {
    s.cooldown = Math.max(0, raw.data.Nuker.cooldown_time - now);
    s.energy = store[RESOURCE_ENERGY] || 0;
    s.energyCapacity = store.getCapacity(RESOURCE_ENERGY) || 0;
    s.ghodium = store[RESOURCE_GHODIUM] || 0;
    s.ghodiumCapacity = store.getCapacity(RESOURCE_GHODIUM) || 0;
  } else if (raw.data && raw.data.Lab) {
    const heldMineral = (raw.store && Array.isArray(raw.store.held) ? raw.store.held : []).find(
      ([r, a]) => r !== RESOURCE_ENERGY && a > 0,
    );
    s.cooldown = Math.max(0, raw.data.Lab.cooldown_time - now);
    s.mineralType = heldMineral ? heldMineral[0] : undefined;
    s.mineralAmount = heldMineral ? heldMineral[1] : 0;
    s.mineralCapacity = LAB_MINERAL_CAPACITY || 3000;
    s.energy = store[RESOURCE_ENERGY] || 0;
    s.energyCapacity = store.getCapacity(RESOURCE_ENERGY) || 0;
  } else if (raw.data && raw.data.Factory) {
    s.level = raw.data.Factory.level > 0 ? raw.data.Factory.level : undefined;
    s.cooldown = Math.max(0, raw.data.Factory.cooldown_time - now);
    s.storeCapacity = store.getCapacity() || 0;
  } else if (raw.data && raw.data.Extractor) {
    s.cooldown = raw.data.Extractor.cooldown || 0;
  } else if (raw.data && raw.data.PowerBank) {
    s.my = false;
    s.owner = { username: 'Power Bank' };
    s.power = store[RESOURCE_POWER] || 0;
    s.ticksToDecay = Math.max(0, raw.data.PowerBank.decay_time - now);
  } else if (raw.data && raw.data.Portal) {
    s.destination = posFromPacked(raw.data.Portal.destination_pos, raw.data.Portal.destination_room);
    s.ticksToDecay = raw.data.Portal.decay_time != null ? Math.max(0, raw.data.Portal.decay_time - now) : undefined;
  } else if (raw.data && raw.data.KeeperLair) {
    s.my = false;
    s.owner = { username: 'Source Keeper' };
    s.ticksToSpawn = raw.data.KeeperLair.next_spawn_time != null ? Math.max(0, raw.data.KeeperLair.next_spawn_time - now) : undefined;
  } else if (raw.data && raw.data.InvaderCore) {
    s.level = raw.data.InvaderCore.level;
    s.ticksToDeploy = raw.data.InvaderCore.deploy_time != null ? Math.max(0, raw.data.InvaderCore.deploy_time - now) : undefined;
    s.spawning = raw.data.InvaderCore.spawning
      ? {
          name: raw.data.InvaderCore.spawning.name,
          needTime: raw.data.InvaderCore.spawning.need_time,
          remainingTime: raw.data.InvaderCore.spawning.spawn_time - now,
        }
      : null;
  } else if (raw.data && raw.data.TerminalNode) {
    Object.defineProperty(s, '_nodeActive', { value: !!raw.data.TerminalNode.active, enumerable: false, configurable: true });
  } else if (stype === 'extension') {
    s.energy = store[RESOURCE_ENERGY] || 0;
    s.energyCapacity = store.getCapacity(RESOURCE_ENERGY) || 0;
  }
  return s;
}

const ATTACK_TYPE_MAP = {
  Melee: 1, Ranged: 2, RangedMass: 3, Dismantle: 4, HitBack: 5, Nuke: 6,
};
const HEAL_TYPE_MAP = { Melee: 1, Ranged: 2 };

function hydrateEventLog(rawEvents) {
  if (!Array.isArray(rawEvents) || !rawEvents.length) return [];
  const out = [];
  for (const ev of rawEvents) {
    const oid = ev.object_id;
    const k = ev.kind;
    if (k === 'AttackController') {
      out.push({ event: globalThis.EVENT_ATTACK_CONTROLLER || 3, objectId: oid, data: {} });
    } else if (k && k.Attack) {
      out.push({
        event: globalThis.EVENT_ATTACK || 1,
        objectId: oid,
        data: {
          targetId: k.Attack.target_id,
          damage: k.Attack.damage,
          attackType: ATTACK_TYPE_MAP[k.Attack.attack_type] || 1,
        },
      });
    } else if (k && k.ObjectDestroyed) {
      const ot = k.ObjectDestroyed.object_type;
      const typeStr = ot === 'Creep' ? 'creep' : (ot && ot.Structure) || 'structure';
      out.push({ event: globalThis.EVENT_OBJECT_DESTROYED || 2, objectId: oid, data: { type: typeStr } });
    } else if (k && k.Build) {
      const b = k.Build;
      const xy = typeof b.pos === 'number' ? { x: b.pos % 50, y: Math.floor(b.pos / 50) } : { x: 0, y: 0 };
      out.push({
        event: globalThis.EVENT_BUILD || 4,
        objectId: oid,
        data: {
          targetId: b.target_id,
          amount: b.amount,
          structureType: b.structure_type,
          x: xy.x,
          y: xy.y,
          incomplete: !!b.incomplete,
        },
      });
    } else if (k && k.Harvest) {
      out.push({
        event: globalThis.EVENT_HARVEST || 5,
        objectId: oid,
        data: { targetId: k.Harvest.target_id, amount: k.Harvest.amount },
      });
    } else if (k && k.Heal) {
      out.push({
        event: globalThis.EVENT_HEAL || 6,
        objectId: oid,
        data: {
          targetId: k.Heal.target_id,
          amount: k.Heal.amount,
          healType: HEAL_TYPE_MAP[k.Heal.heal_type] || 1,
        },
      });
    } else if (k && k.Repair) {
      out.push({
        event: globalThis.EVENT_REPAIR || 7,
        objectId: oid,
        data: {
          targetId: k.Repair.target_id,
          amount: k.Repair.amount,
          energySpent: k.Repair.energy_spent,
        },
      });
    } else if (k && k.ReserveController) {
      out.push({
        event: globalThis.EVENT_RESERVE_CONTROLLER || 8,
        objectId: oid,
        data: { amount: k.ReserveController.amount },
      });
    } else if (k && k.UpgradeController) {
      out.push({
        event: globalThis.EVENT_UPGRADE_CONTROLLER || 9,
        objectId: oid,
        data: {
          amount: k.UpgradeController.amount,
          energySpent: k.UpgradeController.energy_spent,
        },
      });
    } else if (k && k.Exit) {
      const xy = typeof k.Exit.pos === 'number' ? { x: k.Exit.pos % 50, y: Math.floor(k.Exit.pos / 50) } : { x: 0, y: 0 };
      out.push({
        event: globalThis.EVENT_EXIT || 10,
        objectId: oid,
        data: { room: k.Exit.room, x: xy.x, y: xy.y },
      });
    } else if (k && k.Power) {
      out.push({
        event: globalThis.EVENT_POWER || 11,
        objectId: oid,
        data: { power: ENUM_TO_POWER[k.Power.power] || k.Power.power, targetId: k.Power.target_id || undefined },
      });
    } else if (k && k.Transfer) {
      out.push({
        event: globalThis.EVENT_TRANSFER || 12,
        objectId: oid,
        data: {
          targetId: k.Transfer.target_id,
          resourceType: k.Transfer.resource_type,
          amount: k.Transfer.amount,
        },
      });
    }
  }
  return out;
}

function hydrateRoom(roomName, raw, myUserId, objById, creepsMap, spawnsMap, structsMap, sitesMap) {
  const room = Object.create(Room.prototype);
  const now = globalThis.Game.time;
  const rawEffects = raw.effects || {};
  Object.assign(room, {
    name: roomName,
    controller: undefined,
    storage: undefined,
    terminal: undefined,
    energyAvailable: 0,
    energyCapacityAvailable: 0,
  });
  bindEntityMemory(room, 'rooms', roomName);
  const sources = (raw.sources || []).map((src) => {
    const o = Object.assign(Object.create(Source.prototype), {
      id: src.id,
      pos: posFromPacked(src.pos, roomName),
      room,
      energy: src.energy,
      energyCapacity: src.energy_capacity,
      ticksToRegeneration: src.next_regeneration_time != null ? Math.max(0, src.next_regeneration_time - now) : undefined,
      effects: hydrateEffects(rawEffects, src.id),
    });
    objById[o.id] = o;
    return o;
  });
  const structures = (raw.structures || []).map((st) => {
    const o = wrapStructure(st, room, myUserId, rawEffects, raw.power_enabled);
    objById[o.id] = o;
    if (o.my) structsMap[o.id] = o;
    if (o.structureType === 'controller') room.controller = o;
    if (o.structureType === 'storage') room.storage = o;
    if (o.structureType === 'terminal') room.terminal = o;
    if (o.my && o.structureType === 'spawn') spawnsMap[o.name] = o;
    if (o.my && !st.off && (o.structureType === 'spawn' || o.structureType === 'extension')) {
      room.energyAvailable += o.store.getUsedCapacity(RESOURCE_ENERGY) || 0;
      room.energyCapacityAvailable += o.store.getCapacity(RESOURCE_ENERGY) || 0;
    }
    return o;
  });
  const creeps = (raw.creeps || []).map((cr) => {
    const o = wrapCreep(cr, room, myUserId, rawEffects);
    objById[o.id] = o;
    if (o.my) creepsMap[o.name] = o;
    return o;
  });
  const sites = (raw.sites || []).map((si) => {
    const o = Object.assign(Object.create(ConstructionSite.prototype), {
      id: si.id,
      pos: posFromPacked(si.pos, roomName),
      room,
      my: si.owner === myUserId,
      owner: { username: usernameOf(si.owner) },
      structureType: si.structure_type,
      progress: si.progress,
      progressTotal: si.progress_total,
      name: si.name || undefined,
    });
    objById[o.id] = o;
    if (o.my && sitesMap) sitesMap[o.id] = o;
    return o;
  });
  const resources = (raw.resources || []).map((r) => {
    const o = Object.assign(Object.create(Resource.prototype), {
      id: r.id,
      pos: posFromPacked(r.pos, roomName),
      room,
      resourceType: r.resource_type,
      amount: r.amount,
      energy: r.resource_type === RESOURCE_ENERGY ? r.amount : undefined,
    });
    objById[o.id] = o;
    return o;
  });
  const tombstones = (raw.tombstones || []).map((t) => {
    const o = Object.assign(Object.create(Tombstone.prototype), {
      id: t.id,
      pos: posFromPacked(t.pos, roomName),
      room,
      deathTime: t.death_time,
      ticksToDecay: Math.max(0, t.decay_time - now),
      creep: {
        id: t.creep_id,
        name: t.creep_name,
        my: t.creep_owner === myUserId,
        owner: { username: usernameOf(t.creep_owner) },
        ticksToLive: t.creep_ticks_to_live,
        body: (t.creep_body || []).map((kind) => ({ type: kind, hits: 0 })),
      },
      store: makeStore(t.store, false),
    });
    objById[o.id] = o;
    return o;
  });
  const ruins = (raw.ruins || []).map((r) => {
    const o = Object.assign(Object.create(Ruin.prototype), {
      id: r.id,
      pos: posFromPacked(r.pos, roomName),
      room,
      destroyTime: r.destroy_time,
      ticksToDecay: Math.max(0, r.decay_time - now),
      structure: {
        id: r.structure_id,
        structureType: r.structure_type,
        my: r.structure_owner == null ? undefined : r.structure_owner === myUserId,
        owner: r.structure_owner != null ? { username: usernameOf(r.structure_owner) } : undefined,
      },
      store: makeStore(r.store, false),
    });
    objById[o.id] = o;
    return o;
  });
  const minerals = (raw.minerals || []).map((m) => {
    const o = Object.assign(Object.create(Mineral.prototype), {
      id: m.id,
      pos: posFromPacked(m.pos, roomName),
      room,
      mineralType: m.mineral_type,
      mineralAmount: m.amount,
      density: m.density,
      ticksToRegeneration: m.next_regeneration_time != null ? Math.max(0, m.next_regeneration_time - now) : undefined,
      effects: hydrateEffects(rawEffects, m.id),
    });
    objById[o.id] = o;
    return o;
  });
  const deposits = (raw.deposits || []).map((d) => {
    const o = Object.assign(Object.create(Deposit.prototype), {
      id: d.id,
      pos: posFromPacked(d.pos, roomName),
      room,
      depositType: d.deposit_type,
      cooldown: Math.max(0, d.cooldown_time - now),
      lastCooldown: Math.ceil(0.001 * Math.pow(d.harvested || 0, 1.2)),
      ticksToDecay: Math.max(0, d.decay_time - now),
    });
    objById[o.id] = o;
    return o;
  });
  const nukes = (raw.nukes || []).map((n) => {
    const o = Object.assign(Object.create(Nuke.prototype), {
      id: n.id,
      pos: posFromPacked(n.pos, roomName),
      room,
      launchRoomName: n.launch_room,
      timeToLand: Math.max(0, n.land_time - now),
    });
    objById[o.id] = o;
    return o;
  });
  const powerCreeps = (raw.power_creeps || []).map((pc) => {
    const o = wrapRoomPowerCreep(pc, room, myUserId, rawEffects);
    objById[o.id] = o;
    return o;
  });
  room.visual = new RoomVisual(roomName);
  Object.defineProperty(room, '_data', {
    enumerable: false,
    configurable: true,
    value: {
      sources,
      structures,
      creeps,
      powerCreeps,
      sites,
      resources,
      tombstones,
      ruins,
      minerals,
      deposits,
      nukes,
      events: hydrateEventLog(raw.events),
    },
  });
  return room;
}

const VALID_LOOK_TYPES = new Set([
  'creep', 'resource', 'source', 'mineral', 'deposit', 'structure', 'flag',
  'constructionSite', 'terrain', 'tombstone', 'powerCreep', 'ruin', 'nuke', 'energy',
]);

Object.assign(Room.prototype, {
  toString() { return `[room ${this.name}]`; },
  toJSON() {
    return {
      name: this.name,
      energyAvailable: this.energyAvailable,
      energyCapacityAvailable: this.energyCapacityAvailable,
    };
  },
  getEventLog(asRaw) {
    const ev = (this._data && this._data.events) || [];
    return asRaw ? JSON.stringify(ev) : ev.slice();
  },
  getTerrain() { return globalThis.Game.map.getRoomTerrain(this.name); },
  getPositionAt(x, y) {
    return x >= 0 && x <= 49 && y >= 0 && y <= 49 ? new RoomPosition(x, y, this.name) : null;
  },
  findExitTo(room) {
    return globalThis.Game.map.findExit(this.name, room && room.name ? room.name : room);
  },
  find(type, opts) {
    const d = this._data || {};
    const roomName = this.name;
    let list = [];
    if (type === FIND_EXIT_TOP || type === FIND_EXIT_RIGHT || type === FIND_EXIT_BOTTOM || type === FIND_EXIT_LEFT || type === FIND_EXIT) {
      const terr = this.getTerrain();
      const pushIfOpen = (x, y) => { if (!(terr.get(x, y) & 1)) list.push(new RoomPosition(x, y, roomName)); };
      if (type === FIND_EXIT_TOP || type === FIND_EXIT) for (let x = 0; x < 50; x++) pushIfOpen(x, 0);
      if (type === FIND_EXIT_BOTTOM || type === FIND_EXIT) for (let x = 0; x < 50; x++) pushIfOpen(x, 49);
      if (type === FIND_EXIT_RIGHT || type === FIND_EXIT) for (let y = 0; y < 50; y++) pushIfOpen(49, y);
      if (type === FIND_EXIT_LEFT || type === FIND_EXIT) for (let y = 0; y < 50; y++) pushIfOpen(0, y);
    } else if (type === FIND_SOURCES) list = (d.sources || []).slice();
    else if (type === FIND_SOURCES_ACTIVE) list = (d.sources || []).filter((s) => s.energy > 0);
    else if (type === FIND_CREEPS) list = (d.creeps || []).filter((c) => !c.spawning);
    else if (type === FIND_MY_CREEPS) list = (d.creeps || []).filter((c) => c.my && !c.spawning);
    else if (type === FIND_HOSTILE_CREEPS) list = (d.creeps || []).filter((c) => !c.my && !c.spawning);
    else if (type === FIND_POWER_CREEPS) list = (d.powerCreeps || []).slice();
    else if (type === FIND_MY_POWER_CREEPS) list = (d.powerCreeps || []).filter((c) => c.my);
    else if (type === FIND_HOSTILE_POWER_CREEPS) list = (d.powerCreeps || []).filter((c) => !c.my);
    else if (type === FIND_STRUCTURES) list = (d.structures || []).slice();
    else if (type === FIND_MY_STRUCTURES) list = (d.structures || []).filter((s) => s.my);
    else if (type === FIND_HOSTILE_STRUCTURES) list = (d.structures || []).filter((s) => s.my === false && s.owner);
    else if (type === FIND_MY_SPAWNS) list = (d.structures || []).filter((s) => s.my && s.structureType === 'spawn');
    else if (type === FIND_HOSTILE_SPAWNS) list = (d.structures || []).filter((s) => s.my === false && s.structureType === 'spawn');
    else if (type === FIND_CONSTRUCTION_SITES) list = (d.sites || []).slice();
    else if (type === FIND_MY_CONSTRUCTION_SITES) list = (d.sites || []).filter((s) => s.my);
    else if (type === FIND_HOSTILE_CONSTRUCTION_SITES) list = (d.sites || []).filter((s) => !s.my);
    else if (type === FIND_DROPPED_RESOURCES) list = (d.resources || []).slice();
    else if (type === FIND_TOMBSTONES) list = (d.tombstones || []).slice();
    else if (type === FIND_RUINS) list = (d.ruins || []).slice();
    else if (type === FIND_MINERALS) list = (d.minerals || []).slice();
    else if (type === FIND_DEPOSITS) list = (d.deposits || []).slice();
    else if (type === FIND_NUKES) list = (d.nukes || []).slice();
    else if (type === FIND_FLAGS) list = Object.values(globalThis.Game.flags || {}).filter((f) => f.pos.roomName === roomName);
    if (opts && opts.filter !== undefined) return globalThis._.filter(list, opts.filter);
    return list;
  },
  lookAt(first, second) {
    const x = typeof first === 'object' ? (first.pos ? first.pos.x : first.x) : first;
    const y = typeof first === 'object' ? (first.pos ? first.pos.y : first.y) : second;
    const d = this._data || {};
    const out = [];
    const at = (o) => o.pos.x === x && o.pos.y === y;
    for (const c of d.creeps || []) if (at(c)) out.push({ type: LOOK_CREEPS, creep: c });
    for (const p of d.powerCreeps || []) if (at(p)) out.push({ type: LOOK_POWER_CREEPS, powerCreep: p });
    for (const s of d.structures || []) if (at(s)) out.push({ type: LOOK_STRUCTURES, structure: s });
    for (const s of d.sources || []) if (at(s)) out.push({ type: LOOK_SOURCES, source: s });
    for (const m of d.minerals || []) if (at(m)) out.push({ type: LOOK_MINERALS, mineral: m });
    for (const dp of d.deposits || []) if (at(dp)) out.push({ type: LOOK_DEPOSITS, deposit: dp });
    for (const r of d.resources || []) {
      if (at(r)) {
        out.push({ type: LOOK_RESOURCES, resource: r });
        if (r.resourceType === RESOURCE_ENERGY) out.push({ type: LOOK_ENERGY, energy: r });
      }
    }
    for (const si of d.sites || []) if (at(si)) out.push({ type: LOOK_CONSTRUCTION_SITES, constructionSite: si });
    for (const t of d.tombstones || []) if (at(t)) out.push({ type: LOOK_TOMBSTONES, tombstone: t });
    for (const r of d.ruins || []) if (at(r)) out.push({ type: LOOK_RUINS, ruin: r });
    for (const n of d.nukes || []) if (at(n)) out.push({ type: LOOK_NUKES, nuke: n });
    for (const f of Object.values(globalThis.Game.flags || {})) {
      if (f.pos.roomName === this.name && at(f)) out.push({ type: LOOK_FLAGS, flag: f });
    }
    const tVal = this.getTerrain().get(x, y);
    out.push({ type: LOOK_TERRAIN, terrain: tVal === 1 ? 'wall' : tVal === 2 ? 'swamp' : 'plain' });
    return out;
  },
  lookForAt(type, first, second) {
    if (!VALID_LOOK_TYPES.has(type)) return ERR_INVALID_ARGS;
    return this.lookAt(first, second).filter((e) => e.type === type).map((e) => e[type]);
  },
  lookAtArea(top, left, bottom, right, asArray) {
    if (asArray) {
      const arr = [];
      for (let y = top; y <= bottom; y++) {
        for (let x = left; x <= right; x++) {
          for (const item of this.lookAt(x, y)) arr.push(Object.assign({ x, y }, item));
        }
      }
      return arr;
    }
    const grid = {};
    for (let y = top; y <= bottom; y++) {
      grid[y] = {};
      for (let x = left; x <= right; x++) grid[y][x] = this.lookAt(x, y);
    }
    return grid;
  },
  lookForAtArea(type, top, left, bottom, right, asArray) {
    if (!VALID_LOOK_TYPES.has(type)) return ERR_INVALID_ARGS;
    if (asArray) {
      const arr = [];
      for (let y = top; y <= bottom; y++) {
        for (let x = left; x <= right; x++) {
          for (const v of this.lookForAt(type, x, y)) arr.push({ type, x, y, [type]: v });
        }
      }
      return arr;
    }
    const grid = {};
    for (let y = top; y <= bottom; y++) {
      grid[y] = {};
      for (let x = left; x <= right; x++) {
        const found = this.lookForAt(type, x, y);
        if (found.length) grid[y][x] = found;
      }
    }
    return grid;
  },
  findPath(fromPos, toPos, opts) {
    const fp = fromPos.pos || fromPos;
    const tp = toPos.pos || toPos;
    if (fp.roomName !== this.name || fp.isEqualTo(tp)) return opts && opts.serialize ? '' : [];
    const range = opts && opts.range !== undefined ? opts.range : 0;
    const maxRooms = opts && opts.maxRooms !== undefined ? opts.maxRooms : 16;
    const searchOpts = {
      plainCost: (opts && opts.plainCost) || (opts && opts.ignoreRoads ? 1 : 2),
      swampCost: (opts && opts.swampCost) || (opts && opts.ignoreRoads ? 5 : 10),
      maxOps:
        opts && opts.maxOps !== undefined
          ? opts.maxOps
          : fp.roomName !== tp.roomName && maxRooms !== 1
            ? 20000
            : 2000,
      maxRooms,
      roomCallback: (rn) => {
        let cm = buildDefaultCostMatrix(rn, opts);
        if (opts && typeof opts.costCallback === 'function') {
          const ret = opts.costCallback(rn, cm);
          if (ret instanceof CostMatrix) cm = ret;
        }
        return cm;
      },
    };
    const res = globalThis.PathFinder.search(fp, { pos: tp, range: Math.max(1, range) }, searchOpts);
    if (!range && ((res.path.length && res.path[res.path.length - 1].isNearTo(tp) && !res.path[res.path.length - 1].isEqualTo(tp)) || (!res.path.length && fp.isNearTo(tp)))) {
      res.path.push(tp);
    }
    const out = [];
    let prev = fp;
    for (const step of res.path) {
      if (step.roomName !== this.name) break;
      out.push({
        x: step.x,
        y: step.y,
        dx: step.x - prev.x,
        dy: step.y - prev.y,
        direction: prev.getDirectionTo(step),
      });
      prev = step;
    }
    return opts && opts.serialize ? Room.serializePath(out) : out;
  },
  createFlag(first, second, name, color, secondaryColor) {
    if (first && typeof first === 'object') {
      const p = first.pos || first;
      return new RoomPosition(p.x, p.y, this.name).createFlag(second, name, color);
    }
    return new RoomPosition(first, second, this.name).createFlag(name, color, secondaryColor);
  },
  createConstructionSite(first, second, third, fourth) {
    const isPos = first && typeof first === 'object';
    const x = isPos ? (first.pos ? first.pos.x : first.x) : first;
    const y = isPos ? (first.pos ? first.pos.y : first.y) : second;
    const structureType = isPos ? second : third;
    const name = isPos ? third : fourth;
    const st = STRUCT_TO_ENUM[structureType];
    const encoded = encodePos(x, y);
    if (!st || encoded === null) return ERR_INVALID_ARGS;
    return submitIntent(this.name, {
      Room: {
        CreateConstructionSite: {
          pos: encoded,
          structure_type: st,
          name: name === undefined ? null : String(name),
        },
      },
    });
  },
});

Room.serializePath = function (path) {
  if (!Array.isArray(path) || !path.length) return '';
  let out = String(path[0].x).padStart(2, '0') + String(path[0].y).padStart(2, '0');
  for (const step of path) out += String(step.direction);
  return out;
};
Room.deserializePath = function (str) {
  if (typeof str !== 'string' || str.length < 5) return [];
  const DX = [0, 0, 1, 1, 1, 0, -1, -1, -1];
  const DY = [0, -1, -1, 0, 1, 1, 1, 0, -1];
  let x = parseInt(str.slice(0, 2), 10);
  let y = parseInt(str.slice(2, 4), 10);
  const out = [];
  for (let i = 4; i < str.length; i++) {
    const dir = parseInt(str[i], 10);
    const dx = DX[dir] || 0;
    const dy = DY[dir] || 0;
    if (i > 4) {
      x += dx;
      y += dy;
    }
    out.push({ x, y, dx, dy, direction: dir });
  }
  return out;
};

// Persistent JS heap state + official RawMemory bridge + CommonJS module loader
let __lastIncomingRawMemory = null;
let __lastSavedRawMemory = null;
let __rawMemoryWrittenThisTick = false;

globalThis.Memory = { creeps: {}, rooms: {}, spawns: {}, flags: {} };
globalThis.InterShardMemory = {
  _local: null,
  getLocal() { return this._local; },
  setLocal(v) {
    if (v == null) { this._local = null; return; }
    const str = String(v);
    if (str.length > 100 * 1024) throw new RangeError('InterShardMemory exceeds 100 KB limit');
    this._local = str;
  },
  getRemote() { return null; },
};
globalThis.RawMemory = {
  _parsed: globalThis.Memory,
  segments: {},
  foreignSegment: undefined,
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
  setActiveSegments(ids) {
    if (!Array.isArray(ids) || ids.length > 10) throw new Error('At most 10 active segments allowed');
    const parsed = ids.map((n) => {
      const num = Number(n);
      if (!Number.isInteger(num) || num < 0 || num >= 100) throw new Error(`Invalid segment id: ${n}`);
      return num;
    });
    __overtick_set_active_segments(JSON.stringify(parsed));
  },
  setPublicSegments(ids) {
    if (!Array.isArray(ids) || ids.length > 10) throw new Error('At most 10 public segments allowed');
    const parsed = ids.map((n) => {
      const num = Number(n);
      if (!Number.isInteger(num) || num < 0 || num >= 100) throw new Error(`Invalid segment id: ${n}`);
      return num;
    });
    __overtick_set_public_segments(JSON.stringify(parsed));
  },
  setDefaultPublicSegment(id) {
    if (id === null || id === undefined) return;
    const num = Number(id);
    if (!Number.isInteger(num) || num < 0 || num >= 100) throw new Error(`Invalid segment id: ${id}`);
  },
  get interShardSegment() { return globalThis.InterShardMemory.getLocal(); },
  set interShardSegment(v) { globalThis.InterShardMemory.setLocal(v); },
  setActiveForeignSegment(username, id) {
    if (username === null || username === undefined) {
      __overtick_set_active_foreign_segment('', undefined);
    } else {
      __overtick_set_active_foreign_segment(String(username), id === undefined ? undefined : Number(id));
    }
  },
};

function formatConsoleArg(a) {
  if (a === undefined) return 'undefined';
  if (a === null) return 'null';
  if (typeof a === 'string') return a;
  if (typeof a === 'object') {
    if (typeof a.toString === 'function' && a.toString !== Object.prototype.toString && a.toString !== Array.prototype.toString) {
      return a.toString();
    }
    try { return JSON.stringify(a); } catch (_) { return String(a); }
  }
  return String(a);
}

globalThis.console = {
  log(...args) { __overtick_log(args.map(formatConsoleArg).join(' ')); },
  logUnsafe(...args) { __overtick_log(args.map(formatConsoleArg).join(' ')); },
  warn(...args) { __overtick_log(args.map(formatConsoleArg).join(' ')); },
  error(...args) { __overtick_log(args.map(formatConsoleArg).join(' ')); },
};

const __modules = Object.create(null);
const __binaryModules = Object.create(null);
const __moduleCache = Object.create(null);
__moduleCache['lodash'] = { exports: globalThis._ };

function decodeBase64ToBytes(b64) {
  const lut = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
  const clean = String(b64).replace(/[^A-Za-z0-9+/=]/g, '');
  const len = clean.length;
  const pad = clean.endsWith('==') ? 2 : clean.endsWith('=') ? 1 : 0;
  const out = new Uint8Array(Math.max(0, ((len * 3) >> 2) - pad));
  let o = 0;
  for (let i = 0; i < len; i += 4) {
    const a = lut.indexOf(clean[i]);
    const b = lut.indexOf(clean[i + 1]);
    const c = clean[i + 2] === '=' ? 0 : lut.indexOf(clean[i + 2]);
    const d = clean[i + 3] === '=' ? 0 : lut.indexOf(clean[i + 3]);
    const n = (a << 18) | (b << 12) | (c << 6) | d;
    if (o < out.length) out[o++] = (n >> 16) & 255;
    if (o < out.length) out[o++] = (n >> 8) & 255;
    if (o < out.length) out[o++] = n & 255;
  }
  return out;
}

globalThis.__overtick_register_module = function (name, source) {
  __modules[name] = source;
  delete __binaryModules[name];
  delete __moduleCache[name];
};

globalThis.__overtick_register_binary_module = function (name, base64) {
  __binaryModules[name] = decodeBase64ToBytes(base64);
  delete __modules[name];
  delete __moduleCache[name];
};

globalThis.require = function (name) {
  const clean = __modules[name] !== undefined || __binaryModules[name] !== undefined
    ? name
    : name.replace(/^\.\//, '').replace(/\.js$/, '');
  if (__binaryModules[clean]) return __binaryModules[clean];
  if (__moduleCache[clean]) return __moduleCache[clean].exports;
  const src = __modules[clean];
  if (typeof src !== 'string') throw new Error(`Unknown module: ${name}`);
  const mod = { exports: {} };
  __moduleCache[clean] = mod;
  try {
    const fn = new Function('require', 'module', 'exports', src);
    fn(globalThis.require, mod, mod.exports);
  } catch (err) {
    delete __moduleCache[clean];
    throw err;
  }
  return mod.exports;
};
globalThis.require.cache = __moduleCache;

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
globalThis.LOOK_NUKES = 'nuke';
globalThis.LOOK_ENERGY = 'energy';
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
    const v = this._raw.charCodeAt(y * 50 + x) - 48;
    return (v & 1) || (v & 2) || 0;
  }
  getRawBuffer(dest) {
    const out = dest || new Uint8Array(2500);
    for (let i = 0; i < 2500; i++) out[i] = this._raw.charCodeAt(i) - 48;
    return out;
  }
}
globalThis.RoomTerrain = RoomTerrain;
Room.Terrain = RoomTerrain;

const __visualStore = Object.create(null);
let __mapVisualStore = [];
class RoomVisual {
  constructor(roomName) {
    this.roomName = roomName ? String(roomName) : '';
  }
  _push(obj) {
    if (!__visualStore[this.roomName]) __visualStore[this.roomName] = [];
    __visualStore[this.roomName].push(obj);
    return this;
  }
  circle(x, y, style) {
    if (x && typeof x === 'object') return this._push({ t: 'c', x: x.x, y: x.y, s: y });
    return this._push({ t: 'c', x, y, s: style });
  }
  line(x1, y1, x2, y2, style) {
    if (x1 && typeof x1 === 'object' && y1 && typeof y1 === 'object') {
      return this._push({ t: 'l', x1: x1.x, y1: x1.y, x2: y1.x, y2: y1.y, s: x2 });
    }
    return this._push({ t: 'l', x1, y1, x2, y2, s: style });
  }
  rect(x, y, w, h, style) {
    if (x && typeof x === 'object') return this._push({ t: 'r', x: x.x, y: x.y, w: y, h: w, s: h });
    return this._push({ t: 'r', x, y, w, h, s: style });
  }
  poly(points, style) {
    const pts = Array.isArray(points) ? points.map((p) => (Array.isArray(p) ? p : [p.x, p.y])) : points;
    return this._push({ t: 'p', points: pts, s: style });
  }
  text(text, x, y, style) {
    if (x && typeof x === 'object') return this._push({ t: 't', text: String(text), x: x.x, y: x.y, s: y });
    return this._push({ t: 't', text: String(text), x, y, s: style });
  }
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

const MapVisual = {
  _push(obj) { __mapVisualStore.push(obj); return this; },
  circle(pos, style) { return this._push({ t: 'c', p: pos, s: style }); },
  line(pos1, pos2, style) { return this._push({ t: 'l', p1: pos1, p2: pos2, s: style }); },
  rect(topLeftPos, width, height, style) { return this._push({ t: 'r', p: topLeftPos, w: width, h: height, s: style }); },
  poly(points, style) { return this._push({ t: 'p', points, s: style }); },
  text(text, pos, style) { return this._push({ t: 't', text: String(text), p: pos, s: style }); },
  clear() { __mapVisualStore = []; return this; },
  export() { return __mapVisualStore.map((v) => JSON.stringify(v)).join('\n'); },
  import(val) {
    if (typeof val === 'string' && val.length) {
      for (const line of val.split('\n')) if (line) __mapVisualStore.push(JSON.parse(line));
    }
    return this;
  },
  getSize() { return this.export().length; },
};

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

Object.assign(PowerCreep.prototype, {
  toString() { return `[powerCreep ${this.name}]`; },
  notifyWhenAttacked(enabled) {
    if (!this.my) return ERR_NOT_OWNER;
    if (!this.room) return ERR_BUSY;
    if (typeof enabled !== 'boolean') return ERR_INVALID_ARGS;
    return OK;
  },
  cancelOrder(methodName) {
    if (!this.room) return ERR_BUSY;
    return __overtick_cancel_order(this.room.name, this.id, String(methodName));
  },
  move(dir) {
    if (!this.room) return ERR_BUSY;
    const d = DIR_TO_ENUM[dir];
    return d ? submitIntent(this.room.name, { PowerCreep: { actor: this.id, action: { Move: d } } }) : ERR_INVALID_ARGS;
  },
  moveTo(first, second, third) {
    if (!this.room) return ERR_BUSY;
    return actorMoveTo(this, first, second, third);
  },
  moveByPath(path) {
    if (!this.room) return ERR_BUSY;
    return actorMoveByPath(this, path);
  },
  enableRoom(ctrl) {
    if (!this.room) return ERR_BUSY;
    return ctrl && ctrl.id
      ? submitIntent(this.room.name, { PowerCreep: { actor: this.id, action: { EnableRoom: ctrl.id } } })
      : ERR_INVALID_TARGET;
  },
  renew(target) {
    if (!this.room) return ERR_BUSY;
    return target && target.id
      ? submitIntent(this.room.name, { PowerCreep: { actor: this.id, action: { Renew: target.id } } })
      : ERR_INVALID_TARGET;
  },
  usePower(power, target) {
    if (!this.room) return ERR_BUSY;
    const pEnum = POWER_TO_ENUM[power];
    if (!pEnum) return ERR_INVALID_ARGS;
    return submitIntent(this.room.name, {
      PowerCreep: { actor: this.id, action: { UsePower: { power: pEnum, target: target && target.id ? target.id : null } } },
    });
  },
  transfer(t, resource, amount) {
    if (!this.room) return ERR_BUSY;
    return t && t.id
      ? submitIntent(this.room.name, { PowerCreep: { actor: this.id, action: { Transfer: { target: t.id, resource, amount: amount === undefined ? null : amount } } } })
      : ERR_INVALID_TARGET;
  },
  withdraw(t, resource, amount) {
    if (!this.room) return ERR_BUSY;
    return t && t.id
      ? submitIntent(this.room.name, { PowerCreep: { actor: this.id, action: { Withdraw: { target: t.id, resource, amount: amount === undefined ? null : amount } } } })
      : ERR_INVALID_TARGET;
  },
  pickup(t) {
    if (!this.room) return ERR_BUSY;
    return t && t.id
      ? submitIntent(this.room.name, { PowerCreep: { actor: this.id, action: { Pickup: t.id } } })
      : ERR_INVALID_TARGET;
  },
  drop(resource, amount) {
    if (!this.room) return ERR_BUSY;
    return submitIntent(this.room.name, { PowerCreep: { actor: this.id, action: { Drop: { resource, amount: amount === undefined ? null : amount } } } });
  },
  say(msg, isPublic) {
    if (!this.room) return ERR_BUSY;
    return submitIntent(this.room.name, { PowerCreep: { actor: this.id, action: { Say: { message: String(msg), is_public: !!isPublic } } } });
  },
  upgrade(power) {
    const pEnum = POWER_TO_ENUM[power];
    if (!pEnum) return ERR_INVALID_ARGS;
    return submitGlobalIntent({ PowerCreep: { Upgrade: { id: this.id, power: pEnum } } });
  },
  spawn(powerSpawn) {
    return powerSpawn && powerSpawn.id && powerSpawn.pos
      ? submitGlobalIntent({ PowerCreep: { Spawn: { name: this.name, power_spawn_id: powerSpawn.id, room: powerSpawn.pos.roomName } } })
      : ERR_INVALID_TARGET;
  },
  suicide() { return submitGlobalIntent({ PowerCreep: { Suicide: this.id } }); },
  delete(cancel) {
    return submitGlobalIntent({ PowerCreep: cancel ? { CancelDelete: { id: this.id } } : { Delete: { id: this.id } } });
  },
  rename(name) { return submitGlobalIntent({ PowerCreep: { Rename: { id: this.id, name: String(name) } } }); },
});

function wrapRoomPowerCreep(raw, room, myUserId, rawEffects) {
  const store = makeStore(raw.store, false);
  const pc = Object.assign(Object.create(PowerCreep.prototype), {
    id: raw.id,
    name: raw.name,
    className: raw.class,
    my: raw.owner === myUserId,
    owner: { username: usernameOf(raw.owner) },
    pos: posFromPacked(raw.pos, room.name),
    room,
    shard: 'shard0',
    level: raw.level,
    hits: raw.hits,
    hitsMax: raw.hits_max,
    ticksToLive: Math.max(0, raw.age_time - globalThis.Game.time),
    store,
    carry: store,
    carryCapacity: store.getCapacity() || 0,
    saying: raw.say && (raw.say.is_public || raw.owner === myUserId) ? raw.say.message : undefined,
    effects: hydrateEffects(rawEffects, raw.id),
    powers: hydratePowerMap(raw.powers),
  });
  bindEntityMemory(pc, 'powerCreeps', raw.name, true);
  return pc;
}

PowerCreep.create = function (name, className) {
  return submitGlobalIntent({
    PowerCreep: { Create: { name: String(name), class: String(className || 'operator') } },
  });
};

function wrapFlag(raw, rooms) {
  const color = ENUM_TO_COLOR[raw.color] || COLOR_WHITE;
  const secondaryColor = ENUM_TO_COLOR[raw.secondary_color] || color;
  const pos = posFromPacked(raw.pos, raw.room);
  const f = Object.assign(Object.create(Flag.prototype), {
    name: raw.name,
    color,
    secondaryColor,
    pos,
    room: rooms[raw.room],
  });
  bindEntityMemory(f, 'flags', raw.name, false);
  return f;
}

function findRoomRoute(fromRoom, toRoom, opts) {
  const start = fromRoom && fromRoom.name ? String(fromRoom.name) : String(fromRoom);
  const goal = toRoom && toRoom.name ? String(toRoom.name) : String(toRoom);
  const startXY = parseRoomXY(start);
  const goalXY = parseRoomXY(goal);
  if (!startXY || !goalXY) return ERR_NO_PATH;
  if (start === goal) return [];
  const dist = Object.create(null);
  const fScore = Object.create(null);
  const prev = Object.create(null);
  const visited = Object.create(null);
  const h = (rn) => {
    const xy = parseRoomXY(rn);
    return xy ? Math.abs(xy[0] - goalXY[0]) + Math.abs(xy[1] - goalXY[1]) : 0;
  };
  dist[start] = 0;
  fScore[start] = h(start);
  const open = [start];
  while (open.length) {
    let bestIdx = 0;
    for (let i = 1; i < open.length; i++) {
      if (fScore[open[i]] < fScore[open[bestIdx]]) bestIdx = i;
    }
    const cur = open.splice(bestIdx, 1)[0];
    if (visited[cur]) continue;
    visited[cur] = true;
    if (cur === goal) {
      const path = [];
      let node = goal;
      while (prev[node]) {
        path.push({ exit: prev[node].exit, room: node });
        node = prev[node].from;
      }
      return path.reverse();
    }
    const exits = globalThis.Game.map.describeExits(cur);
    if (!exits) continue;
    for (const [dirStr, next] of Object.entries(exits)) {
      if (visited[next]) continue;
      const nxy = parseRoomXY(next);
      if (!nxy || Math.abs(nxy[0] - startXY[0]) > 30 || Math.abs(nxy[1] - startXY[1]) > 30) continue;
      let weight = 1;
      if (opts && typeof opts.routeCallback === 'function') {
        const w = opts.routeCallback(next, cur);
        if (w === Infinity) continue;
        weight = Number(w) || 1;
      }
      const nd = dist[cur] + weight;
      if (dist[next] === undefined || nd < dist[next]) {
        dist[next] = nd;
        fScore[next] = nd + h(next);
        prev[next] = { from: cur, exit: Number(dirStr) };
        open.push(next);
      }
    }
  }
  return ERR_NO_PATH;
}

function submitGlobalIntent(intent) {
  return __overtick_submit_global_intent(JSON.stringify(intent));
}

function hydrateMarket(snap) {
  const rawOrders = snap.orders || [];
  const cloneOrder = (o) => ({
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
  });
  const myOrders = {};
  for (const o of rawOrders) {
    if (o.user === snap.user) myOrders[o.id] = cloneOrder(o);
  }
  const txs = (snap.transactions || []).map((t, idx) => ({
    transactionId: `${t.time}_${idx}`,
    time: t.time,
    sender: t.sender != null ? { username: usernameOf(t.sender) } : undefined,
    recipient: t.recipient != null ? { username: usernameOf(t.recipient) } : undefined,
    resourceType: t.resource_type,
    amount: t.amount,
    from: t.from,
    to: t.to,
    order: t.order_id ? { id: t.order_id } : undefined,
  }));
  const myUsername = usernameOf(snap.user);
  const incomingTransactions = txs.filter((t) => t.recipient && t.recipient.username === myUsername);
  const outgoingTransactions = txs.filter((t) => t.sender && t.sender.username === myUsername);
  return {
    credits: snap.user_state ? (snap.user_state.credits_milli || 0) / 1000 : 0,
    orders: myOrders,
    incomingTransactions,
    outgoingTransactions,
    calcTransactionCost(amount, roomName1, roomName2) {
      const dist = globalThis.Game.map.getRoomLinearDistance(roomName1, roomName2, true);
      if (!Number.isFinite(dist)) return Infinity;
      return Math.ceil(amount * (1 - Math.exp(-dist / 30)));
    },
    getHistory(resourceType) {
      const grouped = Object.create(null);
      for (const o of rawOrders) {
        if (!o.active || (resourceType && o.resource_type !== resourceType)) continue;
        const entry = grouped[o.resource_type] || (grouped[o.resource_type] = { sum: 0, count: 0, vol: 0 });
        entry.sum += o.price_milli / 1000;
        entry.count += 1;
        entry.vol += o.remaining_amount;
      }
      return Object.entries(grouped).map(([res, g]) => ({
        resourceType: res,
        date: '1970-01-01',
        transactions: g.count,
        volume: g.vol,
        avgPrice: g.count > 0 ? g.sum / g.count : 0,
        stddevPrice: 0,
      }));
    },
    getAllOrders(filter, roomName) {
      let active = rawOrders.filter((o) => o.active).map(cloneOrder);
      if (filter) {
        active = globalThis._.filter(active, filter);
      }
      if (roomName !== undefined && roomName !== null) {
        active = active.filter((o) => !o.roomName || __overtick_has_terminal_connection(String(roomName), o.roomName));
      }
      return active;
    },
    getOrderById(id) {
      const found = rawOrders.find((o) => o.id === id);
      return found ? cloneOrder(found) : null;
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

globalThis.__overtick_run_tick = function (snapshotJson, cpuLimit, consoleJson) {
  __rawMemoryWrittenThisTick = false;
  globalThis.RawMemory.segments = JSON.parse(__overtick_get_segments() || '{}');
  const rawForeign = __overtick_get_foreign_segment();
  globalThis.RawMemory.foreignSegment = rawForeign ? JSON.parse(rawForeign) : undefined;
  const rawMemNow = __overtick_get_raw_memory();
  if (
    __lastIncomingRawMemory === null
    || (rawMemNow !== __lastSavedRawMemory && rawMemNow !== __lastIncomingRawMemory)
  ) {
    if (rawMemNow && rawMemNow.length > 0) {
      try {
        const parsed = JSON.parse(rawMemNow);
        if (parsed && typeof parsed === 'object') {
          if (!parsed.creeps) parsed.creeps = {};
          globalThis.Memory = parsed;
        }
      } catch (_) {}
    } else {
      globalThis.Memory = { creeps: {}, rooms: {}, spawns: {}, flags: {} };
    }
  }
  globalThis.RawMemory._parsed = globalThis.Memory;
  __lastIncomingRawMemory = rawMemNow;

  const snap = JSON.parse(snapshotJson);
  __usernames = snap.usernames || Object.create(null);
  const objById = Object.create(null);
  const rooms = {};
  const creeps = {};
  const spawns = {};
  const structures = {};
  const constructionSites = {};
  const flags = {};
  const powerCreeps = {};
  for (const k of Object.keys(__visualStore)) delete __visualStore[k];
  __mapVisualStore = [];

  const cpuInfo = JSON.parse(__overtick_cpu_info());
  const gclTotal = snap.user_state ? snap.user_state.gcl || 0 : 0;
  const gclLevel = Math.floor(Math.pow(gclTotal / 1000000, 1 / 2.4)) + 1;
  const gclBase = gclLevel <= 1 ? 0 : Math.pow(gclLevel - 1, 2.4) * 1000000;
  const gclNext = Math.pow(gclLevel, 2.4) * 1000000;
  const gplTotal = snap.user_state ? snap.user_state.power || 0 : 0;
  const gplLevel = gplTotal > 0 ? Math.floor(Math.pow(gplTotal / 1000, 0.5)) : 0;
  const gplBase = Math.pow(gplLevel, 2) * 1000;
  const gplNext = Math.pow(gplLevel + 1, 2) * 1000;
  globalThis.Game = {
    time: snap.time,
    shard: { name: 'shard0', type: 'normal', ptr: false },
    cpuLimit: cpuInfo.limit,
    cpu: {
      limit: cpuInfo.limit,
      tickLimit: cpuInfo.tickLimit,
      bucket: Math.floor(cpuInfo.bucket),
      shardLimits: { shard0: cpuInfo.limit },
      unlocked: false,
      unlockedTime: undefined,
      getUsed: () => __overtick_cpu_used(),
      getHeapStatistics: () => JSON.parse(__overtick_heap_stats()),
      halt: () => __overtick_cpu_halt(),
      setShardLimits: () => OK,
      generatePixel: () => ERR_NOT_ENOUGH_RESOURCES,
    },
    gcl: {
      level: gclLevel,
      progress: gclTotal - gclBase,
      progressTotal: gclNext - gclBase,
    },
    gpl: {
      level: gplLevel,
      progress: gplTotal - gplBase,
      progressTotal: gplNext - gplBase,
    },
    resources: {},
    rooms,
    creeps,
    powerCreeps,
    spawns,
    structures,
    constructionSites,
    flags,
    notify: () => OK,
    map: {
      hasTerminalConnection: (r1, r2) => __overtick_has_terminal_connection(String(r1), String(r2)),
      getRoomTerrain: (roomName) => new RoomTerrain(roomName),
      getTerrainAt(x, y, roomName) {
        const p = typeof x === 'object' ? (x.pos || x) : { x, y, roomName };
        const v = new RoomTerrain(p.roomName).get(p.x, p.y);
        return v === 1 ? 'wall' : v === 2 ? 'swamp' : 'plain';
      },
      isRoomAvailable(roomName) {
        const st = globalThis.Game.map.getRoomStatus(roomName);
        return !!st && st.status !== 'closed';
      },
      describeExits: (roomName) => {
        const raw = __overtick_describe_exits(String(roomName));
        return raw ? JSON.parse(raw) : null;
      },
      findRoute: (fromRoom, toRoom, opts) => findRoomRoute(fromRoom, toRoom, opts),
      findExit(fromRoom, toRoom, opts) {
        const s = fromRoom && fromRoom.name ? String(fromRoom.name) : String(fromRoom);
        const g = toRoom && toRoom.name ? String(toRoom.name) : String(toRoom);
        if (s === g) return ERR_INVALID_ARGS;
        const route = findRoomRoute(s, g, opts);
        if (!Array.isArray(route)) return route;
        return route.length ? route[0].exit : ERR_NO_PATH;
      },
      getRoomLinearDistance: (r1, r2) => {
        const a = parseRoomXY(r1);
        const b = parseRoomXY(r2);
        return a && b ? Math.max(Math.abs(a[0] - b[0]), Math.abs(a[1] - b[1])) : Infinity;
      },
      getRoomStatus: (roomName) => {
        const rn = String(roomName);
        if (!parseRoomXY(rn)) return undefined;
        const info = snap.room_status && snap.room_status[rn];
        if (info) {
          return { status: info.status, timestamp: info.end_time != null ? info.end_time : null };
        }
        return __overtick_room_exists(rn)
          ? { status: 'normal', timestamp: null }
          : { status: 'closed', timestamp: null };
      },
      getWorldSize: () => __overtick_world_size(),
      visual: MapVisual,
    },
    season12: { score: snap.season12_score || 0 },
    market: hydrateMarket(snap),
    getObjectById: (id) => objById[id] || null,
  };

  for (const [roomName, rawRoom] of Object.entries(snap.rooms || {})) {
    rooms[roomName] = hydrateRoom(
      roomName,
      rawRoom,
      snap.user,
      objById,
      creeps,
      spawns,
      structures,
      constructionSites,
    );
  }
  for (const f of snap.flags || []) {
    flags[f.name] = wrapFlag(f, rooms);
  }
  for (const acc of snap.power_creeps || []) {
    const spawned = objById[acc.id];
    if (spawned) {
      powerCreeps[acc.name] = spawned;
    } else {
      const store = makeStore({ held: [], capacity: { General: acc.store_capacity || 0 } }, false);
      const unspawned = Object.assign(Object.create(PowerCreep.prototype), {
        id: acc.id,
        name: acc.name,
        className: acc.class,
        my: true,
        owner: { username: usernameOf(snap.user) },
        level: acc.level,
        hitsMax: acc.hits_max,
        store,
        carry: store,
        carryCapacity: acc.store_capacity || 0,
        powers: hydratePowerMap(acc.powers),
        spawnCooldownTime: acc.spawn_cooldown_time != null && acc.spawn_cooldown_time > snap.time
          ? acc.spawn_cooldown_time
          : undefined,
        deleteTime: acc.delete_time != null ? acc.delete_time : undefined,
        room: undefined,
        pos: undefined,
      });
      bindEntityMemory(unspawned, 'powerCreeps', acc.name, true);
      powerCreeps[acc.name] = unspawned;
    }
  }

  __overtick_tick_start();
  let loopErr;
  try {
    const mainMod = globalThis.require('main');
    if (mainMod && typeof mainMod.loop === 'function') {
      mainMod.loop();
    }
  } catch (e) {
    loopErr = e;
  } finally {
    const consoleCmds = consoleJson ? JSON.parse(consoleJson) : [];
    for (const expr of consoleCmds) {
      try {
        const val = (0, eval)(expr);
        if (val !== undefined) {
          __overtick_console_result(formatConsoleArg(val));
        }
      } catch (e) {
        __overtick_console_result(`ConsoleError: ${e && e.message ? e.message : e}`);
      }
    }

    const visOut = {};
    for (const [rn, list] of Object.entries(__visualStore)) {
      if (Array.isArray(list) && list.length > 0) {
        visOut[rn] = list.map((v) => JSON.stringify(v)).join('\n');
      }
    }
    if (Object.keys(visOut).length > 0) {
      __overtick_save_visuals(JSON.stringify(visOut));
    }
    if (__mapVisualStore.length > 0) {
      __overtick_save_map_visual(__mapVisualStore.map((v) => JSON.stringify(v)).join('\n'));
    }

    const segsOut = {};
    for (const [k, v] of Object.entries(globalThis.RawMemory.segments || {})) {
      if (typeof v === 'string') {
        if (v.length > 100 * 1024) throw new RangeError(`RawMemory segment ${k} exceeds 100 KB limit`);
        segsOut[k] = v;
      }
    }
    if (Object.keys(segsOut).length > 0) {
      __overtick_save_segments(JSON.stringify(segsOut));
    }

    if (!__rawMemoryWrittenThisTick) {
      try {
        const targetMem = globalThis.RawMemory._parsed !== undefined ? globalThis.RawMemory._parsed : globalThis.Memory;
        const serialized = JSON.stringify(targetMem);
        if (serialized !== undefined && __overtick_set_raw_memory(serialized) === 0) {
          __lastSavedRawMemory = serialized;
        }
      } catch (_) {}
    } else {
      __lastSavedRawMemory = __overtick_get_raw_memory();
    }
  }
  if (loopErr !== undefined) throw loopErr;
};
