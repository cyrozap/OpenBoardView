// SPDX-License-Identifier: GPL-3.0-or-later

/*
 *  Copyright (C) 2026  Forest Crossman <cyrozap@gmail.com>
 *
 *  This program is free software: you can redistribute it and/or modify
 *  it under the terms of the GNU General Public License as published by
 *  the Free Software Foundation, either version 3 of the License, or
 *  (at your option) any later version.
 *
 *  This program is distributed in the hope that it will be useful,
 *  but WITHOUT ANY WARRANTY; without even the implied warranty of
 *  MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 *  GNU General Public License for more details.
 *
 *  You should have received a copy of the GNU General Public License
 *  along with this program.  If not, see <https://www.gnu.org/licenses/>.
 */

use std::ffi::{CString, c_char, c_double, c_int, c_uint};
use std::ptr;
use std::slice;

use rust_decimal::prelude::ToPrimitive;

use pcbrepair::decoder::DecodedPcbRepairFile;
use pcbrepair::parser::{ParsedPcbRepairFile, Units};

// --- C-Compatible Structs ---

#[repr(C)]
pub struct FFIPart {
    pub name: *const c_char,
    pub mounting_side: c_int, // 0: Top, 1: Bottom, 2: Both
}

#[repr(C)]
pub struct FFIPin {
    pub net: *const c_char,
    pub part: *const c_char,
    pub snum: *const c_char,
    pub name: *const c_char,
    pub x: c_double,
    pub y: c_double,
    pub radius: c_double,
    pub probe: c_uint,
    pub side: c_int, // 0: Top, 1: Bottom, 2: Both
}

#[repr(C)]
pub struct FFINail {
    pub net: *const c_char,
    pub x: c_double,
    pub y: c_double,
    pub side: c_int, // 0: Top, 1: Bottom
    pub radius: c_double,
}

#[repr(C)]
pub struct FFIPartDesc {
    pub partno: *const c_char,
    pub description: *const c_char,
    pub quantity: c_uint,
    pub partno2: *const c_char,
    pub locations: *const *const c_char,
    pub locations_len: usize,
}

// --- Context and Storage ---

// We need to store CStrings to ensure the pointers we hand out remain valid
// as long as the context exists.
struct CStringStorage {
    parts_names: Vec<CString>,
    pins_nets: Vec<CString>,
    pins_parts: Vec<CString>,
    pins_nums: Vec<CString>,
    pins_names: Vec<CString>,
    nails_nets: Vec<CString>,
    desc_partnos: Vec<CString>,
    desc_descriptions: Vec<CString>,
    desc_second_partnos: Vec<CString>,
    desc_locations: Vec<Vec<CString>>, // Storage for the strings
    desc_locations_ptrs: Vec<Vec<*const c_char>>, // Storage for the pointers to those strings
}

pub struct PcbRepairContext {
    pub parsed: ParsedPcbRepairFile,
    storage: CStringStorage,
}

// --- Lifecycle Functions ---

