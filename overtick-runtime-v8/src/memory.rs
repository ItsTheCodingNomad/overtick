//! Memory of a bot outside the V8 heap, counted toward the same limit.
#![allow(unsafe_code)] // V8 offers its allocator and interrupts only through raw pointers.

use std::{
    alloc::{Layout, alloc, alloc_zeroed, dealloc},
    ffi::c_void,
    ptr::null_mut,
};

use wasmparser::{ExternalKind, Parser, Payload, TypeRef};

use crate::{
    callbacks::V8HostSlot,
    heap::exhaust,
    watchdog::{check_done, deadline_passed},
};

pub(crate) const WASM_PAGE_BYTES: usize = 64 << 10;

/// An allocator that refuses a buffer over `max_bytes`: filling one is a single builtin call,
/// which no interrupt can stop.
pub(crate) fn buffer_allocator(max_bytes: usize) -> v8::UniqueRef<v8::Allocator> {
    // SAFETY: `VTABLE` takes the boxed `usize` that `drop` frees.
    unsafe { v8::new_rust_allocator(Box::into_raw(Box::new(max_bytes)), &VTABLE) }
}

static VTABLE: v8::RustAllocatorVtable<usize> = v8::RustAllocatorVtable {
    allocate,
    allocate_uninitialized,
    free,
    drop: drop_handle,
    max_allocation_size: Some(max_allocation_size),
};

fn layout(len: usize) -> Option<Layout> {
    Layout::from_size_align(len.max(1), 16).ok()
}

unsafe extern "C" fn allocate(_max: &usize, len: usize) -> *mut c_void {
    // SAFETY: the layout is never empty.
    layout(len).map_or(null_mut(), |layout| unsafe { alloc_zeroed(layout) }.cast())
}

unsafe extern "C" fn allocate_uninitialized(_max: &usize, len: usize) -> *mut c_void {
    // SAFETY: the layout is never empty.
    layout(len).map_or(null_mut(), |layout| unsafe { alloc(layout) }.cast())
}

unsafe extern "C" fn free(_max: &usize, data: *mut c_void, len: usize) {
    if let Some(layout) = layout(len) {
        // SAFETY: V8 returns the pointer and length of an earlier `allocate`.
        unsafe { dealloc(data.cast(), layout) }
    }
}

unsafe extern "C" fn drop_handle(max: *const usize) {
    // SAFETY: comes from `Box::into_raw` in `buffer_allocator`.
    drop(unsafe { Box::from_raw(max.cast_mut()) });
}

unsafe extern "C" fn max_allocation_size(max: &usize) -> usize {
    *max
}

/// Runs on the isolate's own thread, the only one that can read its CPU time and memory.
pub(crate) extern "C" fn check_limits(isolate: v8::UnsafeRawIsolatePtr, _data: *mut c_void) {
    // SAFETY: V8 passes the live isolate that it interrupted, and nothing below runs JS.
    let mut isolate = unsafe { v8::Isolate::from_raw_isolate_ptr(isolate) };
    check_memory(&mut isolate);
    if deadline_passed() {
        isolate.terminate_execution();
    }
    check_done();
}

/// Treats a bot over its limit like one whose heap is full. Needs an entered context, in which V8
/// makes a new buffer object for a memory that grew.
pub(crate) fn check_memory(isolate: &mut v8::Isolate) {
    let Some(limit) = isolate.get_slot::<V8HostSlot>().map(|slot| slot.config.max_heap_bytes)
    else {
        return;
    };
    if used_bytes(isolate) <= limit {
        return;
    }
    // Part of it may be garbage: V8 does not know how large WASM memories are.
    isolate.low_memory_notification();
    if used_bytes(isolate) > limit {
        exhaust();
    }
}

fn used_bytes(isolate: &mut v8::Isolate) -> usize {
    let stats = isolate.get_heap_statistics();
    stats.used_heap_size() + stats.external_memory() + wasm_bytes(isolate)
}

pub(crate) fn wasm_bytes(isolate: &mut v8::Isolate) -> usize {
    let Some(slot) = isolate.get_slot_mut::<V8HostSlot>() else {
        return 0;
    };
    let mut memories = std::mem::take(&mut slot.wasm_memories);
    let mut bytes = 0;
    {
        v8::scope!(let scope, isolate);
        memories.retain(|memory| {
            let Some(memory) = memory.to_local(scope) else {
                return false;
            };
            bytes += memory.buffer().byte_length();
            true
        });
    }
    if let Some(slot) = isolate.get_slot_mut::<V8HostSlot>() {
        slot.wasm_memories = memories;
    }
    bytes
}

