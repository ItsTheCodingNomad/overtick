// overtick-bridge-js: zero-wasm-bindgen Official Screeps JS runtime for unified overtick-wire .wasm bots.
"use strict";

const WIRE_MAGIC = 0x4f545704;
const CHANNEL_COUNT = 12;
const HOST_EXT_ROOM_STATUS = 0x4f540001;
const FLUSH_ERR_REFUSAL_CAP = -2;

const FIND_HOSTILE_CREEPS = 103;
const FIND_SOURCES = 105;
const FIND_DROPPED_RESOURCES = 106;
const FIND_STRUCTURES = 107;
const FIND_CONSTRUCTION_SITES = 111;
const FIND_MINERALS = 116;
const FIND_NUKES = 117;
const FIND_TOMBSTONES = 118;
const FIND_POWER_CREEPS = 119;
const FIND_DEPOSITS = 122;
const FIND_RUINS = 123;

function depositHarvestedFromCooldown(lastCd) {
  if (!lastCd || lastCd <= 0) return 0;
  if (lastCd <= 1) return 1;
  let h = Math.max(1, Math.floor(Math.pow((lastCd - 1) / 0.001, 1 / 1.2)));
  while (h > 1 && Math.ceil(0.001 * Math.pow(h - 1, 1.2)) >= lastCd) h--;
  while (Math.ceil(0.001 * Math.pow(h, 1.2)) < lastCd) h++;
  return h;
}

const BODY_PARTS = ["move", "work", "carry", "attack", "ranged_attack", "tough", "heal", "claim"];
const BODY_PART_ID = Object.fromEntries(BODY_PARTS.map((k, i) => [k, i]));

const STRUCTURES = [
  "spawn", "extension", "road", "constructedWall", "rampart", "keeperLair", "portal",
  "controller", "link", "storage", "tower", "observer", "powerBank", "powerSpawn",
  "extractor", "lab", "terminal", "container", "nuker", "factory", "invaderCore", "terminalNode",
];
const STRUCTURE_ID = Object.fromEntries(STRUCTURES.map((k, i) => [k, i]));

const RESOURCES = [
  "energy", "power", "H", "O", "U", "K", "L", "Z", "X", "G",
  "OH", "ZK", "UL", "UH", "UO", "KH", "KO", "LH", "LO", "ZH", "ZO", "GH", "GO",
  "UH2O", "UHO2", "KH2O", "KHO2", "LH2O", "LHO2", "ZH2O", "ZHO2", "GH2O", "GHO2",
  "XUH2O", "XUHO2", "XKH2O", "XKHO2", "XLH2O", "XLHO2", "XZH2O", "XZHO2", "XGH2O", "XGHO2",
  "ops", "silicon", "metal", "biomass", "mist",
  "utrium_bar", "lemergium_bar", "zynthium_bar", "keanium_bar", "ghodium_melt",
  "oxidant", "reductant", "purifier", "battery", "composite", "crystal", "liquid",
  "wire", "switch", "transistor", "microchip", "circuit", "device",
  "cell", "phlegm", "tissue", "muscle", "organoid", "organism",
  "alloy", "tube", "fixtures", "frame", "hydraulics", "machine",
  "condensate", "concentrate", "extract", "spirit", "emanation", "essence",
  "token", "cpuUnlock", "pixel", "accessKey",
];
const RESOURCE_ID = Object.fromEntries(RESOURCES.map((k, i) => [k, i]));

const ENERGY_ONLY_ST = new Set(["spawn", "extension", "tower", "link"]);
const STORED_ST = new Set([
  "spawn", "extension", "tower", "container", "storage", "link",
  "terminal", "lab", "factory", "powerSpawn", "nuker", "invaderCore", "powerBank",
]);

const HAS_TEXT_DECODER = typeof TextDecoder === "function";
const HAS_TEXT_ENCODER = typeof TextEncoder === "function";
const HAS_BUFFER = typeof Buffer === "function";
const TEXT_DECODER = HAS_TEXT_DECODER ? new TextDecoder("utf-8", { ignoreBOM: true }) : null;
const TEXT_ENCODER = HAS_TEXT_ENCODER ? new TextEncoder() : null;
const ALL_EVENTS_MASK = 0x1ffe;
const ST_SPAWN = 0, ST_EXTENSION = 1, ST_ROAD = 2, ST_WALL = 3, ST_RAMPART = 4, ST_KEEPER_LAIR = 5,
  ST_PORTAL = 6, ST_CONTROLLER = 7, ST_LINK = 8, ST_STORAGE = 9, ST_TOWER = 10, ST_OBSERVER = 11,
  ST_POWER_BANK = 12, ST_POWER_SPAWN = 13, ST_EXTRACTOR = 14, ST_LAB = 15, ST_TERMINAL = 16,
  ST_CONTAINER = 17, ST_NUKER = 18, ST_FACTORY = 19, ST_INVADER_CORE = 20, ST_TERMINAL_NODE = 21;
const EFFECTLESS_ST = new Uint8Array(24);
for (const k of [ST_EXTENSION, ST_KEEPER_LAIR, ST_PORTAL, ST_LINK, ST_TERMINAL_NODE]) EFFECTLESS_ST[k] = 1;

function utf8Decode(bytes, start, len) {
  if (len === 0) return "";
  if (len >= 32) {
    if (TEXT_DECODER !== null) return TEXT_DECODER.decode(bytes.subarray(start, start + len));
    if (HAS_BUFFER) return Buffer.from(bytes.buffer, bytes.byteOffset + start, len).toString("utf8");
  }
  let out = "";
  const end = start + len;
  for (let i = start; i < end; ) {
    let s = i;
    while (s < end && s - i < 8192 && bytes[s] < 0x80) s++;
    if (s > i) {
      out += String.fromCharCode.apply(null, bytes.subarray(i, s));
      i = s;
      continue;
    }
    const c = bytes[i++];
    if (c < 0xe0) out += String.fromCharCode(((c & 0x1f) << 6) | (bytes[i++] & 0x3f));
    else if (c < 0xf0)
      out += String.fromCharCode(((c & 0x0f) << 12) | ((bytes[i++] & 0x3f) << 6) | (bytes[i++] & 0x3f));
    else {
      const cp =
        (((c & 7) << 18) | ((bytes[i++] & 0x3f) << 12) | ((bytes[i++] & 0x3f) << 6) | (bytes[i++] & 0x3f)) -
        0x10000;
      out += String.fromCharCode(0xd800 + (cp >> 10), 0xdc00 + (cp & 0x3ff));
    }
  }
  return out;
}

function utf8EncodeInto(str, dst, pos) {
  const len = str.length;
  if (len >= 32 && TEXT_ENCODER !== null) {
    return pos + TEXT_ENCODER.encodeInto(str, dst.subarray(pos)).written;
  }
  let i = 0;
  for (; i < len; i++) {
    const c = str.charCodeAt(i);
    if (c >= 0x80) break;
    dst[pos++] = c;
  }
  for (; i < len; i++) {
    let c = str.charCodeAt(i);
    if (c >= 0xd800 && c <= 0xdbff && i + 1 < len) {
      const lo = str.charCodeAt(i + 1);
      if (lo >= 0xdc00 && lo <= 0xdfff) {
        c = ((c - 0xd800) << 10) + (lo - 0xdc00) + 0x10000;
        i++;
      } else c = 0xfffd;
    } else if (c >= 0xd800 && c <= 0xdfff) c = 0xfffd;
    if (c < 0x80) dst[pos++] = c;
    else if (c < 0x800) {
      dst[pos++] = 0xc0 | (c >> 6);
      dst[pos++] = 0x80 | (c & 0x3f);
    } else if (c < 0x10000) {
      dst[pos++] = 0xe0 | (c >> 12);
      dst[pos++] = 0x80 | ((c >> 6) & 0x3f);
      dst[pos++] = 0x80 | (c & 0x3f);
    } else {
      dst[pos++] = 0xf0 | (c >> 18);
      dst[pos++] = 0x80 | ((c >> 12) & 0x3f);
      dst[pos++] = 0x80 | ((c >> 6) & 0x3f);
      dst[pos++] = 0x80 | (c & 0x3f);
    }
  }
  return pos;
}

function utf8Bytes(str) {
  if (!str) return new Uint8Array(0);
  if (TEXT_ENCODER !== null) return TEXT_ENCODER.encode(str);
  const tmp = new Uint8Array(str.length * 3);
  const n = utf8EncodeInto(str, tmp, 0);
  return tmp.slice(0, n);
}

class WireWriter {
  constructor(initialCap = 65536) {
    this.buf = new Uint8Array(initialCap);
    this.dv = new DataView(this.buf.buffer);
    this.at = 0;
  }
  reset() {
    this.at = 0;
  }
  ensure(need) {
    if (this.at + need <= this.buf.length) return;
    let cap = this.buf.length * 2;
    while (this.at + need > cap) cap *= 2;
    const grown = new Uint8Array(cap);
    grown.set(this.buf.subarray(0, this.at));
    this.buf = grown;
    this.dv = new DataView(this.buf.buffer);
  }
  u8(v) {
    if (this.at >= this.buf.length) this.ensure(1);
    this.buf[this.at++] = v & 0xff;
  }
  bool(v) {
    if (this.at >= this.buf.length) this.ensure(1);
    this.buf[this.at++] = v ? 1 : 0;
  }
  u16(v) {
    if (this.at + 2 > this.buf.length) this.ensure(2);
    const b = this.buf;
    let a = this.at;
    b[a] = v & 0xff;
    b[a + 1] = (v >>> 8) & 0xff;
    this.at = a + 2;
  }
  i16(v) {
    if (this.at + 2 > this.buf.length) this.ensure(2);
    const b = this.buf;
    let a = this.at;
    b[a] = v & 0xff;
    b[a + 1] = (v >>> 8) & 0xff;
    this.at = a + 2;
  }
  u32(v) {
    if (this.at + 4 > this.buf.length) this.ensure(4);
    const b = this.buf;
    let a = this.at;
    b[a] = v & 0xff;
    b[a + 1] = (v >>> 8) & 0xff;
    b[a + 2] = (v >>> 16) & 0xff;
    b[a + 3] = (v >>> 24) & 0xff;
    this.at = a + 4;
  }
  i32(v) {
    if (this.at + 4 > this.buf.length) this.ensure(4);
    const b = this.buf;
    let a = this.at;
    b[a] = v & 0xff;
    b[a + 1] = (v >>> 8) & 0xff;
    b[a + 2] = (v >>> 16) & 0xff;
    b[a + 3] = (v >>> 24) & 0xff;
    this.at = a + 4;
  }
  u64(v) {
    if (this.at + 8 > this.buf.length) this.ensure(8);
    const b = this.buf;
    const a = this.at;
    if (typeof v === "number" && v >= 0 && v < 4294967296) {
      const lo = v >>> 0;
      b[a] = lo & 0xff; b[a + 1] = (lo >>> 8) & 0xff; b[a + 2] = (lo >>> 16) & 0xff; b[a + 3] = (lo >>> 24) & 0xff;
      b[a + 4] = 0; b[a + 5] = 0; b[a + 6] = 0; b[a + 7] = 0;
    } else {
      const n = typeof v === "number" ? Math.max(0, Math.floor(v)) : 0;
      this.dv.setUint32(a, n >>> 0, true);
      this.dv.setUint32(a + 4, Math.floor(n / 4294967296) >>> 0, true);
    }
    this.at = a + 8;
  }
  i64(v) {
    this.ensure(8);
    const n = typeof v === "number" ? Math.floor(v) : 0;
    const lo = n >>> 0;
    const hi = Math.floor((n - lo) / 4294967296) | 0;
    this.dv.setUint32(this.at, lo, true);
    this.dv.setInt32(this.at + 4, hi, true);
    this.at += 8;
  }
  u128Zero() {
    this.ensure(16);
    this.buf.fill(0, this.at, this.at + 16);
    this.at += 16;
  }
  raw(bytes) {
    this.ensure(bytes.length);
    this.buf.set(bytes, this.at);
    this.at += bytes.length;
  }
  strBytes(bytes) {
    const n = bytes.length;
    if (this.at + 4 + n > this.buf.length) this.ensure(4 + n);
    const b = this.buf;
    const a = this.at;
    b[a] = n & 0xff; b[a + 1] = (n >>> 8) & 0xff; b[a + 2] = (n >>> 16) & 0xff; b[a + 3] = (n >>> 24) & 0xff;
    if (n > 0) b.set(bytes, a + 4);
    this.at = a + 4 + n;
  }
  str(s) {
    if (!s) {
      this.u32(0);
      return;
    }
    this.ensure(4 + s.length * 3);
    const lenPos = this.at;
    this.at += 4;
    const end = utf8EncodeInto(s, this.buf, this.at);
    this.dv.setUint32(lenPos, end - this.at, true);
    this.at = end;
  }
  optStr(s) {
    if (s === undefined || s === null) this.u8(0);
    else {
      this.u8(1);
      this.str(String(s));
    }
  }
  optU32(v) {
    if (v === undefined || v === null) this.u8(0);
    else {
      this.u8(1);
      this.u32(v);
    }
  }
  optI32(v) {
    if (v === undefined || v === null || Number.isNaN(v)) this.u8(0);
    else {
      this.u8(1);
      this.i32(v);
    }
  }
  objIdWords(w0, w1, w2) {
    if (this.at + 12 > this.buf.length) this.ensure(12);
    const b = this.buf;
    let a = this.at;
    b[a] = w0 & 0xff; b[a + 1] = (w0 >>> 8) & 0xff; b[a + 2] = (w0 >>> 16) & 0xff; b[a + 3] = (w0 >>> 24) & 0xff;
    b[a + 4] = w1 & 0xff; b[a + 5] = (w1 >>> 8) & 0xff; b[a + 6] = (w1 >>> 16) & 0xff; b[a + 7] = (w1 >>> 24) & 0xff;
    b[a + 8] = w2 & 0xff; b[a + 9] = (w2 >>> 8) & 0xff; b[a + 10] = (w2 >>> 16) & 0xff; b[a + 11] = (w2 >>> 24) & 0xff;
    this.at = a + 12;
  }
  roomCoords(wx, wy) {
    if (this.at + 4 > this.buf.length) this.ensure(4);
    const b = this.buf;
    let a = this.at;
    b[a] = wx & 0xff; b[a + 1] = (wx >>> 8) & 0xff;
    b[a + 2] = wy & 0xff; b[a + 3] = (wy >>> 8) & 0xff;
    this.at = a + 4;
  }
  pos(x, y) {
    const idx = y * 50 + x;
    if (this.at + 2 > this.buf.length) this.ensure(2);
    const b = this.buf;
    let a = this.at;
    b[a] = idx & 0xff;
    b[a + 1] = (idx >>> 8) & 0xff;
    this.at = a + 2;
  }
  resource(name) {
    this.u8(RESOURCE_ID[name] ?? 0);
  }
}