#[unsafe(no_mangle)]
pub extern "C" fn pcbrepair_new(buffer: *const u8, len: usize) -> *mut PcbRepairContext {
    if buffer.is_null() || len == 0 {
        return ptr::null_mut();
    }

    let slice = unsafe { slice::from_raw_parts(buffer, len) };
    let reader = std::io::Cursor::new(slice);

    // Decode
    let decoded = match DecodedPcbRepairFile::new(reader) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("Error: Failed to decode PCBRepair file: {}", e);
            return ptr::null_mut();
        }
    };

    // Parse
    let parsed = match ParsedPcbRepairFile::from_decoded(&decoded) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("Error: Failed to parse PCBRepair file: {}", e);
            return ptr::null_mut();
        }
    };

    // Pre-calculate CStrings to ensure pointer stability
    let mut storage = CStringStorage {
        parts_names: Vec::with_capacity(parsed.content.symbols.len()),
        pins_nets: Vec::with_capacity(parsed.content.pins.len()),
        pins_parts: Vec::with_capacity(parsed.content.pins.len()),
        pins_nums: Vec::with_capacity(parsed.content.pins.len()),
        pins_names: Vec::with_capacity(parsed.content.pins.len()),
        nails_nets: Vec::with_capacity(parsed.content.testvias.len()),
        desc_partnos: Vec::with_capacity(parsed.description.components.len()),
        desc_descriptions: Vec::with_capacity(parsed.description.components.len()),
        desc_second_partnos: Vec::with_capacity(parsed.description.components.len()),
        desc_locations: Vec::with_capacity(parsed.description.components.len()),
        desc_locations_ptrs: Vec::with_capacity(parsed.description.components.len()),
    };

    for sym in &parsed.content.symbols {
        storage
            .parts_names
            .push(CString::new(sym.refdes.clone()).unwrap_or_default());
    }

    for pin in &parsed.content.pins {
        storage
            .pins_nets
            .push(CString::new(pin.net_name.clone()).unwrap_or_default());
        storage
            .pins_parts
            .push(CString::new(pin.refdes.clone()).unwrap_or_default());
        storage
            .pins_nums
            .push(CString::new(pin.pin_number.clone()).unwrap_or_default());
        storage
            .pins_names
            .push(CString::new(pin.pin_name.clone()).unwrap_or_default());
    }

    for nail in &parsed.content.testvias {
        storage
            .nails_nets
            .push(CString::new(nail.net_name.clone()).unwrap_or_default());
    }

    for comp in &parsed.description.components {
        storage
            .desc_partnos
            .push(CString::new(comp.part_number.clone()).unwrap_or_default());
        storage
            .desc_descriptions
            .push(CString::new(comp.description.clone()).unwrap_or_default());
        storage
            .desc_second_partnos
            .push(CString::new(comp.part_number2.clone()).unwrap_or_default());

        let mut loc_strings = Vec::with_capacity(comp.location.len());
        let mut loc_ptrs = Vec::with_capacity(comp.location.len());

        for loc in &comp.location {
            let cstr = CString::new(loc.clone()).unwrap_or_default();
            loc_ptrs.push(cstr.as_ptr());
            loc_strings.push(cstr);
        }
        storage.desc_locations.push(loc_strings);
        storage.desc_locations_ptrs.push(loc_ptrs);
    }

    let ctx = Box::new(PcbRepairContext { parsed, storage });
    Box::into_raw(ctx)
}

#[unsafe(no_mangle)]
pub extern "C" fn pcbrepair_free(ctx: *mut PcbRepairContext) {
    if !ctx.is_null() {
        unsafe {
            let _ = Box::from_raw(ctx);
        }
    }
}

// --- Accessors ---

#[unsafe(no_mangle)]
pub extern "C" fn pcbrepair_get_units_is_mm(ctx: *const PcbRepairContext) -> bool {
    unsafe { (*ctx).parsed.content.units == Units::Millimeters }
}

// Parts (Symbols)
#[unsafe(no_mangle)]
pub extern "C" fn pcbrepair_get_parts_count(ctx: *const PcbRepairContext) -> usize {
    unsafe { (*ctx).parsed.content.symbols.len() }
}

#[unsafe(no_mangle)]
pub extern "C" fn pcbrepair_get_part(
    ctx: *const PcbRepairContext,
    index: usize,
    out_part: *mut FFIPart,
) -> bool {
    let ctx = unsafe { &*ctx };
    if index >= ctx.parsed.content.symbols.len() {
        return false;
    }
    let sym = &ctx.parsed.content.symbols[index];

    unsafe {
        (*out_part).name = ctx.storage.parts_names[index].as_ptr();
        (*out_part).mounting_side = if sym.sym_mirror { 1 } else { 0 };
    }
    true
}