/// Whether the module defines a memory, or why its memory could not be counted.
fn defines_memory(module: &[u8]) -> Result<bool, &'static str> {
    let shape = MemoryShape::read(module).map_err(|_| "cannot read the WebAssembly module")?;
    if shape.shared {
        return Err(SHARED);
    }
    if (0..shape.defined).any(|i| !shape.exported.contains(&(shape.imported + i))) {
        return Err("a WebAssembly module must export its memory");
    }
    Ok(shape.defined > 0)
}

#[derive(Default)]
struct MemoryShape {
    imported: u32,
    defined: u32,
    shared: bool,
    exported: Vec<u32>,
}

impl MemoryShape {
    fn read(module: &[u8]) -> wasmparser::Result<Self> {
        let mut shape = Self::default();
        for payload in Parser::new(0).parse_all(module) {
            shape.add(payload?)?;
        }
        Ok(shape)
    }

    fn add(&mut self, payload: Payload<'_>) -> wasmparser::Result<()> {
        match payload {
            Payload::ImportSection(imports) => {
                for import in imports.into_imports() {
                    self.imported += u32::from(matches!(import?.ty, TypeRef::Memory(_)));
                }
            }
            Payload::MemorySection(memories) => {
                for memory in memories {
                    self.shared |= memory?.shared;
                    self.defined += 1;
                }
            }
            Payload::ExportSection(exports) => {
                for export in exports {
                    let export = export?;
                    self.exported
                        .extend((export.kind == ExternalKind::Memory).then_some(export.index));
                }
            }
            _ => {}
        }
        Ok(())
    }
}

const SHARED: &str = "shared WebAssembly memory is not supported";

fn throw(scope: &v8::PinScope<'_, '_>, message: &str) {
    if let Some(message) = v8::String::new(scope, message) {
        let error = v8::Exception::error(scope, message);
        scope.throw_exception(error);
    }
}

/// Before `new WebAssembly.Instance`; returns whether `end_instance` must follow.
pub(crate) fn cb_begin_instance(
    scope: &mut v8::PinScope<'_, '_>,
    args: v8::FunctionCallbackArguments<'_>,
    mut rv: v8::ReturnValue<'_>,
) {
    let Ok(module) = v8::Local::<v8::WasmModuleObject>::try_from(args.get(0)) else {
        return;
    };
    let defines = match defines_memory(module.get_compiled_module().get_wire_bytes_ref()) {
        Ok(defines) => defines,
        Err(message) => return throw(scope, message),
    };
    rv.set_bool(defines);
    if defines && let Some(slot) = scope.get_slot_mut::<V8HostSlot>() {
        if slot.uncounted_instance {
            return throw(scope, "an earlier WebAssembly instance of this tick did not start");
        }
        slot.uncounted_instance = true;
    }
}

pub(crate) fn cb_end_instance(
    scope: &mut v8::PinScope<'_, '_>,
    args: v8::FunctionCallbackArguments<'_>,
    _rv: v8::ReturnValue<'_>,
) {
    let Some(exports) = args.get(0).to_object(scope) else {
        return;
    };
    let Some(names) = exports.get_own_property_names(scope, Default::default()) else {
        return;
    };
    for i in 0..names.length() {
        if let Some(name) = names.get_index(scope, i)
            && let Some(export) = exports.get(scope, name)
        {
            track(scope, export);
        }
    }
    if let Some(slot) = scope.get_slot_mut::<V8HostSlot>() {
        slot.uncounted_instance = false;
    }
}

pub(crate) fn cb_track_memory(
    scope: &mut v8::PinScope<'_, '_>,
    args: v8::FunctionCallbackArguments<'_>,
    _rv: v8::ReturnValue<'_>,
) {
    if let Some(memory) = track(scope, args.get(0))
        && v8::Local::<v8::Value>::from(memory.buffer()).is_shared_array_buffer()
    {
        throw(scope, SHARED);
    }
}

fn track<'v>(
    scope: &mut v8::PinScope<'_, '_>,
    value: v8::Local<'v, v8::Value>,
) -> Option<v8::Local<'v, v8::WasmMemoryObject>> {
    let memory = v8::Local::<v8::WasmMemoryObject>::try_from(value).ok()?;
    let weak = v8::Weak::new(scope, memory);
    scope.get_slot_mut::<V8HostSlot>()?.wasm_memories.push(weak);
    Some(memory)
}