class WireReader {
  constructor(buf, offset, len) {
    this.buf = buf;
    this.dv = new DataView(buf.buffer, buf.byteOffset, buf.byteLength);
    this.at = offset;
    this.end = offset + len;
  }
  u8() {
    return this.buf[this.at++];
  }
  i8() {
    const v = this.buf[this.at++];
    return v > 127 ? v - 256 : v;
  }
  bool() {
    return this.u8() !== 0;
  }
  u16() {
    const v = this.dv.getUint16(this.at, true);
    this.at += 2;
    return v;
  }
  i16() {
    const v = this.dv.getInt16(this.at, true);
    this.at += 2;
    return v;
  }
  u32() {
    const v = this.dv.getUint32(this.at, true);
    this.at += 4;
    return v;
  }
  u64() {
    const lo = this.dv.getUint32(this.at, true);
    const hi = this.dv.getUint32(this.at + 4, true);
    this.at += 8;
    return hi * 4294967296 + lo;
  }
  bytes() {
    const n = this.u32();
    const out = this.buf.subarray(this.at, this.at + n);
    this.at += n;
    return out;
  }
  str() {
    const n = this.u32();
    const s = n === 0 ? "" : utf8Decode(this.buf, this.at, n);
    this.at += n;
    return s;
  }
  opt(fn) {
    return this.bool() ? fn() : undefined;
  }
  objId() {
    const w0 = this.u32(), w1 = this.u32(), w2 = this.u32();
    return [w0, w1, w2];
  }
  roomName() {
    return formatRoomName(this.i16(), this.i16());
  }
  pos() {
    const idx = this.u16();
    return [idx % 50, Math.floor(idx / 50)];
  }
  resource() {
    const tag = this.u8();
    if (tag === 255) {
      this.u16();
      return "energy";
    }
    return RESOURCES[tag] ?? "energy";
  }
}

const roomCoordsCache = new Map();
function parseRoomName(name) {
  let c = roomCoordsCache.get(name);
  if (c !== undefined) return c;
  if (name === "sim") {
    c = [-32768, -32768];
    roomCoordsCache.set(name, c);
    return c;
  }
  const m = /^([EW])(\d+)([NS])(\d+)$/.exec(name);
  if (!m) return [-32768, -32768];
  const wx = m[1] === "W" ? -(Number(m[2]) + 1) : Number(m[2]);
  const wy = m[3] === "N" ? -(Number(m[4]) + 1) : Number(m[4]);
  c = [wx, wy];
  roomCoordsCache.set(name, c);
  return c;
}

function formatRoomName(wx, wy) {
  if (wx === -32768 && wy === -32768) return "sim";
  const hx = wx < 0 ? "W" : "E";
  const ax = wx < 0 ? -(wx + 1) : wx;
  const hy = wy < 0 ? "N" : "S";
  const ay = wy < 0 ? -(wy + 1) : wy;
  return `${hx}${ax}${hy}${ay}`;
}

function hex8(u) {
  return (u >>> 0).toString(16).padStart(8, "0");
}

const idWordsCache = new Map();
function parseHexIdRaw(id) {
  if (typeof id !== "string" || id.length === 0 || id.length > 24) return [0, 0, 0];
  const pad = id.length === 24 ? id : id.padStart(24, "0");
  return [
    parseInt(pad.slice(0, 8), 16) >>> 0,
    parseInt(pad.slice(8, 16), 16) >>> 0,
    parseInt(pad.slice(16, 24), 16) >>> 0,
  ];
}
function parseHexId(id) {
  if (typeof id !== "string" || id.length === 0 || id.length > 24) return [0, 0, 0];
  let cached = idWordsCache.get(id);
  if (cached !== undefined) return cached;
  const pad = id.length === 24 ? id : id.padStart(24, "0");
  cached = [
    parseInt(pad.slice(0, 8), 16) >>> 0,
    parseInt(pad.slice(8, 16), 16) >>> 0,
    parseInt(pad.slice(16, 24), 16) >>> 0,
  ];
  if (idWordsCache.size > 16384) idWordsCache.clear();
  idWordsCache.set(id, cached);
  return cached;
}

function isCompactEventLog(s) {
  const i = s.indexOf('"event":');
  if (i < 0) return false;
  let p = i + 8;
  const c0 = s.charCodeAt(p);
  if (c0 < 48 || c0 > 57) return false;
  p++;
  const c1 = s.charCodeAt(p);
  if (c1 >= 48 && c1 <= 57) p++;
  const end = s.charCodeAt(p);
  return end === 44 || end === 125;
}

