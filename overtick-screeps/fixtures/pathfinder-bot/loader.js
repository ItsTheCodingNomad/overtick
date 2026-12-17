'use strict';
// The Screeps runtime has no TextDecoder/TextEncoder; wasm-bindgen's glue needs UTF-8 only.
if (typeof TextDecoder === 'undefined') {
  globalThis.TextDecoder = class {
    decode(b) {
      if (!b) return '';
      let s = '';
      for (let i = 0; i < b.length;) {
        const c = b[i++];
        if (c < 0x80) s += String.fromCharCode(c);
        else if (c < 0xe0) s += String.fromCharCode(((c & 31) << 6) | (b[i++] & 63));
        else if (c < 0xf0) s += String.fromCharCode(((c & 15) << 12) | ((b[i++] & 63) << 6) | (b[i++] & 63));
        else {
          const cp = (((c & 7) << 18) | ((b[i++] & 63) << 12) | ((b[i++] & 63) << 6) | (b[i++] & 63)) - 0x10000;
          s += String.fromCharCode(0xd800 + (cp >> 10), 0xdc00 + (cp & 1023));
        }
      }
      return s;
    }
  };
  globalThis.TextEncoder = class {
    encode(str) {
      const s = unescape(encodeURIComponent(str));
      const a = new Uint8Array(s.length);
      for (let i = 0; i < s.length; i++) a[i] = s.charCodeAt(i);
      return a;
    }
  };
}
const bot = require('bot');
bot.initSync({ module: require('bot_bg') });
module.exports = bot;
