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
globalThis.RESOURCES_ALL = Object.entries(CONSTANTS)
  .filter(([k]) => k.startsWith('RESOURCE_'))
  .map(([, v]) => v);
const RESOURCES_SET = new Set(globalThis.RESOURCES_ALL);

globalThis.__overtick_init_constants = function (jsonStr) {
  const tables = JSON.parse(jsonStr);
  Object.assign(globalThis, tables);
};

// Official Screeps prototype class hierarchy (enables `instanceof` & `Creep.prototype.xxx` extensions)
class Room {}
class RoomObject {}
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

// Callable lodash 3.10 compat (`_(col).filter(...).value()` + `require('lodash')`)
(function installLodashCompat() {
  const getPath = (o, path) => {
    if (o == null) return undefined;
    if (typeof path === 'string' && !path.includes('.') && !path.includes('[')) return o[path];
    const parts = Array.isArray(path) ? path : String(path).replace(/\[(\d+)\]/g, '.$1').split('.').filter(Boolean);
    let cur = o;
    for (let i = 0; i < parts.length; i++) {
      if (cur == null) return undefined;
      cur = cur[parts[i]];
    }
    return cur;
  };
  const isMatch = (o, src) => {
    if (o === src) return true;
    if (o == null || src == null || typeof src !== 'object') return false;
    for (const k of Object.keys(src)) {
      const sv = src[k], ov = o[k];
      if (sv && typeof sv === 'object') {
        if (!isMatch(ov, sv)) return false;
      } else if (ov !== sv) {
        return false;
      }
    }
    return true;
  };
  const toIter = (pred) => {
    if (typeof pred === 'function') return pred;
    if (typeof pred === 'string') {
      if (!pred.includes('.') && !pred.includes('[')) return (o) => (o != null ? o[pred] : undefined);
      const parts = pred.replace(/\[(\d+)\]/g, '.$1').split('.').filter(Boolean);
      return (o) => {
        let cur = o;
        for (let i = 0; i < parts.length; i++) {
          if (cur == null) return undefined;
          cur = cur[parts[i]];
        }
        return cur;
      };
    }
    if (Array.isArray(pred)) {
      const [k, v] = pred;
      return (o) => getPath(o, k) === v;
    }
    if (pred && typeof pred === 'object') {
      return (o) => isMatch(o, pred);
    }
    return (x) => x;
  };
  const vals = (c) => (Array.isArray(c) ? c : c && typeof c === 'object' ? Object.values(c) : []);
  function deepEqual(a, b) {
    if (a === b) return true;
    if (!a || !b || typeof a !== 'object' || typeof b !== 'object') return false;
    if (Array.isArray(a) !== Array.isArray(b)) return false;
    const ka = Object.keys(a), kb = Object.keys(b);
    if (ka.length !== kb.length) return false;
    return ka.every((k) => Object.prototype.hasOwnProperty.call(b, k) && deepEqual(a[k], b[k]));
  }
  function LodashChain(val) {
    this._v = val;
  }
  LodashChain.prototype.value = function () { return this._v; };

  function _(val) {
    return new LodashChain(val);
  }
  const methods = {
    isUndefined: (v) => v === undefined,
    isNull: (v) => v === null,
    isBoolean: (v) => typeof v === 'boolean',
    isArray: Array.isArray,
    isString: (v) => typeof v === 'string',
    isNumber: (v) => typeof v === 'number',
    isFunction: (v) => typeof v === 'function',
    isObject: (v) => v !== null && (typeof v === 'object' || typeof v === 'function'),
    isPlainObject: (v) => v !== null && typeof v === 'object' && (Object.getPrototypeOf(v) === Object.prototype || Object.getPrototypeOf(v) === null),
    isEqual: deepEqual,
    isEmpty: (c) => (c == null ? true : Array.isArray(c) || typeof c === 'string' ? c.length === 0 : Object.keys(c).length === 0),
    size: (c) => (c == null ? 0 : Array.isArray(c) || typeof c === 'string' ? c.length : Object.keys(c).length),
    keys: (o) => (o ? Object.keys(o) : []),
    values: vals,
    pairs: (o) => (o ? Object.entries(o) : []),
    forEach(c, fn) {
      if (Array.isArray(c)) {
        for (let i = 0; i < c.length; i++) if (fn(c[i], i, c) === false) break;
      } else if (c && typeof c === 'object') {
        for (const [k, v] of Object.entries(c)) if (fn(v, k, c) === false) break;
      }
      return c;
    },
    map(c, p) {
      const fn = toIter(p), out = [];
      if (Array.isArray(c)) {
        for (let i = 0; i < c.length; i++) out.push(fn(c[i], i, c));
      } else if (c && typeof c === 'object') {
        for (const k of Object.keys(c)) out.push(fn(c[k], k, c));
      }
      return out;
    },
    mapValues(o, p) {
      const fn = toIter(p), out = {};
      if (o && typeof o === 'object') for (const k of Object.keys(o)) out[k] = fn(o[k], k, o);
      return out;
    },
    filter(c, p) {
      const fn = toIter(p), out = [];
      if (Array.isArray(c)) {
        for (let i = 0; i < c.length; i++) if (fn(c[i], i, c)) out.push(c[i]);
      } else if (c && typeof c === 'object') {
        for (const k of Object.keys(c)) if (fn(c[k], k, c)) out.push(c[k]);
      }
      return out;
    },
    reject(c, p) {
      const fn = toIter(p), out = [];
      if (Array.isArray(c)) {
        for (let i = 0; i < c.length; i++) if (!fn(c[i], i, c)) out.push(c[i]);
      } else if (c && typeof c === 'object') {
        for (const k of Object.keys(c)) if (!fn(c[k], k, c)) out.push(c[k]);
      }
      return out;
    },
    find(c, p) {
      const fn = toIter(p);
      if (Array.isArray(c)) {
        for (let i = 0; i < c.length; i++) if (fn(c[i], i, c)) return c[i];
      } else if (c && typeof c === 'object') {
        for (const k of Object.keys(c)) if (fn(c[k], k, c)) return c[k];
      }
      return undefined;
    },
    findIndex: (c, p) => vals(c).findIndex(toIter(p)),
    some(c, p) {
      const fn = toIter(p);
      if (Array.isArray(c)) {
        for (let i = 0; i < c.length; i++) if (fn(c[i], i, c)) return true;
      } else if (c && typeof c === 'object') {
        for (const k of Object.keys(c)) if (fn(c[k], k, c)) return true;
      }
      return false;
    },
    every(c, p) {
      const fn = toIter(p);
      if (Array.isArray(c)) {
        for (let i = 0; i < c.length; i++) if (!fn(c[i], i, c)) return false;
      } else if (c && typeof c === 'object') {
        for (const k of Object.keys(c)) if (!fn(c[k], k, c)) return false;
      }
      return true;
    },
    includes: (c, v) => (typeof c === 'string' ? c.includes(v) : vals(c).includes(v)),
    reduce(c, fn, acc) {
      let hasAcc = arguments.length >= 3;
      let res = acc;
      if (Array.isArray(c)) {
        for (let i = 0; i < c.length; i++) {
          if (!hasAcc) { res = c[i]; hasAcc = true; } else { res = fn(res, c[i], i, c); }
        }
      } else if (c && typeof c === 'object') {
        for (const k of Object.keys(c)) {
          if (!hasAcc) { res = c[k]; hasAcc = true; } else { res = fn(res, c[k], k, c); }
        }
      }
      return res;
    },
    sum(c, p) {
      const fn = p ? toIter(p) : null;
      let total = 0;
      if (Array.isArray(c)) {
        for (let i = 0; i < c.length; i++) total += Number(fn ? fn(c[i], i, c) : c[i]) || 0;
      } else if (c && typeof c === 'object') {
        for (const k of Object.keys(c)) total += Number(fn ? fn(c[k], k, c) : c[k]) || 0;
      }
      return total;
    },
    min(c, p) {
      const fn = p ? toIter(p) : (x) => x;
      let best = Infinity, bestVal = Infinity;
      for (const x of vals(c)) {
        const v = fn(x);
        if (v < bestVal) { bestVal = v; best = x; }
      }
      return best;
    },
    max(c, p) {
      const fn = p ? toIter(p) : (x) => x;
      let best = -Infinity, bestVal = -Infinity;
      for (const x of vals(c)) {
        const v = fn(x);
        if (v > bestVal) { bestVal = v; best = x; }
      }
      return best;
    },
    sortBy(c, p) {
      const fn = toIter(p);
      return vals(c).slice().sort((a, b) => {
        const va = fn(a), vb = fn(b);
        return va < vb ? -1 : va > vb ? 1 : 0;
      });
    },
    groupBy(c, p) {
      const fn = toIter(p), out = {};
      for (const x of vals(c)) {
        const k = fn(x);
        (out[k] = out[k] || []).push(x);
      }
      return out;
    },
    countBy(c, p) {
      const fn = toIter(p), out = {};
      for (const x of vals(c)) {
        const k = fn(x);
        out[k] = (out[k] || 0) + 1;
      }
      return out;
    },
    partition(c, p) {
      const fn = toIter(p), a = [], b = [];
      for (const x of vals(c)) (fn(x) ? a : b).push(x);
      return [a, b];
    },
    keyBy(c, p) {
      const fn = toIter(p), out = {};
      for (const x of vals(c)) out[fn(x)] = x;
      return out;
    },
    uniq: (a) => Array.from(new Set(vals(a))),
    without: (a, ...rm) => vals(a).filter((x) => !rm.includes(x)),
    difference: (a, ...other) => {
      const skip = new Set(other.flatMap(vals));
      return vals(a).filter((x) => !skip.has(x));
    },
    intersection: (a, ...other) => {
      const sets = other.map((arr) => new Set(vals(arr)));
      return Array.from(new Set(vals(a).filter((x) => sets.every((s) => s.has(x)))));
    },
    union: (...arrs) => Array.from(new Set(arrs.flatMap(vals))),
    compact: (a) => vals(a).filter(Boolean),
    flatten: (a) => vals(a).flat(),
    flattenDeep: (a) => vals(a).flat(Infinity),
    first: (a) => vals(a)[0],
    last: (a) => { const arr = vals(a); return arr[arr.length - 1]; },
    take: (a, n = 1) => vals(a).slice(0, n),
    drop: (a, n = 1) => vals(a).slice(n),
    sample: (c) => { const arr = vals(c); return arr.length ? arr[Math.floor(Math.random() * arr.length)] : undefined; },
    clamp: (n, lo, hi) => Math.min(Math.max(n, lo), hi),
    clone: (o) => (Array.isArray(o) ? o.slice() : o && typeof o === 'object' ? Object.assign({}, o) : o),
    cloneDeep: (o) => (o === undefined ? undefined : JSON.parse(JSON.stringify(o))),
    assign: Object.assign,
    defaults(o, ...srcs) {
      if (!o) return o;
      for (const s of srcs) if (s) for (const [k, v] of Object.entries(s)) if (o[k] === undefined) o[k] = v;
      return o;
    },
    merge(o, ...srcs) {
      if (!o) return o;
      for (const s of srcs) {
        if (!s || typeof s !== 'object') continue;
        for (const [k, v] of Object.entries(s)) {
          if (v && typeof v === 'object' && !Array.isArray(v) && o[k] && typeof o[k] === 'object' && !Array.isArray(o[k])) {
            methods.merge(o[k], v);
          } else if (v !== undefined) {
            o[k] = v;
          }
        }
      }
      return o;
    },
    get(o, path, def) {
      const parts = Array.isArray(path) ? path : String(path).replace(/\[(\d+)\]/g, '.$1').split('.').filter(Boolean);
      let cur = o;
      for (const k of parts) {
        if (cur == null) return def;
        cur = cur[k];
      }
      return cur === undefined ? def : cur;
    },
    set(o, path, val) {
      if (!o) return o;
      const parts = Array.isArray(path) ? path : String(path).replace(/\[(\d+)\]/g, '.$1').split('.').filter(Boolean);
      let cur = o;
      for (let i = 0; i < parts.length - 1; i++) {
        if (!cur[parts[i]] || typeof cur[parts[i]] !== 'object') cur[parts[i]] = {};
        cur = cur[parts[i]];
      }
      if (parts.length) cur[parts[parts.length - 1]] = val;
      return o;
    },
    pick(o, ...ks) {
      const flat = ks.flat(), out = {};
      if (o) for (const k of flat) if (k in o) out[k] = o[k];
      return out;
    },
    omit(o, ...ks) {
      const skip = new Set(ks.flat()), out = {};
      if (o) for (const [k, v] of Object.entries(o)) if (!skip.has(k)) out[k] = v;
      return out;
    },
    zipObject(keys, values) {
      const out = {};
      const ks = vals(keys), vs = vals(values);
      for (let i = 0; i < ks.length; i++) out[ks[i]] = vs[i];
      return out;
    },
    invert(o) {
      const out = {};
      if (o) for (const [k, v] of Object.entries(o)) out[v] = k;
      return out;
    },
    times(n, fn) {
      const out = [];
      for (let i = 0; i < n; i++) out.push(fn ? fn(i) : i);
      return out;
    },
    noop: () => {},
    identity: (x) => x,
    constant: (x) => () => x,
    once(fn) {
      let called = false, res;
      return function (...args) {
        if (!called) { called = true; res = fn.apply(this, args); }
        return res;
      };
    },
    range(start, end, step) {
      if (end === undefined) { end = start; start = 0; }
      const s = step === undefined ? (start < end ? 1 : -1) : step;
      if (s === 0) return [];
      const out = [];
      for (let i = start; s > 0 ? i < end : i > end; i += s) out.push(i);
      return out;
    },
    escape(str) {
      return str == null ? '' : String(str).replace(/[&<>"'`]/g, (c) => (
        { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;', '`': '&#96;' }[c]
      ));
    },
    unescape(str) {
      return str == null ? '' : String(str).replace(/&(?:amp|lt|gt|quot|#39|#96);/g, (m) => (
        { '&amp;': '&', '&lt;': '<', '&gt;': '>', '&quot;': '"', '&#39;': "'", '&#96;': '`' }[m]
      ));
    },
    padLeft(str, len = 0, chars = ' ') {
      return String(str == null ? '' : str).padStart(len, chars);
    },
    padRight(str, len = 0, chars = ' ') {
      return String(str == null ? '' : str).padEnd(len, chars);
    },
    pad(str, len = 0, chars = ' ') {
      const s = String(str == null ? '' : str);
      if (s.length >= len) return s;
      const total = len - s.length;
      const left = Math.floor(total / 2);
      return s.padStart(s.length + left, chars).padEnd(len, chars);
    },
    capitalize(str) {
      const s = str == null ? '' : String(str);
      // Official Screeps ships lodash 3.10.1 where `_.capitalize` only uppercases the first char.
      return s ? s[0].toUpperCase() + s.slice(1) : '';
    },
    startsWith: (s, t, pos = 0) => String(s == null ? '' : s).startsWith(String(t), pos),
    endsWith: (s, t, pos) => String(s == null ? '' : s).endsWith(String(t), pos),
    trim: (s) => (s == null ? '' : String(s).trim()),
    repeat: (s, n = 1) => (s == null || n < 1 ? '' : String(s).repeat(n)),
    round(n, precision = 0) {
      const f = Math.pow(10, precision);
      return Math.round(Number(n) * f) / f;
    },
    random(lower = 0, upper, floating) {
      if (typeof upper === 'boolean') { floating = upper; upper = undefined; }
      if (upper === undefined) { upper = lower; lower = 0; }
      if (lower > upper) { const t = lower; lower = upper; upper = t; }
      const fl = floating || !Number.isInteger(lower) || !Number.isInteger(upper);
      return fl ? lower + Math.random() * (upper - lower) : lower + Math.floor(Math.random() * (upper - lower + 1));
    },
    slice: (a, start = 0, end) => vals(a).slice(start, end),
    sortByOrder(c, iteratees, orders) {
      const iters = (Array.isArray(iteratees) ? iteratees : [iteratees]).map(toIter);
      const ords = Array.isArray(orders) ? orders : [orders];
      return vals(c).slice().sort((a, b) => {
        for (let i = 0; i < iters.length; i++) {
          const va = iters[i](a), vb = iters[i](b);
          if (va !== vb) {
            const desc = ords[i] === false || ords[i] === 'desc';
            return (va < vb ? -1 : 1) * (desc ? -1 : 1);
          }
        }
        return 0;
      });
    },
    sortByAll(c, ...iteratees) {
      return methods.sortByOrder(c, iteratees.flat(), []);
    },
    where: (c, props) => methods.filter(c, props),
    findWhere: (c, props) => methods.find(c, props),
    has: (o, path) => {
      if (!o) return false;
      const parts = Array.isArray(path) ? path : String(path).replace(/\[(\d+)\]/g, '.$1').split('.').filter(Boolean);
      let cur = o;
      for (const k of parts) {
        if (cur == null || !Object.prototype.hasOwnProperty.call(cur, k)) return false;
        cur = cur[k];
      }
      return parts.length > 0;
    },
    toArray: vals,
    isFinite: Number.isFinite,
    isNaN: Number.isNaN,
    isNil: (v) => v == null,
    transform(c, fn, acc) {
      const out = acc !== undefined ? acc : (Array.isArray(c) ? [] : {});
      if (Array.isArray(c)) {
        for (let i = 0; i < c.length; i++) if (fn(out, c[i], i, c) === false) break;
      } else if (c && typeof c === 'object') {
        for (const [k, v] of Object.entries(c)) if (fn(out, v, k, c) === false) break;
      }
      return out;
    },
    chunk(a, size = 1) {
      const arr = vals(a), out = [], n = Math.max(1, Math.trunc(size));
      for (let i = 0; i < arr.length; i += n) out.push(arr.slice(i, i + n));
      return out;
    },
    uniqBy(a, p) {
      const fn = toIter(p), seen = new Set(), out = [];
      for (const x of vals(a)) {
        const k = fn(x);
        if (!seen.has(k)) { seen.add(k); out.push(x); }
      }
      return out;
    },
  };
  methods.each = methods.forEach;
  methods.any = methods.some;
  methods.all = methods.every;
  methods.contains = methods.includes;
  methods.indexBy = methods.keyBy;
  methods.pluck = methods.map;
  methods.extend = methods.assign;
  methods.sumBy = methods.sum;
  methods.minBy = methods.min;
  methods.maxBy = methods.max;
  methods.orderBy = methods.sortByOrder;
  methods.head = methods.first;
  methods.tail = methods.drop;
  methods.rest = methods.drop;
  methods.padStart = methods.padLeft;
  methods.padEnd = methods.padRight;
  methods.minBy = methods.min;
  methods.maxBy = methods.max;
  methods.head = methods.first;
  Object.assign(_, methods);
  for (const [k, fn] of Object.entries(methods)) {
    LodashChain.prototype[k] = function (...args) {
      return new LodashChain(fn(this._v, ...args));
    };
  }
  globalThis._ = _;
})();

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

function bindEntityMemory(obj, bucket, key) {
  Object.defineProperty(obj, 'memory', {
    enumerable: true,
    configurable: true,
    get() {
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
    .map((e) => ({
      effect: e.id,
      power: e.id,
      level: e.level,
      ticksRemaining: Math.max(0, e.end_time - now),
    }));
}

function buildDefaultCostMatrix(roomName, opts) {
  const cm = new CostMatrix();
  const room = globalThis.Game && globalThis.Game.rooms && globalThis.Game.rooms[roomName];
  if (!room) return cm;
  const ignoreRoads = !!(opts && opts.ignoreRoads);
  const ignoreDestructible = !!(opts && opts.ignoreDestructibleStructures);
  const ignoreCreeps = !!(opts && opts.ignoreCreeps);
  const mySafeMode = !!(room.controller && room.controller.my && room.controller.safeMode);
  for (const s of room.find(FIND_STRUCTURES)) {
    if (s.structureType === STRUCTURE_ROAD) {
      if (!ignoreRoads && cm.get(s.pos.x, s.pos.y) === 0) cm.set(s.pos.x, s.pos.y, 1);
    } else if (s.structureType === STRUCTURE_RAMPART) {
      if (!ignoreDestructible && !s.my && !s.isPublic) cm.set(s.pos.x, s.pos.y, 255);
    } else if (s.structureType !== STRUCTURE_CONTAINER && s.structureType !== STRUCTURE_PORTAL && s.structureType !== STRUCTURE_KEEPER_LAIR && s.structureType !== STRUCTURE_EXTRACTOR && s.structureType !== STRUCTURE_TERMINAL_NODE) {
      if (!ignoreDestructible || s.structureType === STRUCTURE_CONTROLLER || s.structureType === STRUCTURE_POWER_BANK) {
        cm.set(s.pos.x, s.pos.y, 255);
      }
    }
  }
  for (const si of room.find(FIND_MY_CONSTRUCTION_SITES)) {
    if (si.structureType !== STRUCTURE_ROAD && si.structureType !== STRUCTURE_CONTAINER && si.structureType !== STRUCTURE_RAMPART && si.structureType !== STRUCTURE_EXTRACTOR) {
      cm.set(si.pos.x, si.pos.y, 255);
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
    return this.getRangeTo(first, isXY ? second : undefined) <= range;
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
    const list = Array.isArray(objects)
      ? (opts && opts.filter ? globalThis._.filter(objects, opts.filter) : objects)
      : globalThis.Game && globalThis.Game.rooms[this.roomName]
        ? globalThis.Game.rooms[this.roomName].find(objects, opts)
        : [];
    if (!list.length) return null;
    const range = opts && opts.range !== undefined ? opts.range : 1;
    const goals = list.map((o) => ({ pos: o.pos || o, range }));
    const searchOpts = Object.assign(
      {
        plainCost: opts && opts.ignoreRoads ? 1 : 2,
        swampCost: opts && opts.ignoreRoads ? 5 : 10,
        maxRooms: 1,
        roomCallback: (rn) => {
          let cm = buildDefaultCostMatrix(rn, opts);
          if (opts && typeof opts.costCallback === 'function') {
            const ret = opts.costCallback(rn, cm);
            if (ret instanceof CostMatrix) cm = ret;
          }
          return cm;
        },
      },
      opts,
    );
    const res = globalThis.PathFinder.search(this, goals, searchOpts);
    const endPos = res.path.length ? res.path[res.path.length - 1] : this;
    return endPos.findClosestByRange(list);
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
    return room ? room.lookForAt(type, this) : [];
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
        return { room: p.roomName, x: p.x | 0, y: p.y | 0, range: g.range || 0 };
      });
    if (!goalList.length) return { path: [], ops: 0, cost: 0, incomplete: false };
    const cleanOpts = opts ? Object.assign({}, opts) : {};
    const roomCb = typeof cleanOpts.roomCallback === 'function' ? cleanOpts.roomCallback : undefined;
    delete cleanOpts.roomCallback;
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
  if (!Array.isArray(path) || !path.length) return ERR_NOT_FOUND;
  const idx = path.findIndex((s) => s.x === actor.pos.x && s.y === actor.pos.y);
  let next = idx >= 0 ? path[idx + 1] : path[0];
  if (!next) return OK;
  if (idx < 0 && !actor.pos.isNearTo(next.x, next.y)) return ERR_NOT_FOUND;
  return actor.move(next.direction || actor.pos.getDirectionTo(next.x, next.y));
}

function actorMoveTo(actor, firstArg, secondArg, thirdArg) {
  if (actor.fatigue > 0) return ERR_TIRED;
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
  const range = opts && opts.range !== undefined ? opts.range : 0;
  if (actor.pos.getRangeTo(dest) <= range) return OK;

  const reuse = opts && opts.reusePath !== undefined ? opts.reusePath : 5;
  const mem = reuse > 0 && actor.my && actor.memory && typeof actor.memory === 'object' ? actor.memory : null;
  if (mem && mem._move) {
    const mv = mem._move;
    if (
      mv.dest
      && mv.dest.x === dest.x
      && mv.dest.y === dest.y
      && mv.dest.room === dest.roomName
      && mv.room === actor.pos.roomName
      && globalThis.Game.time - mv.time < reuse
      && typeof mv.path === 'string'
      && mv.path.length >= 5
    ) {
      const code = actorMoveByPath(actor, mv.path);
      if (code === OK) return OK;
    }
  }
  if (opts && opts.noPathFinding) return ERR_NOT_FOUND;

  const searchOpts = Object.assign(
    {
      plainCost: opts && opts.ignoreRoads ? 1 : 2,
      swampCost: opts && opts.ignoreRoads ? 5 : 10,
      maxOps:
        opts && opts.maxOps !== undefined
          ? opts.maxOps
          : destRoom !== actor.pos.roomName
            ? 20000
            : 2000,
      roomCallback: (rn) => {
        let cm = buildDefaultCostMatrix(rn, opts);
        if (opts && typeof opts.costCallback === 'function') {
          const ret = opts.costCallback(rn, cm);
          if (ret instanceof CostMatrix) cm = ret;
        }
        return cm;
      },
    },
    opts,
  );
  const res = globalThis.PathFinder.search(actor.pos, { pos: dest, range }, searchOpts);
  if (!res.path.length) return ERR_NO_PATH;

  if (opts && opts.visualizePathStyle && actor.room && actor.room.visual) {
    const pts = [[actor.pos.x, actor.pos.y]];
    for (const p of res.path) {
      if (p.roomName !== actor.pos.roomName) break;
      pts.push([p.x, p.y]);
    }
    if (pts.length > 1) actor.room.visual.poly(pts, opts.visualizePathStyle);
  }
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
        path: Room.serializePath(localSteps),
        room: actor.pos.roomName,
      };
    }
  }
  return actor.move(actor.pos.getDirectionTo(res.path[0]));
}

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
    owner: { username: String(raw.owner) },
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
    saying: raw.say ? raw.say.message : undefined,
    effects: hydrateEffects(rawEffects, raw.id),
    ticksToLive: raw.age_time != null ? raw.age_time - globalThis.Game.time : undefined,
  });
  bindEntityMemory(c, 'creeps', raw.name);
  const act = (action) => submitIntent(room.name, { Creep: { actor: c.id, action } });
  c.getActiveBodyparts = (type) => body.filter((p) => p.type === type && p.hits > 0).length;
  c.notifyWhenAttacked = () => OK;
  c.cancelOrder = () => ERR_NOT_FOUND;
  c.move = (target) => {
    if (typeof target === 'number') {
      const d = DIR_TO_ENUM[target];
      return d ? act({ Move: d }) : ERR_INVALID_ARGS;
    }
    if (target && target.id) return act({ MoveToCreep: target.id });
    return ERR_INVALID_ARGS;
  };
  c.moveTo = (first, second, third) => actorMoveTo(c, first, second, third);
  c.moveByPath = (path) => actorMoveByPath(c, path);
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

