#!/usr/bin/env node
import { execFileSync } from 'node:child_process';

const CEILINGS = {
  cognitive: 15,
  cyclomatic: 12,
  nesting: 4,
};

const raw = execFileSync('rustqual', ['--no-fail', '--json', '.'], {
  encoding: 'utf8',
  maxBuffer: 32 * 1024 * 1024,
});
const report = JSON.parse(raw);

// A test guest whose whole job is to panic.
const PANIC_BOT = 'overtick-runtime-wasm/fixtures/panic-bot/';
const isShipped = (file) =>
  file.includes('/src/') && !file.includes('/tests/') && !file.endsWith('_tests.rs') && !file.startsWith(PANIC_BOT);
// Only extern "C" FFI glue is allowed localized unsafe blocks.
const ALLOW_FFI_UNSAFE = new Set([
  'overtick-sdk/src/wasm_abi.rs',
  'overtick-runtime-v8/src/memory.rs',
]);

const violations = [];

for (const fn of report.functions ?? []) {
  if (!isShipped(fn.file) || !fn.complexity) continue;
  const c = fn.complexity;
  const qname = fn.parent_type ? `${fn.parent_type}::${fn.name}` : fn.name;

  if (c.cognitive_complexity > CEILINGS.cognitive) {
    violations.push(`${fn.file}:${fn.line} ${qname}: cognitive ${c.cognitive_complexity}/${CEILINGS.cognitive}`);
  }
  if (c.cyclomatic_complexity > CEILINGS.cyclomatic) {
    violations.push(`${fn.file}:${fn.line} ${qname}: cyclomatic ${c.cyclomatic_complexity}/${CEILINGS.cyclomatic}`);
  }
  if (c.max_nesting > CEILINGS.nesting) {
    violations.push(`${fn.file}:${fn.line} ${qname}: nesting ${c.max_nesting}/${CEILINGS.nesting}`);
  }
  if (c.unsafe_blocks > 0 && !ALLOW_FFI_UNSAFE.has(fn.file)) {
    violations.push(`${fn.file}:${fn.line} ${qname}: unsafe_blocks ${c.unsafe_blocks}/0`);
  }
  if (c.panic_count > 0 || c.todo_count > 0) {
    violations.push(`${fn.file}:${fn.line} ${qname}: panic/todo not allowed in shipped code`);
  }
}

for (const dup of report.duplicates ?? []) {
  const shipped = (dup.entries ?? []).filter((e) => isShipped(e.file));
  if (shipped.length > 0) {
    const locs = shipped.map((e) => `${e.file}:${e.line} ${e.qualified_name}`).join(', ');
    violations.push(`DRY duplicate (${dup.kind}): ${locs}`);
  }
}

for (const frag of report.fragments ?? []) {
  const shipped = (frag.occurrences ?? []).filter((o) => isShipped(o.file));
  if (shipped.length >= 2) {
    const locs = shipped.map((o) => `${o.file}:${o.start_line}`).join(', ');
    violations.push(`DRY fragment (${frag.stmt_count} stmts): ${locs}`);
  }
}

if (violations.length > 0) {
  for (const v of violations) {
    console.error(`QUAL VIOLATION: ${v}`);
  }
  process.exit(1);
}

console.log(`qual-gate: ok (${(report.functions ?? []).filter((f) => isShipped(f.file)).length} shipped fns checked)`);