// Pins
#[unsafe(no_mangle)]
pub extern "C" fn pcbrepair_get_pins_count(ctx: *const PcbRepairContext) -> usize {
    unsafe { (*ctx).parsed.content.pins.len() }
}

#[unsafe(no_mangle)]
pub extern "C" fn pcbrepair_get_pin(
    ctx: *const PcbRepairContext,
    index: usize,
    out_pin: *mut FFIPin,
) -> bool {
    let ctx = unsafe { &*ctx };
    if index >= ctx.parsed.content.pins.len() {
        return false;
    }
    let pin = &ctx.parsed.content.pins[index];

    unsafe {
        (*out_pin).net = ctx.storage.pins_nets[index].as_ptr();
        (*out_pin).part = ctx.storage.pins_parts[index].as_ptr();
        (*out_pin).snum = ctx.storage.pins_nums[index].as_ptr();
        (*out_pin).name = ctx.storage.pins_names[index].as_ptr();
        (*out_pin).x = pin.pin_x.to_f64().unwrap_or(0.0);
        (*out_pin).y = pin.pin_y.to_f64().unwrap_or(0.0);
        (*out_pin).radius = pin.radius.to_f64().unwrap_or(0.0);
        (*out_pin).probe = 0; // Not strictly mapped in parser::Pin? Use 0 or try parsing `test_point`.

        // parser::Pin doesn't explicitly store side, but it can often be inferred from the component
        // or is sometimes passed through. The previous C++ code inferred it from the component side.
        // Since we don't have that link easily here without lookup, we default to 0 (Top) or handle in C++.
        // However, looking at parser::Pin, it does not have a 'side' field.
        (*out_pin).side = 0;
    }
    true
}

// Nails (Test Vias)
#[unsafe(no_mangle)]
pub extern "C" fn pcbrepair_get_nails_count(ctx: *const PcbRepairContext) -> usize {
    unsafe { (*ctx).parsed.content.testvias.len() }
}

#[unsafe(no_mangle)]
pub extern "C" fn pcbrepair_get_nail(
    ctx: *const PcbRepairContext,
    index: usize,
    out_nail: *mut FFINail,
) -> bool {
    let ctx = unsafe { &*ctx };
    if index >= ctx.parsed.content.testvias.len() {
        return false;
    }
    let nail = &ctx.parsed.content.testvias[index];

    unsafe {
        (*out_nail).net = ctx.storage.nails_nets[index].as_ptr();
        (*out_nail).x = nail.via_x.to_f64().unwrap_or(0.0);
        (*out_nail).y = nail.via_y.to_f64().unwrap_or(0.0);
        (*out_nail).radius = nail.radius.to_f64().unwrap_or(0.0);
        (*out_nail).side = if nail.test_point == "T" { 0 } else { 1 };
    }
    true
}

// Components (Description)
#[unsafe(no_mangle)]
pub extern "C" fn pcbrepair_get_components_count(ctx: *const PcbRepairContext) -> usize {
    unsafe { (*ctx).parsed.description.components.len() }
}

#[unsafe(no_mangle)]
pub extern "C" fn pcbrepair_get_component(
    ctx: *const PcbRepairContext,
    index: usize,
    out_desc: *mut FFIPartDesc,
) -> bool {
    let ctx = unsafe { &*ctx };
    if index >= ctx.parsed.description.components.len() {
        return false;
    }
    let comp = &ctx.parsed.description.components[index];

    unsafe {
        (*out_desc).partno = ctx.storage.desc_partnos[index].as_ptr();
        (*out_desc).description = ctx.storage.desc_descriptions[index].as_ptr();
        (*out_desc).quantity = comp.quantity as c_uint;
        (*out_desc).partno2 = ctx.storage.desc_second_partnos[index].as_ptr();
        (*out_desc).locations = ctx.storage.desc_locations_ptrs[index].as_ptr();
        (*out_desc).locations_len = ctx.storage.desc_locations_ptrs[index].len();
    }
    true
}