function createBridge(wasmModuleOrBytes, opts = {}) {
  const wasmModule =
    wasmModuleOrBytes instanceof WebAssembly.Module
      ? wasmModuleOrBytes
      : new WebAssembly.Module(wasmModuleOrBytes);

  const writer = new WireWriter(65536);
  const chanWriter = new WireWriter(16384);

  // Persistent username <-> u64 UserId intern table matching overtick-types constants.
  let myUsername = "";
  const userToId = new Map([["Invader", 2], ["Source Keeper", 3]]);
  const idToUser = new Map([[2, "Invader"], [3, "Source Keeper"]]);
  let nextUserId = 4;
  let usernamesRev = 1;

  function internUser(name) {
    if (!name) return 0;
    if (name === myUsername) return 1;
    let id = userToId.get(name);
    if (id === undefined) {
      id = nextUserId++;
      userToId.set(name, id);
      idToUser.set(id, name);
      usernamesRev++;
    }
    return id;
  }

  function ownerId(obj) {
    if (obj.my === true) return 1;
    if (obj.owner && obj.owner.username) return internUser(obj.owner.username);
    return 0;
  }

  // Immutable per-object caches (like fabot read.js) + zero-alloc tick-scoped O(1) object handle table.
  let fixedStruct = new Map();
  let fixedCreep = new Map();
  let pass = 0;
  const tickByLo = new Map();
  const tickDup = new Map();
  const seenRoomTerrains = new Set();
  const roomGeomCache = new Map();
  const roomStatusCache = new Map();
  const terrainRawBuf = new Uint8Array(2500);
  const terrainPackBuf = new Uint8Array(625);
  const stCounts = new Int32Array(24);
  const roomFixed = [];
  const ctrlCtx = { hasCtrl: false, oid: 0, level: 0, table: null };
  const eventMask = (typeof opts.eventMask === "number" ? opts.eventMask : ALL_EVENTS_MASK) & ALL_EVENTS_MASK;
  let eventCompactRe = null;
  let eventSpacedRe = null;
  if (eventMask > 0 && eventMask !== ALL_EVENTS_MASK) {
    const ids = [];
    for (let k = 1; k <= 12; k++) if (eventMask & (1 << k)) ids.push(k);
    if (ids.length) {
      const alt = ids.join("|");
      eventCompactRe = new RegExp(`"event":(?:${alt})[,}]`);
      eventSpacedRe = new RegExp(`"event"\\s*:\\s*(?:${alt})\\b`);
    }
  }
  const eventRoomFilter = typeof opts.eventRoomFilter === "function" ? opts.eventRoomFilter : null;
  const marketFilter = opts.marketFilter;
  const skipPowerCreeps = opts.skipPowerCreeps === true;
  const skipNukes = opts.skipNukes === true;
  const effectStructureMask = Number.isFinite(opts.effectStructureMask) ? (opts.effectStructureMask | 0) : -1;
  const skipNonStructEffects = opts.skipNonStructureEffects === true;
  const skipDecayTimers = opts.skipDecayTimers === true;
  const skipTerminalNodeActive = opts.skipTerminalNodeActive === true;
  const skipSaying = opts.skipSaying === true;
  const skipForeignTombBodies = opts.skipForeignTombBodies === true;
  const skipRuinStructures = opts.skipRuinStructures === true;
  const prevSegs = new Map();
  let segmentsRev = 1;
  let roomStatusRev = 1;
  let rulesRev = 1;
  let lastCtrlStructs;
  // The wire carries expiry ticks; official APIs report epoch ms, so convert with the observed tick rate.
  let msPerTick = 3000;
  let lastLoopMs = 0;
  let lastLoopTick = -1;

  function epochMsToTick(ms) {
    if (ms == null) return undefined;
    const remaining = ms - Date.now();
    return remaining <= 0 ? Game.time : (Game.time + Math.ceil(remaining / msPerTick)) >>> 0;
  }

  function lookupRoomStatus(rname) {
    try {
      return Game.map.getRoomStatus(rname) || null;
    } catch {
      return null;
    }
  }

  function refreshRoomStatuses() {
    for (const [rname, prev] of roomStatusCache) {
      const info = lookupRoomStatus(rname);
      if ((info && info.status) !== (prev && prev.status) || (info && info.timestamp) !== (prev && prev.timestamp)) roomStatusRev++;
      roomStatusCache.set(rname, info);
    }
  }

  function regTickObj(w0, w1, w2, obj) {
    const prev = tickByLo.get(w2);
    if (prev === undefined) {
      tickByLo.set(w2, obj);
    } else {
      let arr = tickDup.get(w2);
      if (arr === undefined) {
        const pw = parseHexId(prev.id);
        arr = [pw[0], pw[1], prev, w0, w1, obj];
        tickDup.set(w2, arr);
      } else {
        arr.push(w0, w1, obj);
      }
    }
  }

  function resolveObj(words) {
    const [w0, w1, w2] = words;
    const dup = tickDup.get(w2);
    if (dup !== undefined) {
      for (let i = 0; i < dup.length; i += 3) {
        if (dup[i] === w0 && dup[i + 1] === w1) return dup[i + 2];
      }
    } else {
      const obj = tickByLo.get(w2);
      if (obj !== undefined) {
        const ow = parseHexId(obj.id);
        if (ow[0] === w0 && ow[1] === w1) return obj;
      }
    }
    try {
      return Game.getObjectById(hex8(w0) + hex8(w1) + hex8(w2)) ?? undefined;
    } catch {
      return undefined;
    }
  }

  function resolvePowerCreep(words) {
    const live = resolveObj(words);
    if (live) return live;
    const pcs = Game.powerCreeps;
    if (!pcs) return undefined;
    const [w0, w1, w2] = words;
    for (const k of Object.keys(pcs)) {
      const pc = pcs[k];
      if (!pc || !pc.id) continue;
      const ow = parseHexId(pc.id);
      if (ow[0] === w0 && ow[1] === w1 && ow[2] === w2) return pc;
    }
    return undefined;
  }

  // The engine's Store sets its resources before its methods, so its own names end the resources
  // at STORE_END; Object.keys walks its Proxy's slow path, twice as slow. The first Store with a
  // resource checks that order once and falls back to Object.keys, loudly, if an engine breaks it.
  const STORE_END = "getCapacity";
  let storeOrderChecked = false;
  let stopAtMethods = true;
  function storeKeys(st) {
    if (!storeOrderChecked) {
      const keys = Object.keys(st);
      if (keys.length > 0) {
        storeOrderChecked = true;
        const names = Object.getOwnPropertyNames(st);
        const end = names.indexOf(STORE_END);
        if (end >= 0 && keys.some((k) => names.indexOf(k) > end)) {
          stopAtMethods = false;
          console.log("bridge: a Store defines its methods before its resources; walking Object.keys");
        }
      }
    }
    return stopAtMethods ? Object.getOwnPropertyNames(st) : Object.keys(st);
  }

  function writeStore(w, st, energyFastObj, stId, f) {
    if (energyFastObj !== undefined) {
      const cap = f !== undefined && f.fixedEnergyCap >= 0 ? f.fixedEnergyCap : energyFastObj.energyCapacity;
      if (typeof cap === "number") {
        const e = energyFastObj.energy | 0;
        if (e > 0) {
          w.u32(1);
          w.u8(0);
          w.u32(e);
        } else {
          w.u32(0);
        }
        w.u8(1); // PerResource
        w.u32(1);
        w.u8(0);
        w.u32(cap);
        return;
      }
      st = energyFastObj.store;
    }
    if (!st) {
      w.u32(0);
      w.u8(0);
      w.u32(0);
      return;
    }
    const keys = storeKeys(st);
    const countPos = w.at;
    w.u32(0);
    let heldCount = 0;
    let hasNonEnergy = false;
    const extraKey = stId === ST_POWER_SPAWN ? "power" : stId === ST_NUKER ? "G" : null;
    let hasOtherKey = false;
    for (let i = 0; i < keys.length; i++) {
      const k = keys[i];
      if (k === STORE_END) break;
      const v = st[k];
      if (v > 0) {
        w.resource(k);
        w.u32(v);
        heldCount++;
        if (k !== "energy") {
          hasNonEnergy = true;
          if (k !== extraKey) hasOtherKey = true;
        }
      }
    }
    w.dv.setUint32(countPos, heldCount, true);
    if (f !== undefined) {
      if (f.labCaps) {
        w.u8(1); // PerResource
        const pPos = w.at;
        w.u32(0);
        w.u8(0);
        w.u32(globalThis.LAB_ENERGY_CAPACITY);
        let pCount = 1;
        for (let i = 0; hasNonEnergy && i < keys.length; i++) {
          const k = keys[i];
          if (k === STORE_END) break;
          if (k === "energy" || !(st[k] > 0)) continue;
          w.resource(k);
          w.u32(globalThis.LAB_MINERAL_CAPACITY);
          pCount++;
        }
        w.dv.setUint32(pPos, pCount, true);
        return;
      }
      if (f.fixedGenCap > 0) {
        w.u8(0); // General (immutable capacity)
        w.u32(f.fixedGenCap);
        return;
      }
      if (!hasOtherKey && f.fixedEnergyCap > 0 && f.fixedExtraCap > 0) {
        w.u8(1); // PerResource (immutable PowerSpawn/Nuker caps)
        w.u32(2);
        w.u8(0);
        w.u32(f.fixedEnergyCap);
        w.resource(extraKey);
        w.u32(f.fixedExtraCap);
        return;
      }
    }
    const gen = st.getCapacity ? st.getCapacity() : null;
    if (typeof gen === "number" && gen > 0) {
      const eCap = st.getCapacity("energy");
      if (typeof eCap === "number" && eCap > 0 && eCap < gen) {
        w.u8(2); // Hybrid (empty lab)
        w.u32(gen);
        w.u32(1);
        w.u8(0);
        w.u32(eCap);
      } else {
        w.u8(0); // General
        w.u32(gen);
      }
      return;
    }
    if (st.getCapacity) {
      const eCap = st.getCapacity("energy");
      const hasE = typeof eCap === "number" && eCap > 0;
      const extraCap = extraKey ? st.getCapacity(extraKey) : null;
      const hasExtra = typeof extraCap === "number" && extraCap > 0;
      if (!hasNonEnergy && !hasExtra) {
        if (hasE) {
          w.u8(1);
          w.u32(1);
          w.u8(0);
          w.u32(eCap);
        } else {
          w.u8(0);
          w.u32(0);
        }
        return;
      }
      w.u8(1);
      const pPos = w.at;
      w.u32(0);
      let pCount = 0;
      if (hasE) {
        w.u8(0);
        w.u32(eCap);
        pCount++;
      }
      if (hasExtra) {
        w.resource(extraKey);
        w.u32(extraCap);
        pCount++;
      }
      for (let i = 0; i < keys.length; i++) {
        const k = keys[i];
        if (k === STORE_END) break;
        if (k === "energy" || k === extraKey || !(st[k] > 0)) continue;
        const c = st.getCapacity(k);
        if (typeof c === "number" && c > 0) {
          w.resource(k);
          w.u32(c);
          pCount++;
        }
      }
      w.dv.setUint32(pPos, pCount, true);
    } else {
      w.u8(0);
      w.u32(0);
    }
  }

  function packCreep(w, c, now, px, py) {
    const id = c.id;
    let f = id ? fixedCreep.get(id) : undefined;
    if (f === undefined) {
      const words = parseHexId(id);
      const body = Array.isArray(c.body) ? c.body : [];
      const types = new Uint8Array(body.length);
      let carry = 0;
      for (let i = 0; i < body.length; i++) {
        const t = BODY_PART_ID[body[i].type] ?? 5;
        types[i] = t;
        if (t === 2) carry++;
      }
      f = { w0: words[0], w1: words[1], w2: words[2], nameBytes: utf8Bytes(c.name || ""), owner: ownerId(c), hitsMax: c.hitsMax | 0, types, carryCap: carry * 50, pass };
      if (id) fixedCreep.set(id, f);
    } else f.pass = pass;
    if (id) regTickObj(f.w0, f.w1, f.w2, c);
    w.objIdWords(f.w0, f.w1, f.w2);
    w.strBytes(f.nameBytes);
    w.u64(f.owner);
    w.pos(px, py);
    const hits = c.hits | 0;
    w.u32(hits);
    w.u32(f.hitsMax);
    w.u32(c.fatigue | 0);
    const ttl = c.ticksToLive;
    if (typeof ttl === "number") w.optU32(now + ttl);
    else w.u8(0);
    w.bool(c.spawning === true);
    const body = c.body;
    const len = f.types.length;
    w.ensure(4 + len * 4);
    const b = w.buf;
    let a = w.at;
    b[a] = len & 0xff; b[a + 1] = (len >>> 8) & 0xff; b[a + 2] = (len >>> 16) & 0xff; b[a + 3] = (len >>> 24) & 0xff;
    a += 4;
    const types = f.types;
    const full = hits === f.hitsMax;
    let boostedCarry = false;
    for (let i = 0; i < len; i++) {
      const p = body[i];
      const t = types[i];
      b[a++] = t;
      b[a++] = full ? 100 : (p ? p.hits | 0 : 0);
      if (p && p.boost) {
        if (t === 2) boostedCarry = true;
        b[a++] = 1;
        b[a++] = RESOURCE_ID[p.boost] ?? 0;
      } else b[a++] = 0;
    }
    w.at = a;
    if (f.carryCap === 0) {
      w.u32(0);
      w.u8(0);
      w.u32(0);
    } else if (hits === f.hitsMax && !boostedCarry) {
      const st = c.store;
      if (!st) {
        w.u32(0);
        w.u8(0);
        w.u32(f.carryCap);
      } else {
        const keys = storeKeys(st);
        const cPos = w.at;
        w.u32(0);
        let n = 0;
        for (let i = 0; i < keys.length; i++) {
          const k = keys[i];
          if (k === STORE_END) break;
          const v = st[k];
          if (v > 0) {
            w.resource(k);
            w.u32(v);
            n++;
          }
        }
        w.dv.setUint32(cPos, n, true);
        w.u8(0);
        w.u32(f.carryCap);
      }
    } else {
      writeStore(w, c.store, undefined);
    }
    const saying = skipSaying ? undefined : c.saying;
    if (saying !== undefined && saying !== null) {
      w.u8(1);
      w.str(saying);
      w.bool(true);
    } else w.u8(0);
    w.u8(0); // stronghold_id
    w.u8(0); // user_summoned
  }

  function resolveFixedStruct(s) {
    const id = s.id;
    let f = id ? fixedStruct.get(id) : undefined;
    if (f !== undefined) {
      f.pass = pass;
      return f;
    }
    const words = parseHexId(id);
    const stName = s.structureType;
    const stId = STRUCTURE_ID[stName];
    if (stId === undefined) return null;
    const unowned =
      stId === ST_ROAD || stId === ST_WALL || stId === ST_CONTAINER ||
      stId === ST_KEEPER_LAIR || stId === ST_PORTAL || stId === ST_POWER_BANK;
    const skipReg =
      Boolean(id) &&
      (stId === ST_ROAD || stId === ST_WALL || stId === ST_RAMPART) &&
      hex8(words[0]) + hex8(words[1]) + hex8(words[2]) === id;
    let fixedEnergyCap = -1;
    let fixedGenCap = -1;
    let fixedExtraCap = -1;
    let labCaps = false;
    if (stId === ST_SPAWN || stId === ST_TOWER || stId === ST_LINK) {
      const cap = s.energyCapacity;
      if (typeof cap === "number" && cap > 0) fixedEnergyCap = cap;
    } else if (stId === ST_CONTAINER) {
      const st = s.store;
      const gen = st && st.getCapacity ? st.getCapacity() : null;
      if (typeof gen === "number" && gen > 0) fixedGenCap = gen;
    } else if (stId === ST_LAB) {
      // Every engine path keeps a lab at LAB_ENERGY_CAPACITY energy and LAB_MINERAL_CAPACITY of
      // the mineral it holds, with no general capacity.
      const st = s.store;
      labCaps = Boolean(st && st.getCapacity) && st.getCapacity() === null &&
        st.getCapacity("energy") === globalThis.LAB_ENERGY_CAPACITY && globalThis.LAB_MINERAL_CAPACITY > 0;
    } else if (stId === ST_POWER_SPAWN || stId === ST_NUKER) {
      const st = s.store;
      if (st && st.getCapacity) {
        const ec = st.getCapacity("energy");
        const xc = st.getCapacity(stId === ST_POWER_SPAWN ? "power" : "G");
        if (typeof ec === "number" && ec > 0 && typeof xc === "number" && xc > 0) {
          fixedEnergyCap = ec;
          fixedExtraCap = xc;
        }
      }
    }
    const pos = s.pos;
    f = {
      w0: words[0], w1: words[1], w2: words[2],
      stName, stId, x: pos.x, y: pos.y,
      unowned,
      skipReg,
      hitsMax: stId === ST_RAMPART ? -1 : s.hitsMax | 0,
      owner: unowned ? 0 : stId === ST_CONTROLLER ? -1 : ownerId(s),
      energyFast: ENERGY_ONLY_ST.has(stName),
      hasStore: STORED_ST.has(stName),
      fixedEnergyCap,
      fixedGenCap,
      fixedExtraCap,
      labCaps,
      nameBytes: stId === ST_SPAWN ? utf8Bytes(s.name || "") : null,
      pass,
    };
    if (id) fixedStruct.set(id, f);
    return f;
  }

  function packStructure(w, s, f, now, ctx) {
    if (!f.skipReg) regTickObj(f.w0, f.w1, f.w2, s);
    const stId = f.stId;
    if (stId === ST_ROAD) {
      w.ensure(38);
      const b = w.buf;
      const a = w.at;
      const w0 = f.w0, w1 = f.w1, w2 = f.w2;
      b[a] = w0 & 0xff; b[a + 1] = (w0 >>> 8) & 0xff; b[a + 2] = (w0 >>> 16) & 0xff; b[a + 3] = (w0 >>> 24) & 0xff;
      b[a + 4] = w1 & 0xff; b[a + 5] = (w1 >>> 8) & 0xff; b[a + 6] = (w1 >>> 16) & 0xff; b[a + 7] = (w1 >>> 24) & 0xff;
      b[a + 8] = w2 & 0xff; b[a + 9] = (w2 >>> 8) & 0xff; b[a + 10] = (w2 >>> 16) & 0xff; b[a + 11] = (w2 >>> 24) & 0xff;
      const posIdx = f.y * 50 + f.x;
      b[a + 12] = posIdx & 0xff; b[a + 13] = (posIdx >>> 8) & 0xff;
      b[a + 14] = 0; // owner = None
      const hits = s.hits | 0;
      const hMax = f.hitsMax;
      b[a + 15] = hits & 0xff; b[a + 16] = (hits >>> 8) & 0xff; b[a + 17] = (hits >>> 16) & 0xff; b[a + 18] = (hits >>> 24) & 0xff;
      b[a + 19] = hMax & 0xff; b[a + 20] = (hMax >>> 8) & 0xff; b[a + 21] = (hMax >>> 16) & 0xff; b[a + 22] = (hMax >>> 24) & 0xff;
      b[a + 23] = 0; // off = false
      b[a + 24] = 0; b[a + 25] = 0; b[a + 26] = 0; b[a + 27] = 0; // store held_n = 0
      b[a + 28] = 0; // StoreCapacity::General
      b[a + 29] = 0; b[a + 30] = 0; b[a + 31] = 0; b[a + 32] = 0; // cap = 0
      b[a + 33] = ST_ROAD;
      const dec = skipDecayTimers ? 0 : (now + (s.ticksToDecay | 0));
      b[a + 34] = dec & 0xff; b[a + 35] = (dec >>> 8) & 0xff; b[a + 36] = (dec >>> 16) & 0xff; b[a + 37] = (dec >>> 24) & 0xff;
      w.at = a + 38;
      return;
    }
    w.ensure(48);
    const b = w.buf;
    let a = w.at;
    const w0 = f.w0, w1 = f.w1, w2 = f.w2;
    b[a] = w0 & 0xff; b[a + 1] = (w0 >>> 8) & 0xff; b[a + 2] = (w0 >>> 16) & 0xff; b[a + 3] = (w0 >>> 24) & 0xff;
    b[a + 4] = w1 & 0xff; b[a + 5] = (w1 >>> 8) & 0xff; b[a + 6] = (w1 >>> 16) & 0xff; b[a + 7] = (w1 >>> 24) & 0xff;
    b[a + 8] = w2 & 0xff; b[a + 9] = (w2 >>> 8) & 0xff; b[a + 10] = (w2 >>> 16) & 0xff; b[a + 11] = (w2 >>> 24) & 0xff;
    const posIdx = f.y * 50 + f.x;
    b[a + 12] = posIdx & 0xff; b[a + 13] = (posIdx >>> 8) & 0xff;
    a += 14;
    const isCtrl = stId === ST_CONTROLLER;
    const oid = f.owner >= 0 ? f.owner : isCtrl ? ctx.oid : ownerId(s);
    if (oid > 0) {
      b[a++] = 1;
      b[a] = oid & 0xff; b[a + 1] = (oid >>> 8) & 0xff; b[a + 2] = (oid >>> 16) & 0xff; b[a + 3] = (oid >>> 24) & 0xff;
      b[a + 4] = 0; b[a + 5] = 0; b[a + 6] = 0; b[a + 7] = 0;
      a += 8;
    } else b[a++] = 0;
    // The engine's controller has no hits; reading it re-runs an unmemoized getter every tick.
    const hitsRaw = isCtrl ? undefined : s.hits;
    const hits = hitsRaw | 0;
    const hMax = f.hitsMax < 0 ? s.hitsMax | 0 : f.hitsMax;
    b[a] = hits & 0xff; b[a + 1] = (hits >>> 8) & 0xff; b[a + 2] = (hits >>> 16) & 0xff; b[a + 3] = (hits >>> 24) & 0xff;
    b[a + 4] = hMax & 0xff; b[a + 5] = (hMax >>> 8) & 0xff; b[a + 6] = (hMax >>> 16) & 0xff; b[a + 7] = (hMax >>> 24) & 0xff;
    a += 8;
    let isOff = false;
    if (
      oid > 0 && !f.unowned &&
      stId !== ST_CONTROLLER && stId !== ST_INVADER_CORE && stId !== ST_TERMINAL_NODE
    ) {
      if (!ctx.hasCtrl || oid !== ctx.oid || ctx.level < 1) {
        isOff = true;
      } else if (ctx.table) {
        const row = ctx.table[f.stName];
        if (row) {
          const cap = row[ctx.level] | 0;
          if (cap === 0) isOff = true;
          else if (stCounts[stId] > cap) isOff = typeof s.isActive === "function" && !s.isActive();
        }
      } else {
        isOff = typeof s.isActive === "function" && !s.isActive();
      }
    }
    b[a++] = isOff ? 1 : 0;
    if (!f.hasStore && stId !== ST_POWER_BANK) {
      b[a] = 0; b[a + 1] = 0; b[a + 2] = 0; b[a + 3] = 0;
      b[a + 4] = 0;
      b[a + 5] = 0; b[a + 6] = 0; b[a + 7] = 0; b[a + 8] = 0;
      b[a + 9] = stId;
      w.at = a + 10;
    } else {
      w.at = a;
      if (stId === ST_POWER_BANK) {
        const pwr = s.power | 0;
        if (pwr > 0) {
          w.u32(1);
          w.u8(1); // ResourceType::Power
          w.u32(pwr);
        } else w.u32(0);
        w.u8(0);
        w.u32(pwr);
      } else if (f.energyFast) writeStore(w, undefined, s, stId, f);
      else writeStore(w, s.store, undefined, stId, f);
      w.u8(stId);
    }
    packStructureData(w, stId, s, now, f, hitsRaw);
  }

  function packSpawning(w, sp, now) {
    w.str(sp.name);
    w.u32(sp.needTime | 0);
    w.u32(now + (sp.remainingTime | 0));
    const dirs = Array.isArray(sp.directions) ? sp.directions : [];
    w.u8(dirs.length);
    for (let i = 0; i < dirs.length; i++) w.u8(dirs[i]);
  }

  function packStructureData(w, stId, s, now, f, hitsRaw) {
    switch (stId) {
      case ST_SPAWN: {
        w.strBytes(f.nameBytes);
        const sp = s.spawning;
        if (sp) {
          w.u8(1);
          packSpawning(w, sp, now);
        } else w.u8(0);
        break;
      }
      case ST_CONTAINER:
        w.u32(skipDecayTimers ? 0 : now + (s.ticksToDecay | 0));
        break;
      case ST_WALL: {
        const ttd = skipDecayTimers ? null : s.ticksToDecay;
        w.optU32(ttd != null ? now + ttd : undefined);
        w.bool(hitsRaw == null);
        break;
      }
      case ST_RAMPART:
        w.bool(s.isPublic === true);
        w.u32(skipDecayTimers ? 0 : now + (s.ticksToDecay | 0));
        break;
      case ST_KEEPER_LAIR: {
        const tts = s.ticksToSpawn;
        w.optU32(tts != null ? now + tts : undefined);
        break;
      }
      case ST_PORTAL: {
        const dest = s.destination;
        if (dest && dest.roomName) {
          const [wx, wy] = parseRoomName(dest.roomName);
          w.roomCoords(wx, wy);
          w.pos(dest.x | 0, dest.y | 0);
        } else {
          w.roomCoords(0, 0);
          w.pos(25, 25);
        }
        const ttd = s.ticksToDecay;
        w.optU32(ttd != null ? now + ttd : undefined);
        w.u8(0);
        break;
      }
      case ST_CONTROLLER: {
        w.u8(s.level | 0);
        w.u32(s.progress | 0);
        const ttd = s.ticksToDowngrade;
        w.optU32(ttd != null ? now + ttd : undefined);
        const sm = s.safeMode;
        w.optU32(sm ? now + sm : undefined);
        w.u16(s.safeModeAvailable | 0);
        const smc = s.safeModeCooldown;
        w.optU32(smc ? now + smc : undefined);
        const ub = s.upgradeBlocked;
        w.optU32(ub ? now + ub : undefined);
        const res = s.reservation;
        if (res) {
          w.u8(1);
          w.u64(internUser(res.username));
          w.u32(now + (res.ticksToEnd | 0));
        } else w.u8(0);
        const sign = s.sign;
        if (sign) {
          w.u8(1);
          w.u64(internUser(sign.username));
          w.str(sign.text || "");
          w.u32(sign.time | 0);
          w.u64(sign.datetime ? +sign.datetime : 0);
        } else w.u8(0);
        break;
      }
      case ST_LINK:
      case ST_EXTRACTOR:
        w.u16(s.cooldown | 0);
        break;
      case ST_LAB:
      case ST_TERMINAL:
      case ST_NUKER: {
        const cd = s.cooldown;
        w.u32(cd ? now + cd : 0);
        break;
      }
      case ST_FACTORY: {
        w.u8(s.level | 0);
        const cd = s.cooldown;
        w.u32(cd ? now + cd : 0);
        break;
      }
      case ST_INVADER_CORE: {
        w.u8(s.level | 0);
        const ttd = s.ticksToDeploy;
        w.optU32(ttd != null ? now + ttd : undefined);
        w.optStr(s.templateName);
        const dep = s.depositType;
        if (dep) {
          w.u8(1);
          w.resource(dep);
        } else w.u8(0);
        const sp = s.spawning;
        if (sp) {
          w.u8(1);
          packSpawning(w, sp, now);
        } else w.u8(0);
        const sh = s.strongholdId;
        if (sh) {
          w.u8(1);
          const [sw0, sw1, sw2] = parseHexId(sh);
          w.objIdWords(sw0, sw1, sw2);
        } else w.u8(0);
        const net = s.nextExpandTime;
        w.optU32(net != null ? net : undefined);
        break;
      }
      case ST_POWER_BANK:
        w.u32(now + (s.ticksToDecay | 0));
        break;
      case ST_TERMINAL_NODE:
        w.bool(skipTerminalNodeActive ? true : (typeof s.isActive === "function" ? s.isActive() : true));
        break;
      default:
        break;
    }
  }

  function packRoomTerrainBytes(roomName) {
    const raw = Game.map.getRoomTerrain(roomName).getRawBuffer(terrainRawBuf);
    const out = terrainPackBuf;
    for (let i = 0, o = 0; o < 625; i += 4, o++) {
      out[o] = (raw[i] & 3) | ((raw[i + 1] & 3) << 2) | ((raw[i + 2] & 3) << 4) | ((raw[i + 3] & 3) << 6);
    }
    return out;
  }

  function packRoom(w, r, now, myCreepsByRoom) {
    const rname = r.name;
    const [wx, wy] = parseRoomName(rname);
    w.roomCoords(wx, wy);
    const embedTerrain = !seenRoomTerrains.has(rname);
    w.bool(embedTerrain);
    if (embedTerrain) {
      w.raw(packRoomTerrainBytes(rname));
      seenRoomTerrains.add(rname);
    }
    const ctrl = r.controller;
    const isPowerEnabled = Boolean(ctrl && ctrl.isPowerEnabled);
    w.bool(isPowerEnabled);

    const effects = [];
    const pushEffects = (w0, w1, w2, obj) => {
      const effs = obj.effects;
      if (Array.isArray(effs) && effs.length > 0) effects.push(w0, w1, w2, effs);
    };

    // Creeps: group Game.creeps by room + FIND_HOSTILE_CREEPS (avoids scanning own creeps twice).
    const ownEntry = myCreepsByRoom.get(rname);
    const own = ownEntry ? ownEntry.creeps : [];
    const ownXy = ownEntry ? ownEntry.xy : null;
    const hostile = r.find(FIND_HOSTILE_CREEPS) || [];
    w.u32(own.length + hostile.length);
    for (let i = 0; i < own.length; i++) packCreep(w, own[i], now, ownXy[i * 2], ownXy[i * 2 + 1]);
    for (let i = 0; i < hostile.length; i++) {
      const hc = hostile[i];
      const hp = hc.pos;
      packCreep(w, hc, now, hp.x, hp.y);
    }

    // PowerCreeps
    const pcs = skipPowerCreeps ? [] : (r.find(FIND_POWER_CREEPS) || []);
    w.u32(pcs.length);
    for (let i = 0; i < pcs.length; i++) {
      const pc = pcs[i];
      const [w0, w1, w2] = parseHexId(pc.id);
      regTickObj(w0, w1, w2, pc);
      if (!skipNonStructEffects) pushEffects(w0, w1, w2, pc);
      w.objIdWords(w0, w1, w2);
      w.str(pc.name);
      w.u64(ownerId(pc));
      w.u8(0);
      const pp = pc.pos;
      w.pos(pp.x, pp.y);
      w.u8(pc.level | 0);
      w.u32(pc.hits | 0);
      w.u32(pc.hitsMax | 0);
      w.u32(now + (pc.ticksToLive | 0));
      writeStore(w, pc.store, undefined);
      const powers = pc.powers;
      const pkeys = powers ? Object.keys(powers) : [];
      w.u32(pkeys.length);
      for (let j = 0; j < pkeys.length; j++) {
        const pid = Number(pkeys[j]), ps = powers[pid];
        w.u16(pid);
        w.u8(ps.level | 0);
        const cd = ps.cooldown;
        w.u32(cd ? now + cd : 0);
      }
      const pcSay = skipSaying ? undefined : pc.saying;
      if (pcSay !== undefined && pcSay !== null) {
        w.u8(1);
        w.str(pcSay);
        w.bool(true);
      } else w.u8(0);
    }

    // Structures (include r.controller if omitted from FIND_STRUCTURES)
    const structs = r.find(FIND_STRUCTURES) || [];
    ctrlCtx.hasCtrl = Boolean(ctrl);
    ctrlCtx.oid = ctrl ? ownerId(ctrl) : 0;
    ctrlCtx.level = ctrl ? (ctrl.level | 0) : 0;
    ctrlCtx.table =
      ctrlCtx.hasCtrl && ctrlCtx.oid > 0 && ctrlCtx.level > 0 && globalThis.CONTROLLER_STRUCTURES
        ? globalThis.CONTROLLER_STRUCTURES
        : null;
    const needCounts = ctrlCtx.table !== null;
    const needPrepass = needCounts || (Boolean(ctrl) && (effectStructureMask & (1 << ST_ROAD)) !== 0);
    let roomHasCore = false;
    const nStructs = structs.length;
    if (needPrepass) {
      if (needCounts) stCounts.fill(0);
      if (roomFixed.length < nStructs) roomFixed.length = nStructs;
      for (let i = 0; i < nStructs; i++) {
        const f = resolveFixedStruct(structs[i]);
        roomFixed[i] = f;
        if (f !== null) {
          const sid = f.stId;
          if (needCounts) stCounts[sid]++;
          if (sid === ST_INVADER_CORE) roomHasCore = true;
        }
      }
    }
    const stCountPos = w.at;
    w.u32(0);
    let stWritten = 0;
    let sawController = false;
    const unknownObstacles = [];
    for (let i = 0; i < nStructs; i++) {
      const st = structs[i];
      const f = needPrepass ? roomFixed[i] : resolveFixedStruct(st);
      if (f !== null) {
        packStructure(w, st, f, now, ctrlCtx);
        const sid = f.stId;
        if (sid === ST_CONTROLLER) sawController = true;
        stWritten++;
        if (
          !EFFECTLESS_ST[sid] &&
          (effectStructureMask & (1 << sid)) !== 0 &&
          (sid !== ST_ROAD || !ctrl || roomHasCore)
        ) {
          pushEffects(f.w0, f.w1, f.w2, st);
        }
      } else {
        const p = st.pos;
        if (p) unknownObstacles.push(p);
      }
    }
    if (needPrepass) roomFixed.length = 0;
    if (ctrl && !sawController) {
      if (!ctrl.structureType) ctrl.structureType = "controller";
      const cf = resolveFixedStruct(ctrl);
      if (cf !== null) {
        packStructure(w, ctrl, cf, now, ctrlCtx);
        stWritten++;
        if ((effectStructureMask & (1 << ST_CONTROLLER)) !== 0) {
          pushEffects(cf.w0, cf.w1, cf.w2, ctrl);
        }
      }
    }
    w.dv.setUint32(stCountPos, stWritten, true);

    // Sources & Minerals (cache immutable map-geometry IDs + coords per room; self-heal on miss)
    let geom = roomGeomCache.get(rname);
    let srcObjs = null;
    let minObjs = null;
    const hasGetById = typeof Game.getObjectById === "function";
    if (geom !== undefined && hasGetById) {
      srcObjs = new Array(geom.sources.length);
      minObjs = new Array(geom.minerals.length);
      let ok = true;
      for (let i = 0; i < geom.sources.length; i++) {
        const o = Game.getObjectById(geom.sources[i].id);
        if (!o) { ok = false; break; }
        srcObjs[i] = o;
      }
      if (ok) {
        for (let i = 0; i < geom.minerals.length; i++) {
          const o = Game.getObjectById(geom.minerals[i].id);
          if (!o) { ok = false; break; }
          minObjs[i] = o;
        }
      }
      if (!ok) {
        roomGeomCache.delete(rname);
        geom = undefined;
      }
    } else {
      geom = undefined;
    }
    if (geom === undefined) {
      srcObjs = r.find(FIND_SOURCES) || [];
      minObjs = r.find(FIND_MINERALS) || [];
      const gSrc = new Array(srcObjs.length);
      const gMin = new Array(minObjs.length);
      let cacheable = hasGetById;
      for (let i = 0; i < srcObjs.length; i++) {
        const s = srcObjs[i];
        const id = s.id;
        if (!id) cacheable = false;
        const [w0, w1, w2] = parseHexId(id);
        const p = s.pos;
        gSrc[i] = { id, w0, w1, w2, x: p.x, y: p.y };
      }
      for (let i = 0; i < minObjs.length; i++) {
        const m = minObjs[i];
        const id = m.id;
        if (!id) cacheable = false;
        const [w0, w1, w2] = parseHexId(id);
        const p = m.pos;
        gMin[i] = { id, w0, w1, w2, x: p.x, y: p.y, typeId: RESOURCE_ID[m.mineralType] ?? 0 };
      }
      geom = { sources: gSrc, minerals: gMin };
      if (cacheable) roomGeomCache.set(rname, geom);
    }

    // Sources
    const gSrc = geom.sources;
    w.u32(gSrc.length);
    for (let i = 0; i < gSrc.length; i++) {
      const s = srcObjs[i];
      const g = gSrc[i];
      regTickObj(g.w0, g.w1, g.w2, s);
      if (!skipNonStructEffects) pushEffects(g.w0, g.w1, g.w2, s);
      w.objIdWords(g.w0, g.w1, g.w2);
      w.pos(g.x, g.y);
      w.u32(s.energy | 0);
      w.u32(s.energyCapacity | 0);
      const regen = s.ticksToRegeneration;
      w.optU32(regen != null ? now + regen : undefined);
      w.u32(0);
    }

    // Minerals
    const gMin = geom.minerals;
    w.u32(gMin.length);
    for (let i = 0; i < gMin.length; i++) {
      const m = minObjs[i];
      const g = gMin[i];
      regTickObj(g.w0, g.w1, g.w2, m);
      if (!skipNonStructEffects) pushEffects(g.w0, g.w1, g.w2, m);
      w.objIdWords(g.w0, g.w1, g.w2);
      w.pos(g.x, g.y);
      w.u8(g.typeId);
      w.u32(m.mineralAmount | 0);
      w.u8(m.density | 0);
      const regen = m.ticksToRegeneration;
      w.optU32(regen != null ? now + regen : undefined);
    }

    // Deposits (only exist in controllerless highway rooms)
    const deposits = ctrl ? [] : (r.find(FIND_DEPOSITS) || []);
    w.u32(deposits.length);
    for (let i = 0; i < deposits.length; i++) {
      const d = deposits[i];
      const [w0, w1, w2] = parseHexId(d.id);
      regTickObj(w0, w1, w2, d);
      if (!skipNonStructEffects) pushEffects(w0, w1, w2, d);
      w.objIdWords(w0, w1, w2);
      const p = d.pos;
      w.pos(p.x, p.y);
      w.resource(d.depositType);
      w.u32(depositHarvestedFromCooldown(d.lastCooldown | 0));
      const cd = d.cooldown;
      w.u32(cd ? now + cd : 0);
      w.u32(now + (d.ticksToDecay | 0));
    }

    // Dropped resources
    const piles = r.find(FIND_DROPPED_RESOURCES) || [];
    w.u32(piles.length);
    for (let i = 0; i < piles.length; i++) {
      const p = piles[i];
      const [w0, w1, w2] = parseHexId(p.id);
      regTickObj(w0, w1, w2, p);
      w.objIdWords(w0, w1, w2);
      const pos = p.pos;
      w.pos(pos.x, pos.y);
      w.resource(p.resourceType);
      w.u32(p.amount | 0);
    }

    // Tombstones
    const tombs = r.find(FIND_TOMBSTONES) || [];
    w.u32(tombs.length);
    for (let i = 0; i < tombs.length; i++) {
      const t = tombs[i];
      const [w0, w1, w2] = parseHexId(t.id);
      regTickObj(w0, w1, w2, t);
      w.objIdWords(w0, w1, w2);
      const tp = t.pos;
      w.pos(tp.x, tp.y);
      const c = t.creep || {};
      const [cw0, cw1, cw2] = parseHexId(c.id || "");
      w.objIdWords(cw0, cw1, cw2);
      w.str(c.name || "");
      const coid = ownerId(c);
      w.u64(coid);
      const body = (skipForeignTombBodies && coid !== 1) || !Array.isArray(c.body) ? [] : c.body;
      w.u32(body.length);
      for (let j = 0; j < body.length; j++) w.u8(BODY_PART_ID[body[j].type] ?? 5);
      w.optI32(c.ticksToLive);
      w.optStr(skipSaying ? undefined : c.saying);
      if (c.className) {
        w.u8(1);
        w.u8(0);
      } else w.u8(0);
      w.u32(t.deathTime | 0);
      w.u32(now + (t.ticksToDecay | 0));
      writeStore(w, t.store, undefined);
    }

    // Ruins
    const ruins = r.find(FIND_RUINS) || [];
    w.u32(ruins.length);
    for (let i = 0; i < ruins.length; i++) {
      const rn = ruins[i];
      const [w0, w1, w2] = parseHexId(rn.id);
      regTickObj(w0, w1, w2, rn);
      if (!skipNonStructEffects) pushEffects(w0, w1, w2, rn);
      w.objIdWords(w0, w1, w2);
      const rp = rn.pos;
      w.pos(rp.x, rp.y);
      const st = (!skipRuinStructures && rn.structure) || {};
      const [sw0, sw1, sw2] = parseHexId(st.id || "");
      w.objIdWords(sw0, sw1, sw2);
      w.u8(STRUCTURE_ID[st.structureType] ?? 0);
      const soid = ownerId(st);
      if (soid > 0) {
        w.u8(1);
        w.u64(soid);
      } else w.u8(0);
      w.u32(st.hitsMax | 0);
      w.u32(rn.destroyTime | 0);
      w.u32(now + (rn.ticksToDecay | 0));
      writeStore(w, rn.store, undefined);
    }

    // Construction sites
    const sites = r.find(FIND_CONSTRUCTION_SITES) || [];
    w.u32(sites.length);
    for (let i = 0; i < sites.length; i++) {
      const s = sites[i];
      const [w0, w1, w2] = parseHexId(s.id);
      regTickObj(w0, w1, w2, s);
      w.objIdWords(w0, w1, w2);
      const sp = s.pos;
      w.pos(sp.x, sp.y);
      w.u64(ownerId(s));
      w.u8(STRUCTURE_ID[s.structureType] ?? 0);
      w.u32(s.progress | 0);
      w.u32(s.progressTotal | 0);
      w.optStr(s.name);
    }

    // Nukes
    const nukes = skipNukes ? [] : (r.find(FIND_NUKES) || []);
    w.u32(nukes.length);
    for (let i = 0; i < nukes.length; i++) {
      const n = nukes[i];
      const [w0, w1, w2] = parseHexId(n.id);
      w.objIdWords(w0, w1, w2);
      const np = n.pos;
      w.pos(np.x, np.y);
      const [lwx, lwy] = parseRoomName(n.launchRoomName);
      w.roomCoords(lwx, lwy);
      w.u32(now + (n.timeToLand | 0));
    }

    // Effects (flat 4-stride: [w0, w1, w2, list])
    w.u32(effects.length >>> 2);
    for (let i = 0; i < effects.length; i += 4) {
      w.objIdWords(effects[i], effects[i + 1], effects[i + 2]);
      const list = effects[i + 3];
      w.u32(list.length);
      for (let j = 0; j < list.length; j++) {
        const e = list[j];
        w.u16(e.effect | 0);
        w.u8(e.level | 0);
        w.u32(now + (e.ticksRemaining | 0));
      }
    }

    // Events (skip JSON.parse when raw log has no events matching eventMask)
    let events = [];
    if (eventMask !== 0 && r.getEventLog && (!eventRoomFilter || eventRoomFilter(r, own, ctrl, myUsername))) {
      const rawLog = r.getEventLog(true);
      if (typeof rawLog === "string") {
        if (
          rawLog.length > 2 &&
          (!eventCompactRe ||
            eventCompactRe.test(rawLog) ||
            (!isCompactEventLog(rawLog) && eventSpacedRe.test(rawLog)))
        ) {
          try {
            events = JSON.parse(rawLog);
          } catch {}
        }
      } else if (Array.isArray(rawLog)) events = rawLog;
    }
    const evCountPos = w.at;
    w.u32(0);
    let evWritten = 0;
    for (let i = 0; i < events.length; i++) {
      const e = events[i];
      if ((eventMask & (1 << (e.event | 0))) !== 0 && packEvent(w, e)) evWritten++;
    }
    w.dv.setUint32(evCountPos, evWritten, true);

    w.u32(unknownObstacles.length);
    for (let i = 0; i < unknownObstacles.length; i++) {
      const o = unknownObstacles[i];
      w.pos(o.x, o.y);
    }
  }

  function packEvent(w, e) {
    const kind = e.event | 0;
    const d = e.data || {};
    if (kind < 1 || kind > 12) return false;
    const [w0, w1, w2] = parseHexId(e.objectId || "");
    w.objIdWords(w0, w1, w2);
    w.u8(kind);
    if (kind === 1) {
      const [tw0, tw1, tw2] = parseHexId(d.targetId || "");
      w.objIdWords(tw0, tw1, tw2);
      w.u32(d.damage | 0);
      w.u8(d.attackType || 1);
    } else if (kind === 2) {
      // A power creep or unknown seasonal type is no structure: index 0 would read as a spawn.
      const st = STRUCTURE_ID[d.type];
      if (st === undefined) w.u8(0);
      else {
        w.u8(1);
        w.u8(st);
      }
    } else if (kind === 3) {
      // AttackController: no payload
    } else if (kind === 4) {
      const [tw0, tw1, tw2] = parseHexId(d.targetId || "");
      w.objIdWords(tw0, tw1, tw2);
      w.u32(d.amount | 0);
      w.u8(STRUCTURE_ID[d.structureType] ?? 0);
      w.pos(d.x | 0, d.y | 0);
      w.bool(Boolean(d.incomplete));
    } else if (kind === 5) {
      const [tw0, tw1, tw2] = parseHexId(d.targetId || "");
      w.objIdWords(tw0, tw1, tw2);
      w.u32(d.amount | 0);
    } else if (kind === 6) {
      const [tw0, tw1, tw2] = parseHexId(d.targetId || "");
      w.objIdWords(tw0, tw1, tw2);
      w.u32(d.amount | 0);
      w.u8(d.healType || 1);
    } else if (kind === 7) {
      const [tw0, tw1, tw2] = parseHexId(d.targetId || "");
      w.objIdWords(tw0, tw1, tw2);
      w.u32(d.amount | 0);
      w.u32(d.energySpent | 0);
    } else if (kind === 8) w.u32(d.amount | 0);
    else if (kind === 9) {
      w.u32(d.amount | 0);
      w.u32(d.energySpent | 0);
    } else if (kind === 10) {
      const [wx, wy] = parseRoomName(d.room || "W0N0");
      w.roomCoords(wx, wy);
      w.pos(d.x | 0, d.y | 0);
    } else if (kind === 11) {
      w.u16(d.power || 1);
      if (d.targetId) {
        w.u8(1);
        const [tw0, tw1, tw2] = parseHexId(d.targetId);
        w.objIdWords(tw0, tw1, tw2);
      } else w.u8(0);
    } else if (kind === 12) {
      const [tw0, tw1, tw2] = parseHexId(d.targetId || "");
      w.objIdWords(tw0, tw1, tw2);
      w.resource(d.resourceType);
      w.u32(d.amount | 0);
    }
    return true;
  }

  function encodeChannel(chId) {
    chanWriter.reset();
    if (chId === 1) {
      // RawMemory: raw UTF-8 bytes
      const raw = RawMemory.get() || "";
      chanWriter.ensure(raw.length * 3);
      chanWriter.at = utf8EncodeInto(raw, chanWriter.buf, 0);
    } else if (chId === 2) {
      const ownOrders = (Game.market && Game.market.orders) || {};
      const ownIds = Object.keys(ownOrders);
      let orders = [];
      if (Game.market && Game.market.getAllOrders) {
        try {
          orders = Game.market.getAllOrders(marketFilter) || [];
        } catch {
          orders =
            typeof marketFilter === "function"
              ? (Game.market.getAllOrders() || []).filter(marketFilter)
              : Game.market.getAllOrders({ type: "buy" }) || [];
        }
      }
      if (ownIds.length > 0) {
        const seen = new Set();
        const merged = [];
        for (let i = 0; i < orders.length; i++) {
          const o = orders[i];
          seen.add(o.id);
          merged.push(o);
        }
        for (let i = 0; i < ownIds.length; i++) {
          const id = ownIds[i];
          if (!seen.has(id)) merged.push(ownOrders[id]);
        }
        orders = merged;
      }
      chanWriter.u32(orders.length);
      for (let i = 0; i < orders.length; i++) {
        const o = orders[i];
        const [w0, w1, w2] = parseHexIdRaw(o.id);
        chanWriter.objIdWords(w0, w1, w2);
        if (ownOrders[o.id]) {
          chanWriter.u8(1);
          chanWriter.u64(1);
        } else chanWriter.u8(0);
        chanWriter.u8(o.type === "sell" ? 1 : 0);
        chanWriter.resource(o.resourceType);
        if (o.roomName) {
          chanWriter.u8(1);
          const [wx, wy] = parseRoomName(o.roomName);
          chanWriter.roomCoords(wx, wy);
        } else chanWriter.u8(0);
        chanWriter.u64(Math.round((o.price || 0) * 1000));
        chanWriter.u32(o.totalAmount | 0);
        chanWriter.u32(o.remainingAmount | 0);
        chanWriter.u32(o.amount | 0);
        chanWriter.bool(o.active !== false);
        chanWriter.u32(o.created | 0);
      }
    } else if (chId === 3) {
      let hist = [];
      if (Game.market && typeof Game.market.getHistory === "function") {
        try {
          hist = Game.market.getHistory() || [];
        } catch {}
      }
      chanWriter.u32(hist.length);
      for (let i = 0; i < hist.length; i++) {
        const h = hist[i];
        chanWriter.resource(h.resourceType);
        chanWriter.str(h.date || "");
        chanWriter.u32(h.transactions | 0);
        chanWriter.u64(h.volume || 0);
        chanWriter.u64(Math.round((h.avgPrice || 0) * 1000));
        chanWriter.u64(Math.round((h.stddevPrice || 0) * 1000));
        chanWriter.u128Zero();
        chanWriter.u128Zero();
      }
    } else if (chId === 4) {
      const inc = (Game.market && Array.isArray(Game.market.incomingTransactions) ? Game.market.incomingTransactions : []);
      const out = (Game.market && Array.isArray(Game.market.outgoingTransactions) ? Game.market.outgoingTransactions : []);
      const seen = new Set();
      const txs = [];
      for (const list of [inc, out]) {
        for (let i = 0; i < list.length; i++) {
          const t = list[i];
          const tid = t.transactionId || `${t.time}_${i}`;
          if (!seen.has(tid)) {
            seen.add(tid);
            txs.push(t);
          }
        }
      }
      chanWriter.u32(txs.length);
      for (let i = 0; i < txs.length; i++) {
        const t = txs[i];
        chanWriter.u32(t.time | 0);
        if (t.sender && t.sender.username) {
          chanWriter.u8(1);
          chanWriter.u64(internUser(t.sender.username));
        } else chanWriter.u8(0);
        if (t.recipient && t.recipient.username) {
          chanWriter.u8(1);
          chanWriter.u64(internUser(t.recipient.username));
        } else chanWriter.u8(0);
        chanWriter.resource(t.resourceType);
        chanWriter.u32(t.amount | 0);
        if (t.from) {
          chanWriter.u8(1);
          const [wx, wy] = parseRoomName(t.from);
          chanWriter.roomCoords(wx, wy);
        } else chanWriter.u8(0);
        if (t.to) {
          chanWriter.u8(1);
          const [wx, wy] = parseRoomName(t.to);
          chanWriter.roomCoords(wx, wy);
        } else chanWriter.u8(0);
        if (t.order && t.order.id) {
          chanWriter.u8(1);
          const [ow0, ow1, ow2] = parseHexIdRaw(t.order.id);
          chanWriter.objIdWords(ow0, ow1, ow2);
          chanWriter.u8(1);
          chanWriter.u8(t.order.type === "sell" ? 1 : 0);
          chanWriter.u8(1);
          chanWriter.u64(Math.round((t.order.price || 0) * 1000));
        } else {
          chanWriter.u8(0);
          chanWriter.u8(0);
          chanWriter.u8(0);
        }
        chanWriter.optStr(t.description);
        const [tw0, tw1, tw2] = parseHexIdRaw(t.transactionId || "");
        chanWriter.objIdWords(tw0, tw1, tw2);
      }
    } else if (chId === 5) {
      const flags = Object.values(Game.flags || {});
      chanWriter.u32(flags.length);
      for (let i = 0; i < flags.length; i++) {
        const fl = flags[i];
        chanWriter.str(fl.name);
        chanWriter.u64(1);
        const [wx, wy] = parseRoomName(fl.pos.roomName);
        chanWriter.roomCoords(wx, wy);
        chanWriter.pos(fl.pos.x, fl.pos.y);
        chanWriter.u8(fl.color || 1);
        chanWriter.u8(fl.secondaryColor || 1);
      }
    } else if (chId === 6) {
      const pcs = Object.values(Game.powerCreeps || {});
      const now = Game.time | 0;
      chanWriter.u32(pcs.length);
      for (let i = 0; i < pcs.length; i++) {
        const pc = pcs[i];
        const [w0, w1, w2] = parseHexId(pc.id || "");
        chanWriter.objIdWords(w0, w1, w2);
        chanWriter.str(pc.name || "");
        chanWriter.u64(1);
        chanWriter.u8(0);
        chanWriter.u8(pc.level | 0);
        chanWriter.u32(pc.hitsMax | 0);
        chanWriter.u32(pc.store && pc.store.getCapacity ? pc.store.getCapacity() | 0 : (pc.level + 1) * 100);
        const pkeys = pc.powers ? Object.keys(pc.powers) : [];
        chanWriter.u32(pkeys.length);
        for (let j = 0; j < pkeys.length; j++) {
          const pid = Number(pkeys[j]), ps = pc.powers[pid];
          chanWriter.u16(pid);
          chanWriter.u8(ps.level | 0);
          chanWriter.u32(ps.cooldown ? now + ps.cooldown : 0);
        }
        chanWriter.optU32(epochMsToTick(pc.spawnCooldownTime));
        chanWriter.optU32(epochMsToTick(pc.deleteTime));
        if (pc.room && pc.room.name) {
          chanWriter.u8(1);
          const [wx, wy] = parseRoomName(pc.room.name);
          chanWriter.roomCoords(wx, wy);
        } else chanWriter.u8(0);
      }
    } else if (chId === 7) {
      const valid = [];
      for (const [rname, info] of roomStatusCache.entries()) {
        if (info && info.status) valid.push([rname, info]);
      }
      chanWriter.u32(valid.length);
      for (let i = 0; i < valid.length; i++) {
        const [rname, info] = valid[i];
        const [wx, wy] = parseRoomName(rname);
        chanWriter.roomCoords(wx, wy);
        const st = info.status === "closed" ? 1 : info.status === "novice" ? 2 : info.status === "respawn" ? 3 : 0;
        chanWriter.u8(st);
        chanWriter.optU32(info.timestamp ? epochMsToTick(info.timestamp) : undefined);
      }
    } else if (chId === 8) {
      chanWriter.u32(idToUser.size + (myUsername ? 1 : 0));
      if (myUsername) {
        chanWriter.u64(1);
        chanWriter.str(myUsername);
      }
      for (const [id, name] of idToUser.entries()) {
        chanWriter.u64(id);
        chanWriter.str(name);
      }
    } else if (chId === 9) {
      const sites = Object.values(Game.constructionSites || {});
      chanWriter.u32(sites.length);
      for (let i = 0; i < sites.length; i++) {
        const s = sites[i];
        const [wx, wy] = parseRoomName(s.pos.roomName);
        chanWriter.roomCoords(wx, wy);
        const [w0, w1, w2] = parseHexId(s.id);
        chanWriter.objIdWords(w0, w1, w2);
        chanWriter.pos(s.pos.x, s.pos.y);
        chanWriter.u64(1);
        chanWriter.u8(STRUCTURE_ID[s.structureType] ?? 0);
        chanWriter.u32(s.progress | 0);
        chanWriter.u32(s.progressTotal | 0);
        chanWriter.optStr(s.name);
      }
    } else if (chId === 10) {
      chanWriter.u8(0); // terminal_network: official uses Game.map.hasTerminalConnection
    } else if (chId === 11) {
      const worldSize = Game.map && Game.map.getWorldSize ? Game.map.getWorldSize() : 0;
      chanWriter.u32(worldSize | 0);
      chanWriter.bool(false);
      const cs = globalThis.CONTROLLER_STRUCTURES;
      const entries = [];
      if (cs && typeof cs === "object") {
        for (const k of Object.keys(cs)) {
          const stId = STRUCTURE_ID[k];
          if (stId === undefined) continue;
          const row = cs[k];
          if (!row) continue;
          const caps = [0, 0, 0, 0, 0, 0, 0, 0, 0];
          for (let l = 0; l < 9; l++) caps[l] = row[l] | 0;
          entries.push([stId, caps]);
        }
      }
      chanWriter.u32(entries.length);
      for (let i = 0; i < entries.length; i++) {
        chanWriter.u8(entries[i][0]);
        for (let l = 0; l < 9; l++) chanWriter.u16(entries[i][1][l]);
      }
    } else if (chId === 12) {
      chanWriter.u32(prevSegs.size);
      for (const [id, val] of prevSegs) {
        chanWriter.u8(id);
        chanWriter.str(String(val));
      }
    } else {
      chanWriter.u32(0);
    }
    return chanWriter.buf.subarray(0, chanWriter.at);
  }

  function execRoomIntent(rd) {
    const rname = rd.roomName();
    const tag = rd.u8();
    if (tag === 0) {
      // Creep
      const actor = resolveObj(rd.objId());
      const act = rd.u8();
      let res = -5;
      if (act === 0) {
        const dir = rd.u8();
        res = actor ? actor.move(dir) : -5;
      } else if (act === 1) {
        const t = resolveObj(rd.objId());
        res = actor && t ? actor.move(t) : -5;
      } else if (act === 2) {
        const t = resolveObj(rd.objId());
        res = actor && t ? actor.pull(t) : -5;
      } else if (act === 3) {
        const t = resolveObj(rd.objId());
        res = actor && t ? actor.harvest(t) : -5;
      } else if (act === 4) {
        const t = resolveObj(rd.objId());
        res = actor && t ? actor.attack(t) : -5;
      } else if (act === 5) {
        const t = resolveObj(rd.objId());
        res = actor && t ? actor.rangedAttack(t) : -5;
      } else if (act === 6) {
        res = actor ? actor.rangedMassAttack() : -5;
      } else if (act === 7) {
        const t = resolveObj(rd.objId());
        res = actor && t ? actor.heal(t) : -5;
      } else if (act === 8) {
        const t = resolveObj(rd.objId());
        res = actor && t ? actor.rangedHeal(t) : -5;
      } else if (act === 9) {
        const t = resolveObj(rd.objId());
        res = actor && t ? actor.build(t) : -5;
      } else if (act === 10) {
        const t = resolveObj(rd.objId());
        res = actor && t ? actor.repair(t) : -5;
      } else if (act === 11) {
        const t = resolveObj(rd.objId());
        res = actor && t ? actor.dismantle(t) : -5;
      } else if (act === 12) {
        const t = resolveObj(rd.objId());
        res = actor && t ? actor.upgradeController(t) : -5;
      } else if (act === 13) {
        const t = resolveObj(rd.objId());
        res = actor && t ? actor.claimController(t) : -5;
      } else if (act === 14) {
        const t = resolveObj(rd.objId());
        res = actor && t ? actor.reserveController(t) : -5;
      } else if (act === 15) {
        const t = resolveObj(rd.objId());
        res = actor && t ? actor.attackController(t) : -5;
      } else if (act === 16) {
        const t = resolveObj(rd.objId());
        res = actor && t ? actor.generateSafeMode(t) : -5;
      } else if (act === 17) {
        const t = resolveObj(rd.objId()), text = rd.str();
        res = actor && t ? actor.signController(t, text) : -5;
      } else if (act === 18) {
        const r = rd.resource(), amt = rd.opt(() => rd.u32());
        res = actor ? (amt !== undefined ? actor.drop(r, amt) : actor.drop(r)) : -5;
      } else if (act === 19) {
        const t = resolveObj(rd.objId());
        res = actor && t ? actor.pickup(t) : -5;
      } else if (act === 20) {
        const t = resolveObj(rd.objId()), r = rd.resource(), amt = rd.opt(() => rd.u32());
        res = actor && t ? (amt !== undefined ? actor.transfer(t, r, amt) : actor.transfer(t, r)) : -5;
      } else if (act === 21) {
        const t = resolveObj(rd.objId()), r = rd.resource(), amt = rd.opt(() => rd.u32());
        res = actor && t ? (amt !== undefined ? actor.withdraw(t, r, amt) : actor.withdraw(t, r)) : -5;
      } else if (act === 22) {
        const msg = rd.str(), pub = rd.bool();
        res = actor ? actor.say(msg, pub) : -5;
      } else if (act === 23) {
        res = actor ? actor.suicide() : -5;
      }
      return res | 0;
    }
    if (tag === 1) {
      const actor = resolveObj(rd.objId());
      const act = rd.u8();
      if (act === 0) {
        const name = rd.str();
        const blen = rd.u32();
        const body = new Array(blen);
        for (let i = 0; i < blen; i++) body[i] = BODY_PARTS[rd.u8()];
        const dirs = rd.opt(() => {
          const n = rd.u8();
          const arr = new Array(n);
          for (let i = 0; i < n; i++) arr[i] = rd.u8();
          return arr;
        });
        const es = rd.opt(() => {
          const n = rd.u32();
          const arr = new Array(n);
          for (let i = 0; i < n; i++) arr[i] = resolveObj(rd.objId());
          return arr;
        });
        const opts = {};
        if (dirs !== undefined) opts.directions = dirs;
        if (es !== undefined) opts.energyStructures = es;
        return actor ? actor.spawnCreep(body, name, opts) | 0 : -5;
      }
      if (act === 1) {
        const t = resolveObj(rd.objId());
        return actor && t ? actor.renewCreep(t) | 0 : -5;
      }
      if (act === 2) {
        const t = resolveObj(rd.objId());
        return actor && t ? actor.recycleCreep(t) | 0 : -5;
      }
      if (act === 3) return actor && actor.spawning ? actor.spawning.cancel() | 0 : -5;
      if (act === 4) {
        const n = rd.u8(), arr = new Array(n);
        for (let i = 0; i < n; i++) arr[i] = rd.u8();
        return actor && actor.spawning ? actor.spawning.setDirections(arr) | 0 : -5;
      }
      return -10;
    }
    if (tag === 2) {
      const actor = resolveObj(rd.objId()), act = rd.u8(), t = resolveObj(rd.objId());
      if (!actor || !t) return -5;
      return (act === 0 ? actor.attack(t) : act === 1 ? actor.heal(t) : actor.repair(t)) | 0;
    }
    if (tag === 3) {
      const actor = resolveObj(rd.objId()), act = rd.u8();
      if (act === 0 || act === 1) {
        const l1 = resolveObj(rd.objId()), l2 = resolveObj(rd.objId());
        if (!actor || !l1 || !l2) return -5;
        return (act === 0 ? actor.runReaction(l1, l2) : actor.reverseReaction(l1, l2)) | 0;
      }
      if (act === 2) {
        const t = resolveObj(rd.objId()), cnt = rd.opt(() => rd.i8());
        if (!actor || !t) return -5;
        return (cnt !== undefined ? actor.boostCreep(t, cnt) : actor.boostCreep(t)) | 0;
      }
      const t = resolveObj(rd.objId());
      return actor && t ? actor.unboostCreep(t) | 0 : -5;
    }
    if (tag === 4) {
      const actor = resolveObj(rd.objId()), act = rd.u8();
      if (!actor) return -5;
      return (act === 0 ? actor.unclaim() : actor.activateSafeMode()) | 0;
    }
    if (tag === 5) {
      const actor = resolveObj(rd.objId()), t = resolveObj(rd.objId()), amt = rd.opt(() => rd.u32());
      if (!actor || !t) return -5;
      return (amt !== undefined ? actor.transferEnergy(t, amt) : actor.transferEnergy(t)) | 0;
    }
    if (tag === 6) {
      const actor = resolveObj(rd.objId()), r = rd.resource(), amt = rd.u32(), dst = rd.roomName(), desc = rd.opt(() => rd.str());
      if (!actor) return -5;
      return (desc !== undefined ? actor.send(r, amt, dst, desc) : actor.send(r, amt, dst)) | 0;
    }
    if (tag === 7) {
      const actor = resolveObj(rd.objId()), dst = rd.roomName();
      return actor ? actor.observeRoom(dst) | 0 : -5;
    }
    if (tag === 8) {
      const actor = resolveObj(rd.objId());
      return actor ? actor.processPower() | 0 : -5;
    }
    if (tag === 9) {
      const actor = resolveObj(rd.objId()), dst = rd.roomName(), [x, y] = rd.pos();
      return actor ? actor.launchNuke(new RoomPosition(x, y, dst)) | 0 : -5;
    }
    if (tag === 10) {
      const actor = resolveObj(rd.objId()), r = rd.resource();
      return actor ? actor.produce(r) | 0 : -5;
    }
    if (tag === 11) {
      const actor = resolveObj(rd.objId()), pub = rd.bool();
      return actor ? actor.setPublic(pub) | 0 : -5;
    }
    if (tag === 12) {
      const actor = resolveObj(rd.objId()), act = rd.u8();
      if (act === 0) { const dir = rd.u8(); return actor ? actor.move(dir) | 0 : -5; }
      if (act === 1) { const t = resolveObj(rd.objId()); return actor && t ? actor.move(t) | 0 : -5; }
      if (act === 2) { const p = rd.u16(), t = rd.opt(() => resolveObj(rd.objId())); return actor ? (t ? actor.usePower(p, t) : actor.usePower(p)) | 0 : -5; }
      if (act === 3) { const t = resolveObj(rd.objId()); return actor && t ? actor.enableRoom(t) | 0 : -5; }
      if (act === 4) { const t = resolveObj(rd.objId()); return actor && t ? actor.renew(t) | 0 : -5; }
      if (act === 5) { const t = resolveObj(rd.objId()), r = rd.resource(), a = rd.opt(() => rd.u32()); return actor && t ? actor.transfer(t, r, a) | 0 : -5; }
      if (act === 6) { const t = resolveObj(rd.objId()), r = rd.resource(), a = rd.opt(() => rd.u32()); return actor && t ? actor.withdraw(t, r, a) | 0 : -5; }
      if (act === 7) { const t = resolveObj(rd.objId()); return actor && t ? actor.pickup(t) | 0 : -5; }
      if (act === 8) { const r = rd.resource(), a = rd.opt(() => rd.u32()); return actor ? actor.drop(r, a) | 0 : -5; }
      const msg = rd.str(), pub = rd.bool();
      return actor ? actor.say(msg, pub) | 0 : -5;
    }
    if (tag === 13) {
      const act = rd.u8();
      if (act === 0) {
        const [x, y] = rd.pos(), st = STRUCTURES[rd.u8()], name = rd.opt(() => rd.str());
        const room = Game.rooms[rname];
        if (!room) return -5;
        return (name !== undefined ? room.createConstructionSite(x, y, st, name) : room.createConstructionSite(x, y, st)) | 0;
      }
      const obj = resolveObj(rd.objId());
      if (!obj) return -5;
      return (act === 1 ? obj.remove() : obj.destroy()) | 0;
    }
    return -10;
  }

  function execGlobalIntent(rd) {
    const tag = rd.u8();
    if (tag === 0) {
      const act = rd.u8();
      if (act === 0) {
        const type = rd.u8() === 1 ? "sell" : "buy", r = rd.resource(), price = rd.u64() / 1000, totalAmount = rd.u32(), roomName = rd.opt(() => rd.roomName());
        return Game.market.createOrder({ type, resourceType: r, price, totalAmount, roomName }) | 0;
      }
      if (act === 1) { const [w0, w1, w2] = rd.objId(); return Game.market.cancelOrder(hex8(w0) + hex8(w1) + hex8(w2)) | 0; }
      if (act === 2) { const [w0, w1, w2] = rd.objId(), p = rd.u64() / 1000; return Game.market.changeOrderPrice(hex8(w0) + hex8(w1) + hex8(w2), p) | 0; }
      if (act === 3) { const [w0, w1, w2] = rd.objId(), a = rd.u32(); return Game.market.extendOrder(hex8(w0) + hex8(w1) + hex8(w2), a) | 0; }
      const [w0, w1, w2] = rd.objId(), amt = rd.u32(), roomName = rd.opt(() => rd.roomName());
      return Game.market.deal(hex8(w0) + hex8(w1) + hex8(w2), amt, roomName) | 0;
    }
    if (tag === 1) {
      const act = rd.u8();
      if (act === 0) { const name = rd.str(); rd.u8(); return PowerCreep.create(name, POWER_CLASS.OPERATOR) | 0; }
      if (act === 1) { const pc = resolvePowerCreep(rd.objId()), p = rd.u16(); return pc ? pc.upgrade(p) | 0 : -5; }
      if (act === 2) { const name = rd.str(), ps = resolveObj(rd.objId()); rd.roomName(); const pc = Game.powerCreeps && Game.powerCreeps[name]; return pc && ps ? pc.spawn(ps) | 0 : -5; }
      if (act === 6) { const pc = resolvePowerCreep(rd.objId()), name = rd.str(); return pc ? pc.rename(name) | 0 : -5; }
      const pc = resolvePowerCreep(rd.objId());
      if (!pc) return -5;
      return (act === 3 ? pc.suicide() : act === 4 ? pc.delete() : pc.delete(true)) | 0;
    }
    if (tag === 2) {
      const act = rd.u8();
      if (act === 0) {
        const rn = rd.roomName(), [x, y] = rd.pos(), name = rd.opt(() => rd.str()), c1 = rd.u8(), c2 = rd.u8();
        const r = Game.rooms[rn];
        if (!r) return -5;
        const res = r.createFlag(x, y, name, c1, c2);
        return typeof res === "string" ? 0 : res | 0;
      }
      const name = rd.str(), fl = Game.flags[name];
      if (act === 1) return fl ? fl.remove() | 0 : -5;
      if (act === 2) { const rn = rd.roomName(), [x, y] = rd.pos(); return fl ? fl.setPosition(new RoomPosition(x, y, rn)) | 0 : -5; }
      const c1 = rd.u8(), c2 = rd.u8();
      return fl ? fl.setColor(c1, c2) | 0 : -5;
    }
    return -10;
  }

  let wasm = null;
  let running = false;

  const imports = {
    overtick: {
      get_terrain(wx, wy, outPtr) {
        try {
          const bytes = packRoomTerrainBytes(formatRoomName(wx, wy));
          new Uint8Array(wasm.memory.buffer, outPtr, 625).set(bytes);
          return 1;
        } catch {
          return 0;
        }
      },
      fetch_channel(chId, outPtr, outCap) {
        const bytes = encodeChannel(chId);
        if (bytes.length > outCap) return -bytes.length;
        new Uint8Array(wasm.memory.buffer, outPtr, bytes.length).set(bytes);
        return bytes.length;
      },
      flush_batch(inPtr, inLen, outPtr, outCap) {
        const mem = new Uint8Array(wasm.memory.buffer);
        const rd = new WireReader(mem, inPtr, inLen);
        const refusals = [];
        let idx = 0;

        const nIntents = rd.u32();
        const nGlobals = rd.u32();
        if (4 + (nIntents + nGlobals) * 5 > outCap) return FLUSH_ERR_REFUSAL_CAP;
        for (let i = 0; i < nIntents; i++) {
          let code = -10;
          try {
            code = execRoomIntent(rd);
          } catch {}
          if (code !== 0) refusals.push(idx, code);
          idx++;
        }
        for (let i = 0; i < nGlobals; i++) {
          let code = -10;
          try {
            code = execGlobalIntent(rd);
          } catch {}
          if (code !== 0) refusals.push(idx, code);
          idx++;
        }
        const rawMem = rd.opt(() => rd.bytes());
        if (rawMem !== undefined) RawMemory.set(utf8Decode(rawMem, 0, rawMem.length));

        const nSegs = rd.u32();
        for (let i = 0; i < nSegs; i++) {
          const id = rd.u8(), data = rd.str();
          RawMemory.segments[id] = data;
        }
        const activeSegs = rd.opt(() => Array.from(rd.bytes()));
        if (activeSegs !== undefined) RawMemory.setActiveSegments(activeSegs);
        const pubSegs = rd.opt(() => Array.from(rd.bytes()));
        if (pubSegs !== undefined && RawMemory.setPublicSegments) RawMemory.setPublicSegments(pubSegs);
        if (rd.u8()) {
          const defPub = rd.u8() ? rd.u8() : null;
          if (RawMemory.setDefaultPublicSegment) RawMemory.setDefaultPublicSegment(defPub);
        }
        const foreignReq = rd.opt(() => [rd.str(), rd.opt(() => rd.u8())]);
        if (foreignReq !== undefined && RawMemory.setActiveForeignSegment)
          RawMemory.setActiveForeignSegment(foreignReq[0] || null, foreignReq[1]);

        const nVis = rd.u32();
        for (let i = 0; i < nVis; i++) {
          const rn = rd.str(), data = rd.str();
          if (console.addVisual) console.addVisual(rn, data);
        }
        const mapVis = rd.opt(() => rd.str());
        if (mapVis !== undefined && console.addVisual) console.addVisual("map", mapVis);

        const nLogs = rd.u32();
        for (let i = 0; i < nLogs; i++) console.log(rd.str());

        const needed = 4 + (refusals.length >> 1) * 5;
        const dv = new DataView(wasm.memory.buffer, outPtr, needed);
        const u8 = new Uint8Array(wasm.memory.buffer, outPtr, needed);
        dv.setUint32(0, refusals.length >> 1, true);
        let at = 4;
        for (let i = 0; i < refusals.length; i += 2) {
          dv.setUint32(at, refusals[i], true);
          u8[at + 4] = refusals[i + 1] & 0xff;
          at += 5;
        }
        return needed;
      },
      cpu_used() {
        return Game.cpu.getUsed();
      },
      log(ptr, len) {
        const mem = new Uint8Array(wasm.memory.buffer);
        console.log(utf8Decode(mem, ptr, len));
      },
      has_terminal_connection(fx, fy, tx, ty) {
        if (Game.map && typeof Game.map.hasTerminalConnection === "function") {
          return Game.map.hasTerminalConnection(formatRoomName(fx, fy), formatRoomName(tx, ty)) ? 1 : 0;
        }
        return 1;
      },
      host_ext(tag, ptr, len, outPtr, outCap) {
        if (tag === HOST_EXT_ROOM_STATUS && len >= 4 && outCap >= 6) {
          if (!Game.map || typeof Game.map.getRoomStatus !== "function") return -1;
          const dvIn = new DataView(wasm.memory.buffer, ptr, 4);
          const rname = formatRoomName(dvIn.getInt16(0, true), dvIn.getInt16(2, true));
          let info = roomStatusCache.get(rname);
          if (info === undefined) {
            info = lookupRoomStatus(rname);
            roomStatusCache.set(rname, info);
            if (info && info.status) roomStatusRev++;
          }
          if (!info || !info.status) return -1;
          const out = new Uint8Array(wasm.memory.buffer, outPtr, 6);
          const dvOut = new DataView(wasm.memory.buffer, outPtr, 6);
          out[0] = info.status === "closed" ? 1 : info.status === "novice" ? 2 : info.status === "respawn" ? 3 : 0;
          if (info.timestamp) {
            out[1] = 1;
            dvOut.setUint32(2, epochMsToTick(info.timestamp), true);
            return 6;
          }
          out[1] = 0;
          return 2;
        }
        if (typeof opts.hostExt === "function") return opts.hostExt(wasm, tag, ptr, len, outPtr, outCap);
        return -1;
      },
    },
  };

  function instantiate() {
    const inst = new WebAssembly.Instance(wasmModule, imports);
    wasm = inst.exports;
    seenRoomTerrains.clear();
    roomGeomCache.clear();
    prevSegs.clear();
    segmentsRev++;
  }
  instantiate();

  return function loop() {
    if (running) instantiate();
    running = true;
    tickByLo.clear();
    if (tickDup.size > 0) tickDup.clear();
    if (++pass % 100 === 0) {
      for (const [k, v] of fixedStruct) if (v.pass !== pass - 1) fixedStruct.delete(k);
      for (const [k, v] of fixedCreep) if (v.pass !== pass - 1) fixedCreep.delete(k);
    }

    const now = Game.time | 0;
    const nowMs = Date.now();
    if (lastLoopTick >= 0 && now > lastLoopTick) {
      msPerTick = msPerTick * 0.9 + ((nowMs - lastLoopMs) / (now - lastLoopTick)) * 0.1;
    }
    lastLoopMs = nowMs;
    lastLoopTick = now;
    if (pass % 100 === 0) refreshRoomStatuses();
    const roomNames = Object.keys(Game.rooms).sort();
    const myCreepsByRoom = new Map();
    const allMyCreeps = Game.creeps ? Object.values(Game.creeps) : [];
    for (let i = 0; i < allMyCreeps.length; i++) {
      const c = allMyCreeps[i];
      if (!c) continue;
      const pos = c.pos;
      if (!pos) continue;
      let entry = myCreepsByRoom.get(pos.roomName);
      if (entry === undefined) {
        entry = { creeps: [], xy: [] };
        myCreepsByRoom.set(pos.roomName, entry);
      }
      entry.creeps.push(c);
      entry.xy.push(pos.x, pos.y);
    }
    if (!myUsername) {
      const sp = Object.values(Game.spawns || {})[0];
      const cr = allMyCreeps[0];
      const mine = roomNames.map((k) => Game.rooms[k]).find((r) => r.controller && r.controller.my);
      myUsername =
        (sp && sp.owner && sp.owner.username) ||
        (cr && cr.owner && cr.owner.username) ||
        (mine && mine.controller && mine.controller.owner && mine.controller.owner.username) ||
        "";
    }

    writer.reset();
    writer.u32(WIRE_MAGIC);
    writer.u32(now);
    writer.u64(1); // Me = UserId(1)
    // UserState
    writer.u8(1);
    writer.u64(1);
    writer.str(myUsername);
    const gclLevel = (Game.gcl && Game.gcl.level) || 1;
    const gclBase = gclLevel > 1 ? Math.ceil(Math.pow(gclLevel - 1, 2.4) * 1000000) : 0;
    writer.u64(gclBase + ((Game.gcl && Game.gcl.progress) || 0));
    const gplLevel = (Game.gpl && Game.gpl.level) || 0;
    const gplBase = gplLevel > 0 ? gplLevel * gplLevel * 1000 : 0;
    writer.u64(gplBase + ((Game.gpl && Game.gpl.progress) || 0));
    writer.u64(Game.market ? Math.round((Game.market.credits || 0) * 1000) : 0);
    writer.i64(Math.round((Game.cpu.bucket || 0) * 1000));
    const acctRes = Game.resources || {};
    const acctKeys = Object.keys(acctRes).filter((k) => acctRes[k] > 0 && RESOURCE_ID[k] !== undefined);
    writer.u32(acctKeys.length);
    for (let i = 0; i < acctKeys.length; i++) {
      writer.resource(acctKeys[i]);
      writer.u64(acctRes[acctKeys[i]]);
    }

    // CpuInfo
    writer.u32(Math.round((Game.cpu.limit || 20) * 1000));
    writer.u32(Math.round((Game.cpu.tickLimit || 500) * 1000));
    writer.i64(Math.round((Game.cpu.bucket || 0) * 1000));

    writer.u64(0); // season12_score
    writer.u32(Object.keys(Game.constructionSites || {}).length);

    // Channel revisions: usernamesRev is patched after packRoom() interns any newly seen usernames.
    writer.u64(now + 1); // 1 RawMemory
    writer.u64(now + 1); // 2 MarketOrders
    writer.u64(now + 1); // 3 MarketHistory
    writer.u64(now + 1); // 4 Transactions
    writer.u64(now + 1); // 5 Flags
    writer.u64(now + 1); // 6 PowerCreeps
    writer.u64(roomStatusRev); // 7 RoomStatus
    const usernamesRevPos = writer.at;
    writer.u64(usernamesRev);  // 8 Usernames (patched below)
    writer.u64(now + 1); // 9 MySites
    if (globalThis.CONTROLLER_STRUCTURES !== lastCtrlStructs) {
      lastCtrlStructs = globalThis.CONTROLLER_STRUCTURES;
      rulesRev++;
    }
    const segObj = RawMemory.segments || {};
    const segKeys = Object.keys(segObj);
    let segsChanged = segKeys.length !== prevSegs.size;
    if (!segsChanged) {
      for (let i = 0; i < segKeys.length; i++) {
        const k = segKeys[i];
        const id = Number(k);
        if (!prevSegs.has(id) || prevSegs.get(id) !== segObj[k]) {
          segsChanged = true;
          break;
        }
      }
    }
    if (segsChanged) {
      prevSegs.clear();
      for (let i = 0; i < segKeys.length; i++) {
        const k = segKeys[i];
        prevSegs.set(Number(k), segObj[k]);
      }
      segmentsRev++;
    }
    writer.u64(1);           // 10 TerminalNetwork
    writer.u64(rulesRev);    // 11 Rules
    writer.u64(segmentsRev); // 12 Segments

    // Loaded segment IDs (payloads fetched lazily via channel 12)
    writer.u32(segKeys.length);
    for (let i = 0; i < segKeys.length; i++) writer.u8(Number(segKeys[i]));

    // Foreign segment
    const fs = RawMemory.foreignSegment;
    if (fs && typeof fs.data === "string") {
      writer.u8(1);
      writer.str(fs.username || "");
      writer.u8(fs.id | 0);
      writer.str(fs.data);
    } else writer.u8(0);

    // Visible rooms
    writer.u32(roomNames.length);
    for (let i = 0; i < roomNames.length; i++) packRoom(writer, Game.rooms[roomNames[i]], now, myCreepsByRoom);
    writer.dv.setUint32(usernamesRevPos, usernamesRev >>> 0, true);
    writer.dv.setUint32(usernamesRevPos + 4, Math.floor(usernamesRev / 4294967296) >>> 0, true);

    const len = writer.at;
    const ptr = wasm.overtick_alloc(len);
    new Uint8Array(wasm.memory.buffer, ptr, len).set(writer.buf.subarray(0, len));
    const rc = wasm.overtick_tick(ptr, len);
    if (rc !== 0) console.log(`overtick_tick returned ${rc}`);
    running = false;
  };
}

module.exports = { createBridge };