function wrapStructure(raw, room, myUserId, rawEffects, powerEnabled) {
  const stype = structureTypeFromData(raw.data);
  const s = Object.create(STRUCTURE_PROTOTYPES[stype] || Structure.prototype);
  const store = makeStore(raw.store, stype === 'lab');
  const now = globalThis.Game.time;
  Object.assign(s, {
    id: raw.id,
    structureType: stype,
    my: raw.owner == null ? undefined : raw.owner === myUserId,
    owner: raw.owner != null ? { username: String(raw.owner) } : undefined,
    pos: posFromPacked(raw.pos, room.name),
    room,
    hits: raw.hits,
    hitsMax: raw.hits_max,
    store,
    effects: hydrateEffects(rawEffects, raw.id),
    isActive: () => !raw.off,
    notifyWhenAttacked: () => OK,
    destroy: () => submitIntent(room.name, { Room: { DestroyStructure: raw.id } }),
  });
  if (raw.data && raw.data.Spawn) {
    s.name = raw.data.Spawn.name;
    s.energy = store[RESOURCE_ENERGY] || 0;
    s.energyCapacity = store.getCapacity(RESOURCE_ENERGY) || 0;
    bindEntityMemory(s, 'spawns', s.name);
    s.spawning = raw.data.Spawn.spawning
      ? {
          name: raw.data.Spawn.spawning.name,
          needTime: raw.data.Spawn.spawning.need_time,
          remainingTime: raw.data.Spawn.spawning.spawn_time - now,
          directions: raw.data.Spawn.spawning.directions || [],
          spawn: s,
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
      if (opts && opts.dryRun) {
        if (!s.my) return ERR_NOT_OWNER;
        if (s.spawning) return ERR_BUSY;
        if (!mapped.length || mapped.length > 50 || !name) return ERR_INVALID_ARGS;
        if (globalThis.Game.creeps[String(name)]) return ERR_NAME_EXISTS;
        const cost = mapped.reduce((a, p) => a + (globalThis.BODYPART_COST[p] || 0), 0);
        return room.energyAvailable >= cost ? OK : ERR_NOT_ENOUGH_ENERGY;
      }
      const code = submitIntent(room.name, {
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
      if (code === OK) {
        const cname = String(name);
        if (!globalThis.Memory.creeps) globalThis.Memory.creeps = {};
        if (opts && opts.memory && typeof opts.memory === 'object') {
          globalThis.Memory.creeps[cname] = opts.memory;
        } else if (!globalThis.Memory.creeps[cname]) {
          globalThis.Memory.creeps[cname] = {};
        }
        const placeholder = Object.create(Creep.prototype);
        const cap = mapped.filter((p) => p === CARRY).length * 50;
        const pStore = makeStore({ held: [], capacity: { General: cap } }, false);
        Object.assign(placeholder, {
          name: cname,
          spawning: true,
          my: true,
          owner: s.owner,
          pos: s.pos,
          room,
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
        bindEntityMemory(placeholder, 'creeps', cname);
        globalThis.Game.creeps[cname] = placeholder;
      }
      return code;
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
    s.progressTotal = globalThis.CONTROLLER_LEVELS && globalThis.CONTROLLER_LEVELS[c.level];
    s.ticksToDowngrade = c.downgrade_time != null ? Math.max(0, c.downgrade_time - now) : undefined;
    s.safeMode = c.safe_mode != null ? Math.max(0, c.safe_mode - now) : undefined;
    s.safeModeAvailable = c.safe_mode_available;
    s.safeModeCooldown = c.safe_mode_cooldown != null ? Math.max(0, c.safe_mode_cooldown - now) : undefined;
    s.upgradeBlocked = c.upgrade_blocked != null ? Math.max(0, c.upgrade_blocked - now) : undefined;
    s.reservation = c.reservation
      ? { username: String(c.reservation.user), ticksToEnd: Math.max(0, c.reservation.end_time - now) }
      : undefined;
    s.sign = c.sign
      ? { username: String(c.sign.user), text: c.sign.text, time: c.sign.time, datetime: new Date(c.sign.time * 1000) }
      : undefined;
    s.isPowerEnabled = !!powerEnabled;
    s.unclaim = () => submitIntent(room.name, { Controller: { actor: s.id, action: 'Unclaim' } });
    s.activateSafeMode = () =>
      submitIntent(room.name, { Controller: { actor: s.id, action: 'ActivateSafeMode' } });
  } else if (stype === 'tower') {
    s.energy = store[RESOURCE_ENERGY] || 0;
    s.energyCapacity = store.getCapacity(RESOURCE_ENERGY) || 0;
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
    s.energy = store[RESOURCE_ENERGY] || 0;
    s.energyCapacity = store.getCapacity(RESOURCE_ENERGY) || 0;
    s.cooldown = raw.data.Link.cooldown;
    s.transferEnergy = (t, amount) =>
      t && t.id
        ? submitIntent(room.name, {
            LinkTransfer: { actor: s.id, target: t.id, amount: amount === undefined ? null : amount },
          })
        : ERR_INVALID_TARGET;
  } else if (raw.data && raw.data.Rampart) {
    s.isPublic = raw.data.Rampart.is_public;
    s.ticksToDecay = Math.max(0, raw.data.Rampart.next_decay_time - now);
    s.setPublic = (isPublic) =>
      submitIntent(room.name, { SetPublic: { actor: s.id, is_public: !!isPublic } });
  } else if (raw.data && raw.data.Road) {
    s.ticksToDecay = Math.max(0, raw.data.Road.next_decay_time - now);
  } else if (raw.data && raw.data.Container) {
    s.ticksToDecay = Math.max(0, raw.data.Container.next_decay_time - now);
  } else if (raw.data && raw.data.Terminal) {
    s.cooldown = Math.max(0, raw.data.Terminal.cooldown_time - now);
    s.send = (resource, amount, targetRoom) =>
      submitIntent(room.name, {
        TerminalSend: { actor: s.id, resource, amount, target_room: String(targetRoom) },
      });
  } else if (stype === 'observer') {
    s.observeRoom = (targetRoom) =>
      submitIntent(room.name, { ObserveRoom: { actor: s.id, target_room: String(targetRoom) } });
  } else if (stype === 'powerSpawn') {
    s.energy = store[RESOURCE_ENERGY] || 0;
    s.energyCapacity = store.getCapacity(RESOURCE_ENERGY) || 0;
    s.power = store[RESOURCE_POWER] || 0;
    s.powerCapacity = store.getCapacity(RESOURCE_POWER) || 0;
    s.processPower = () => submitIntent(room.name, { ProcessPower: { actor: s.id } });
  } else if (raw.data && raw.data.Nuker) {
    s.cooldown = Math.max(0, raw.data.Nuker.cooldown_time - now);
    s.energy = store[RESOURCE_ENERGY] || 0;
    s.energyCapacity = store.getCapacity(RESOURCE_ENERGY) || 0;
    s.ghodium = store[RESOURCE_GHODIUM] || 0;
    s.ghodiumCapacity = store.getCapacity(RESOURCE_GHODIUM) || 0;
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
    const heldMineral = (raw.store && Array.isArray(raw.store.held) ? raw.store.held : []).find(
      ([r, a]) => r !== RESOURCE_ENERGY && a > 0,
    );
    s.cooldown = Math.max(0, raw.data.Lab.cooldown_time - now);
    s.mineralType = heldMineral ? heldMineral[0] : undefined;
    s.mineralAmount = heldMineral ? heldMineral[1] : 0;
    s.mineralCapacity = LAB_MINERAL_CAPACITY || 3000;
    s.energy = store[RESOURCE_ENERGY] || 0;
    s.energyCapacity = store.getCapacity(RESOURCE_ENERGY) || 0;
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
    s.cooldown = Math.max(0, raw.data.Factory.cooldown_time - now);
    s.produce = (resource) => submitIntent(room.name, { FactoryProduce: { actor: s.id, resource } });
  } else if (raw.data && raw.data.Extractor) {
    s.cooldown = raw.data.Extractor.cooldown || 0;
  } else if (raw.data && raw.data.PowerBank) {
    s.power = raw.data.PowerBank.power || 0;
    s.ticksToDecay = Math.max(0, raw.data.PowerBank.decay_time - now);
  } else if (raw.data && raw.data.Portal) {
    s.destination = posFromPacked(raw.data.Portal.destination_pos, raw.data.Portal.destination_room);
    s.ticksToDecay = raw.data.Portal.decay_time != null ? Math.max(0, raw.data.Portal.decay_time - now) : undefined;
  } else if (raw.data && raw.data.KeeperLair) {
    s.ticksToSpawn = raw.data.KeeperLair.next_spawn_time != null ? Math.max(0, raw.data.KeeperLair.next_spawn_time - now) : undefined;
  } else if (raw.data && raw.data.InvaderCore) {
    s.level = raw.data.InvaderCore.level;
    s.ticksToDeploy = raw.data.InvaderCore.deploy_time != null ? Math.max(0, raw.data.InvaderCore.deploy_time - now) : undefined;
  } else if (raw.data && raw.data.TerminalNode) {
    s.isActive = () => !!raw.data.TerminalNode.active;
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
      const xy = typeof b.pos === 'number' ? { x: b.pos & 63, y: (b.pos >> 6) & 63 } : { x: 0, y: 0 };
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
      const xy = typeof k.Exit.pos === 'number' ? { x: k.Exit.pos & 63, y: (k.Exit.pos >> 6) & 63 } : { x: 0, y: 0 };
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
      owner: { username: String(si.owner) },
      structureType: si.structure_type,
      progress: si.progress,
      progressTotal: si.progress_total,
      name: si.name || undefined,
      remove: () => submitIntent(roomName, { Room: { RemoveConstructionSite: si.id } }),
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
      creep: { id: t.creep_id, name: t.creep_name, my: t.creep_owner === myUserId },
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
      structure: { id: r.structure_id, structureType: r.structure_type },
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
  const roomFlags = () =>
    Object.values(globalThis.Game.flags || {}).filter((f) => f.pos.roomName === roomName);
  const findExits = (dir) => {
    const terr = room.getTerrain();
    const out = [];
    const pushIfOpen = (x, y) => { if (terr.get(x, y) !== 1) out.push(new RoomPosition(x, y, roomName)); };
    if (dir === FIND_EXIT_TOP || dir === FIND_EXIT) for (let x = 0; x < 50; x++) pushIfOpen(x, 0);
    if (dir === FIND_EXIT_RIGHT || dir === FIND_EXIT) for (let y = 0; y < 50; y++) pushIfOpen(49, y);
    if (dir === FIND_EXIT_BOTTOM || dir === FIND_EXIT) for (let x = 0; x < 50; x++) pushIfOpen(x, 49);
    if (dir === FIND_EXIT_LEFT || dir === FIND_EXIT) for (let y = 0; y < 50; y++) pushIfOpen(0, y);
    return out;
  };

  room.visual = new RoomVisual(roomName);
  const hydratedEvents = hydrateEventLog(raw.events);
  room.getEventLog = (asRaw) => (asRaw ? JSON.stringify(hydratedEvents) : hydratedEvents);
  room.getTerrain = () => globalThis.Game.map.getRoomTerrain(roomName);
  room.getPositionAt = (x, y) =>
    x >= 0 && x <= 49 && y >= 0 && y <= 49 ? new RoomPosition(x, y, roomName) : null;
  room.find = (type, opts) => {
    let list = [];
    if (type === FIND_EXIT_TOP || type === FIND_EXIT_RIGHT || type === FIND_EXIT_BOTTOM || type === FIND_EXIT_LEFT || type === FIND_EXIT) {
      list = findExits(type);
    } else if (type === FIND_SOURCES) list = sources;
    else if (type === FIND_SOURCES_ACTIVE) list = sources.filter((s) => s.energy > 0);
    else if (type === FIND_CREEPS) list = creeps.filter((c) => !c.spawning);
    else if (type === FIND_MY_CREEPS) list = creeps.filter((c) => c.my && !c.spawning);
    else if (type === FIND_HOSTILE_CREEPS) list = creeps.filter((c) => !c.my && !c.spawning);
    else if (type === FIND_POWER_CREEPS) list = powerCreeps;
    else if (type === FIND_MY_POWER_CREEPS) list = powerCreeps.filter((c) => c.my);
    else if (type === FIND_HOSTILE_POWER_CREEPS) list = powerCreeps.filter((c) => !c.my);
    else if (type === FIND_STRUCTURES) list = structures;
    else if (type === FIND_MY_STRUCTURES) list = structures.filter((s) => s.my);
    else if (type === FIND_HOSTILE_STRUCTURES) list = structures.filter((s) => s.my === false && s.owner);
    else if (type === FIND_MY_SPAWNS) list = structures.filter((s) => s.my && s.structureType === 'spawn');
    else if (type === FIND_HOSTILE_SPAWNS) list = structures.filter((s) => s.my === false && s.structureType === 'spawn');
    else if (type === FIND_CONSTRUCTION_SITES) list = sites;
    else if (type === FIND_MY_CONSTRUCTION_SITES) list = sites.filter((s) => s.my);
    else if (type === FIND_HOSTILE_CONSTRUCTION_SITES) list = sites.filter((s) => !s.my);
    else if (type === FIND_DROPPED_RESOURCES) list = resources;
    else if (type === FIND_TOMBSTONES) list = tombstones;
    else if (type === FIND_RUINS) list = ruins;
    else if (type === FIND_MINERALS) list = minerals;
    else if (type === FIND_DEPOSITS) list = deposits;
    else if (type === FIND_NUKES) list = nukes;
    else if (type === FIND_FLAGS) list = roomFlags();
    if (opts && opts.filter !== undefined) return globalThis._.filter(list, opts.filter);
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
    for (const n of nukes) if (at(n)) out.push({ type: LOOK_NUKES, nuke: n });
    for (const f of roomFlags()) if (at(f)) out.push({ type: LOOK_FLAGS, flag: f });
    const tVal = room.getTerrain().get(x, y);
    out.push({ type: LOOK_TERRAIN, terrain: tVal === 1 || tVal === 3 ? 'wall' : tVal === 2 ? 'swamp' : 'plain' });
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
  room.lookForAtArea = (type, top, left, bottom, right, asArray) => {
    if (asArray) {
      const arr = [];
      for (let y = top; y <= bottom; y++) {
        for (let x = left; x <= right; x++) {
          for (const v of room.lookForAt(type, x, y)) arr.push({ type, x, y, [type]: v });
        }
      }
      return arr;
    }
    const grid = {};
    for (let y = top; y <= bottom; y++) {
      grid[y] = {};
      for (let x = left; x <= right; x++) grid[y][x] = room.lookForAt(type, x, y);
    }
    return grid;
  };
  room.findPath = (fromPos, toPos, opts) => {
    const fp = fromPos.pos || fromPos;
    const tp = toPos.pos || toPos;
    if (fp.roomName !== roomName || fp.isEqualTo(tp)) return opts && opts.serialize ? '' : [];
    const range = opts && opts.range !== undefined ? opts.range : 0;
    const searchOpts = Object.assign(
      {
        plainCost: opts && opts.ignoreRoads ? 1 : 2,
        swampCost: opts && opts.ignoreRoads ? 5 : 10,
        maxOps:
          opts && opts.maxOps !== undefined
            ? opts.maxOps
            : fp.roomName !== tp.roomName
              ? 20000
              : 2000,
        roomCallback: (rn) => {
          let cm = buildDefaultCostMatrix(rn, opts);
          if (opts && typeof opts.costCallback === 'function') {
            const ret = opts.costCallback(rn, cm);
            if (ret instanceof CostMatrix) cm = ret;
          }
          return cm;
        },
      },
      opts,
    );
    const res = globalThis.PathFinder.search(fp, { pos: tp, range: Math.max(1, range) }, searchOpts);
    if (!range && ((res.path.length && res.path[res.path.length - 1].isNearTo(tp) && !res.path[res.path.length - 1].isEqualTo(tp)) || (!res.path.length && fp.isNearTo(tp)))) {
      res.path.push(tp);
    }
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
    return opts && opts.serialize ? Room.serializePath(out) : out;
  };
  room.createFlag = (first, second, name, color, secondaryColor) => {
    if (first && typeof first === 'object') {
      const p = first.pos || first;
      return new RoomPosition(p.x, p.y, roomName).createFlag(second, name, color);
    }
    return new RoomPosition(first, second, roomName).createFlag(name, color, secondaryColor);
  };
  room.createConstructionSite = (first, second, third, fourth) => {
    const isPos = first && typeof first === 'object';
    const x = isPos ? (first.pos ? first.pos.x : first.x) : first;
    const y = isPos ? (first.pos ? first.pos.y : first.y) : second;
    const structureType = isPos ? second : third;
    const name = isPos ? third : fourth;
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
  setLocal(v) { this._local = v == null ? null : String(v); },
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
    __overtick_set_active_segments(JSON.stringify(ids.map((n) => Number(n))));
  },
  setPublicSegments(ids) {
    if (!Array.isArray(ids) || ids.length > 10) throw new Error('At most 10 public segments allowed');
    __overtick_set_public_segments(JSON.stringify(ids.map((n) => Number(n))));
  },
  setActiveForeignSegment(username, id) {
    if (username === null || username === undefined) {
      __overtick_set_active_foreign_segment('', undefined);
    } else {
      __overtick_set_active_foreign_segment(String(username), id === undefined ? undefined : Number(id));
    }
  },
};
globalThis.console = {
  log(...args) {
    __overtick_log(args.map((a) => (typeof a === 'string' ? a : JSON.stringify(a))).join(' '));
  },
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
  const clean = name.replace(/^\.\//, '').replace(/\.js$/, '');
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
    return this._raw.charCodeAt(y * 50 + x) - 48;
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

function wrapRoomPowerCreep(raw, room, myUserId, rawEffects) {
  const store = makeStore(raw.store, false);
  const pc = Object.assign(Object.create(PowerCreep.prototype), {
    id: raw.id,
    name: raw.name,
    className: raw.class,
    my: raw.owner === myUserId,
    owner: { username: String(raw.owner) },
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
    saying: raw.say ? raw.say.message : undefined,
    effects: hydrateEffects(rawEffects, raw.id),
    powers: hydratePowerMap(raw.powers),
  });
  bindEntityMemory(pc, 'powerCreeps', raw.name);
  const act = (action) => submitIntent(room.name, { PowerCreep: { actor: pc.id, action } });
  pc.notifyWhenAttacked = () => OK;
  pc.cancelOrder = () => ERR_NOT_FOUND;
  pc.move = (dir) => {
    const d = DIR_TO_ENUM[dir];
    return d ? act({ Move: d }) : ERR_INVALID_ARGS;
  };
  pc.moveTo = (first, second, third) => actorMoveTo(pc, first, second, third);
  pc.moveByPath = (path) => actorMoveByPath(pc, path);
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
  pc.delete = (cancel) =>
    submitGlobalIntent({
      PowerCreep: cancel ? { CancelDelete: { id: pc.id } } : { Delete: { id: pc.id } },
    });
  pc.rename = (name) => submitGlobalIntent({ PowerCreep: { Rename: { id: pc.id, name: String(name) } } });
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
  });
  bindEntityMemory(f, 'flags', raw.name);
  return f;
}

function findRoomRoute(fromRoom, toRoom, opts) {
  const start = fromRoom && fromRoom.name ? String(fromRoom.name) : String(fromRoom);
  const goal = toRoom && toRoom.name ? String(toRoom.name) : String(toRoom);
  if (start === goal) return [];
  const dist = Object.create(null);
  const prev = Object.create(null);
  const visited = Object.create(null);
  dist[start] = 0;
  const open = [start];
  while (open.length) {
    let bestIdx = 0;
    for (let i = 1; i < open.length; i++) {
      if (dist[open[i]] < dist[open[bestIdx]]) bestIdx = i;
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
      let weight = 1;
      if (opts && typeof opts.routeCallback === 'function') {
        const w = opts.routeCallback(next, cur);
        if (w === Infinity || w === false) continue;
        if (typeof w === 'number' && w > 0) weight = w;
      }
      const nd = dist[cur] + weight;
      if (dist[next] === undefined || nd < dist[next]) {
        dist[next] = nd;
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
  const txs = (snap.transactions || []).map((t, idx) => ({
    transactionId: `${t.time}_${idx}`,
    time: t.time,
    sender: t.sender != null ? { username: String(t.sender) } : undefined,
    recipient: t.recipient != null ? { username: String(t.recipient) } : undefined,
    resourceType: t.resource_type,
    amount: t.amount,
    from: t.from,
    to: t.to,
    order: t.order_id ? { id: t.order_id } : undefined,
  }));
  const incomingTransactions = txs.filter((t) => t.recipient && t.recipient.username === String(snap.user));
  const outgoingTransactions = txs.filter((t) => t.sender && t.sender.username === String(snap.user));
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
      for (const o of allOrders) {
        if (!o.active || (resourceType && o.resourceType !== resourceType)) continue;
        const entry = grouped[o.resourceType] || (grouped[o.resourceType] = { sum: 0, count: 0, vol: 0 });
        entry.sum += o.price;
        entry.count += 1;
        entry.vol += o.remainingAmount;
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
  const objById = Object.create(null);
  const rooms = Object.create(null);
  const creeps = Object.create(null);
  const spawns = Object.create(null);
  const structures = Object.create(null);
  const constructionSites = Object.create(null);
  const flags = Object.create(null);
  const powerCreeps = Object.create(null);
  for (const k of Object.keys(__visualStore)) delete __visualStore[k];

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
    cpu: {
      limit: cpuLimit,
      tickLimit: Math.max(cpuLimit, 500),
      bucket: 10000,
      getUsed: () => __overtick_cpu_used(),
      getHeapStatistics: () => ({
        total_heap_size: 16777216,
        total_heap_size_executable: 1048576,
        total_physical_size: 16777216,
        total_available_size: 251658240,
        used_heap_size: 8388608,
        heap_size_limit: 268435456,
        malloced_memory: 0,
        peak_malloced_memory: 0,
        externally_allocated_size: 0,
      }),
      halt: () => {},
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
    notify: () => {},
    map: {
      hasTerminalConnection: (r1, r2) => __overtick_has_terminal_connection(String(r1), String(r2)),
      getRoomTerrain: (roomName) => new RoomTerrain(roomName),
      describeExits: (roomName) => {
        const raw = __overtick_describe_exits(String(roomName));
        return raw ? JSON.parse(raw) : null;
      },
      findRoute: (fromRoom, toRoom, opts) => findRoomRoute(fromRoom, toRoom, opts),
      findExit(fromRoom, toRoom, opts) {
        const route = findRoomRoute(fromRoom, toRoom, opts);
        if (!Array.isArray(route)) return route;
        return route.length ? route[0].exit : ERR_NO_PATH;
      },
      getRoomLinearDistance: (r1, r2) => {
        const a = parseRoomXY(r1);
        const b = parseRoomXY(r2);
        return a && b ? Math.max(Math.abs(a[0] - b[0]), Math.abs(a[1] - b[1])) : Infinity;
      },
      getRoomStatus: (roomName) => {
        const info = snap.room_status && snap.room_status[String(roomName)];
        return info
          ? { status: info.status, timestamp: info.end_time != null ? info.end_time : null }
          : { status: 'normal', timestamp: null };
      },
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
      const unspawned = Object.assign(Object.create(PowerCreep.prototype), {
        id: acc.id,
        name: acc.name,
        className: acc.class,
        my: true,
        level: acc.level,
        hitsMax: acc.hits_max,
        store: makeStore({ held: [], capacity: { General: acc.store_capacity || 0 } }, false),
        powers: hydratePowerMap(acc.powers),
        spawnCooldownTime: acc.spawn_cooldown_time,
        deleteTime: acc.delete_time != null ? acc.delete_time : undefined,
        room: undefined,
        pos: undefined,
      });
      bindEntityMemory(unspawned, 'powerCreeps', acc.name);
      attachPowerCreepGlobalMethods(unspawned);
      powerCreeps[acc.name] = unspawned;
    }
  }

  const mainMod = globalThis.require('main');
  if (mainMod && typeof mainMod.loop === 'function') {
    mainMod.loop();
  }

  const consoleCmds = consoleJson ? JSON.parse(consoleJson) : [];
  for (const expr of consoleCmds) {
    try {
      const val = (0, eval)(expr);
      if (val !== undefined) {
        __overtick_console_result(typeof val === 'string' ? val : JSON.stringify(val));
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

  const segsOut = {};
  for (const [k, v] of Object.entries(globalThis.RawMemory.segments || {})) {
    if (typeof v === 'string') segsOut[k] = v;
  }
  if (Object.keys(segsOut).length > 0) {
    __overtick_save_segments(JSON.stringify(segsOut));
  }

  if (!__rawMemoryWrittenThisTick) {
    try {
      const serialized = JSON.stringify(globalThis.Memory);
      __lastSavedRawMemory = serialized;
      __overtick_set_raw_memory(serialized);
    } catch (_) {}
  } else {
    __lastSavedRawMemory = __overtick_get_raw_memory();
  }
};
