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

use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let crate_dir = env::var("CARGO_MANIFEST_DIR").unwrap();
    let out_path = PathBuf::from(env::var("OUT_DIR").unwrap());

    let header_path = out_path.join("pcbrepairffi.h");

    // Navigate up three levels from OUT_DIR to get to target/release/, then into include/
    let include_path = out_path
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("include")
        .join("pcbrepairffi.h");

    cbindgen::generate(crate_dir)
        .expect("Unable to generate bindings")
        .write_to_file(&header_path);

    // Copy to target/release/include/ directory
    fs::create_dir_all(include_path.parent().unwrap()).expect("Unable to create include directory");
    fs::copy(&header_path, &include_path).expect("Unable to copy header file");

    println!("cargo:rerun-if-changed=src/lib.rs");
}
