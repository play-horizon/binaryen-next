//! Globals (defined and imported, read and written), passive data segments read by
//! `array.new_data` (kept through optimisation), and the source map of located expressions.

use binaryen_next::{
    BinaryOperation, Definition, Error, Field, Location, Name, Nullability, Optimization, Storage,
    Type, rec_group,
};
use wasmtime::{Global, GlobalType, Linker, Mutability, Val, ValType};

use crate::support::{call, compile, engine};

#[test]
fn a_mutable_global_keeps_what_is_written_to_it() {
    let wasm = compile(|module| {
        let count = Name::new("count")?;
        let zero = module.i64(5);
        module.add_global(&count, Type::i64(), true, zero)?;
        // count = count + 1; count
        let read = module.global_get(&count, Type::i64());
        let sum = module.binary(BinaryOperation::I64Add, read, module.i64(1));
        let set = module.global_set(&count, sum);
        let body = module.block(
            None,
            [set, module.global_get(&count, Type::i64())],
            Some(Type::i64()),
        )?;
        let run = Name::new("run")?;
        module.add_function(&run, &[], &[Type::i64()], &[], body)?;
        module.export_function(&run, &run)
    });
    assert_eq!(call::<(), i64>(&wasm, "run", ()).unwrap(), 6);
}

#[test]
fn an_imported_global_reads_the_hosts_value() {
    let wasm = compile(|module| {
        let seed = Name::new("seed")?;
        module.import_global(&seed, &Name::new("host")?, &seed, Type::i64(), false)?;
        let body = module.global_get(&seed, Type::i64());
        let run = Name::new("run")?;
        module.add_function(&run, &[], &[Type::i64()], &[], body)?;
        module.export_function(&run, &run)
    });
    let mut linker = Linker::new(&engine());
    let mut store = wasmtime::Store::new(linker.engine(), ());
    let global = Global::new(
        &mut store,
        GlobalType::new(ValType::I64, Mutability::Const),
        Val::I64(42),
    )
    .unwrap();
    linker.define(&store, "host", "seed", global).unwrap();
    let module = wasmtime::Module::new(linker.engine(), &wasm).unwrap();
    let instance = linker.instantiate(&mut store, &module).unwrap();
    let run = instance
        .get_typed_func::<(), i64>(&mut store, "run")
        .unwrap();
    assert_eq!(run.call(&mut store, ()).unwrap(), 42);
}

#[test]
fn global_names_and_types_are_checked() {
    binaryen_next::with_module(|module| {
        let name = Name::new("g").unwrap();
        let zero = module.i32(0);
        module.add_global(&name, Type::i32(), false, zero).unwrap();
        let one = module.i32(1);
        assert!(matches!(
            module.add_global(&name, Type::i32(), false, one),
            Err(Error::DuplicateGlobal(found)) if found == "g"
        ));
        assert!(matches!(
            module.import_global(&name, &name, &name, Type::i32(), false),
            Err(Error::DuplicateGlobal(_))
        ));
        let other = Name::new("other").unwrap();
        assert!(matches!(
            module.import_global(&other, &name, &name, Type::none(), false),
            Err(Error::NotAValueType { .. })
        ));
        assert!(module.validate().is_ok());
    });
}

#[test]
fn a_globals_initial_value_is_a_constant_expression() {
    let numbers = rec_group(&[Definition::Array(Field {
        storage: Storage::Value(Type::i64()),
        mutable: false,
    })])
    .unwrap()[0];
    let holder = rec_group(&[Definition::Struct(vec![Field {
        storage: Storage::Value(Type::reference(numbers, Nullability::Nullable)),
        mutable: false,
    }])])
    .unwrap()[0];
    let wasm = compile(|module| {
        let seven = Name::new("seven")?;
        module.add_global(&seven, Type::i64(), false, module.i64(7))?;
        let global = Name::new("holder")?;
        let global_type = Type::reference(holder, Nullability::NonNullable);

        // A local deep inside: { [7, local 0] }.
        let read = module.global_get(&seven, Type::i64());
        let values = [read, module.local_get(0, Type::i64())];
        let array = module.array_new_fixed(numbers, values)?;
        let refused = module.struct_new(holder, [array])?;
        assert!(matches!(
            module.add_global(&global, global_type, false, refused),
            Err(Error::GlobalNotConstant(found)) if found == "holder"
        ));
        // An array filled with a local, and one as long as a local says.
        let zero = module.i64(0);
        for (value, size) in [
            (module.local_get(0, Type::i64()), module.i32(1)),
            (zero, module.local_get(0, Type::i32())),
        ] {
            let array = module.array_new(numbers, size, Some(value))?;
            let array_type = Type::reference(numbers, Nullability::NonNullable);
            assert!(matches!(
                module.add_global(&global, array_type, false, array),
                Err(Error::GlobalNotConstant(_))
            ));
        }

        // { [7, 7, 7] }: its last element is 7.
        let read = module.global_get(&seven, Type::i64());
        let array = module.array_new(numbers, module.i32(3), Some(read))?;
        let init = module.struct_new(holder, [array])?;
        module.add_global(&global, global_type, false, init)?;
        let held = module.global_get(&global, global_type);
        let array = module.struct_get(holder, 0, held, false)?;
        let body = module.array_get(numbers, array, module.i32(2), false)?;
        let run = Name::new("run")?;
        module.add_function(&run, &[], &[Type::i64()], &[], body)?;
        module.export_function(&run, &run)
    });
    assert_eq!(call::<(), i64>(&wasm, "run", ()).unwrap(), 7);
}

/// A module whose `sum` adds the bytes 2 to 4 of the data `[1, 2, 3, 4, 5]`, read into an
/// array by `array.new_data`, optimised at `optimization` when given.
#[expect(clippy::unwrap_used, reason = "test helper")]
fn summing_module(optimization: Option<Optimization>) -> Vec<u8> {
    let bytes = binaryen_next::rec_group(&[Definition::Array(Field {
        storage: Storage::I8,
        mutable: true,
    })])
    .unwrap()[0];
    compile(|module| {
        let data = module.add_passive_data(&Name::new("numbers")?, &[1, 2, 3, 4, 5])?;
        let array = Type::reference(bytes, binaryen_next::Nullability::Nullable);
        let make = module.array_new_data(bytes, &data, module.i32(1), module.i32(3))?;
        let set = module.local_set(0, make);
        let element =
            |index| module.array_get(bytes, module.local_get(0, array), module.i32(index), false);
        let first = module.binary(BinaryOperation::I32Add, element(0)?, element(1)?);
        let sum = module.binary(BinaryOperation::I32Add, first, element(2)?);
        let body = module.block(None, [set, sum], Some(Type::i32()))?;
        let name = Name::new("sum")?;
        module.add_function(&name, &[], &[Type::i32()], &[array], body)?;
        module.export_function(&name, &name)?;
        if let Some(optimization) = optimization {
            module.optimize(optimization)?;
        }
        Ok(())
    })
}

#[test]
fn array_new_data_reads_a_passive_segment() {
    assert_eq!(
        call::<(), i32>(&summing_module(None), "sum", ()).unwrap(),
        9
    );
}

#[test]
fn passive_data_survives_optimisation() {
    for optimization in [Optimization::O1, Optimization::O3, Optimization::Oz] {
        assert_eq!(
            call::<(), i32>(&summing_module(Some(optimization)), "sum", ()).unwrap(),
            9
        );
    }
}

#[test]
fn array_new_data_past_the_segment_traps() {
    let bytes = binaryen_next::rec_group(&[Definition::Array(Field {
        storage: Storage::I8,
        mutable: true,
    })])
    .unwrap()[0];
    let wasm = compile(|module| {
        let data = module.add_passive_data(&Name::new("two")?, &[1, 2])?;
        let make = module.array_new_data(bytes, &data, module.i32(1), module.i32(2))?;
        let body = module.array_len(make);
        let name = Name::new("length")?;
        module.add_function(&name, &[], &[Type::i32()], &[], body)?;
        module.export_function(&name, &name)
    });
    assert!(call::<(), i32>(&wasm, "length", ()).is_err());
}

#[test]
fn segment_names_and_array_types_are_checked() {
    binaryen_next::with_module(|module| {
        let name = Name::new("data").unwrap();
        let data = module.add_passive_data(&name, b"a").unwrap();
        assert!(matches!(
            module.add_passive_data(&name, b"b"),
            Err(Error::DuplicateDataSegment(found)) if found == "data"
        ));
        let not_an_array = binaryen_next::rec_group(&[Definition::Struct(Vec::new())]).unwrap()[0];
        assert!(matches!(
            module.array_new_data(not_an_array, &data, module.i32(0), module.i32(1)),
            Err(Error::NotAnArrayType)
        ));
    });
}

#[test]
fn the_source_map_gives_each_located_expression_its_place() {
    let (wasm, source_map) = binaryen_next::with_module(|module| {
        let main = module.add_source_file(&Name::new("main")?)?;
        let other = module.add_source_file(&Name::new("other")?)?;
        assert_eq!((main, other), (0, 1));
        let one = module.i64(1);
        let one = module.locate(
            one,
            Location {
                file: main,
                line: 3,
                column: 4,
            },
        )?;
        let sum = module.binary(BinaryOperation::I64Add, one, module.i64(2));
        let sum = module.locate(
            sum,
            Location {
                file: other,
                line: 7,
                column: 0,
            },
        )?;
        let run = Name::new("run")?;
        module.add_function(&run, &[], &[Type::i64()], &[], sum)?;
        module.export_function(&run, &run)?;
        module.to_binary_with_source_map()
    })
    .unwrap();
    assert_eq!(call::<(), i64>(&wasm, "run", ()).unwrap(), 3);
    let map: serde_json::Value = serde_json::from_str(&source_map).unwrap();
    assert_eq!(map["version"], 3);
    assert_eq!(map["sources"], serde_json::json!(["main", "other"]));
    // Each segment is a code offset, then, when located, a file, a line (from 0) and a column,
    // every field relative to the same field of the segment before; a segment with an offset
    // alone ends the located code before it.
    let segments = decode_mappings(map["mappings"].as_str().unwrap());
    let located: Vec<_> = segments
        .iter()
        .filter(|segment| segment.len() == 4)
        .collect();
    assert_eq!(located.len(), 2, "{segments:?}");
    let (constant, add) = (located[0], located[1]);
    assert_eq!(constant[1..], [0, 2, 4]);
    assert_eq!(add[1..], [1, 6, 0]);
    // The offsets are the code's: `i64.const 1` (0x42 0x01), then `i64.add` (0x7C) after
    // `i64.const 2`.
    let offset = |segment: &[i64]| usize::try_from(segment[0]).unwrap();
    assert_eq!(wasm[offset(constant)..offset(constant) + 2], [0x42, 0x01]);
    assert_eq!(wasm[offset(add)], 0x7C);
}

/// The segments of a source map's `mappings` (one line of generated code, as a binary's map
/// has), each with its fields made absolute.
#[expect(clippy::unwrap_used, reason = "test helper")]
fn decode_mappings(mappings: &str) -> Vec<Vec<i64>> {
    const DIGITS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut previous = [0_i64; 4];
    let mut segments = Vec::new();
    for segment in mappings.split(',').filter(|segment| !segment.is_empty()) {
        let mut fields = Vec::new();
        let (mut value, mut shift) = (0_i64, 0);
        for byte in segment.bytes() {
            let digit = i64::try_from(DIGITS.iter().position(|&d| d == byte).unwrap()).unwrap();
            value |= (digit & 31) << shift;
            shift += 5;
            if digit & 32 == 0 {
                let magnitude = value >> 1;
                fields.push(if value & 1 == 1 {
                    -magnitude
                } else {
                    magnitude
                });
                (value, shift) = (0, 0);
            }
        }
        for (place, field) in fields.iter_mut().enumerate() {
            previous[place] += *field;
            *field = previous[place];
        }
        segments.push(fields);
    }
    segments
}

#[test]
fn a_module_without_locations_has_an_empty_source_map() {
    let (wasm, source_map) = binaryen_next::with_module(|module| {
        let body = module.i64(1);
        module.add_function(&Name::new("run")?, &[], &[Type::i64()], &[], body)?;
        module.to_binary_with_source_map()
    })
    .unwrap();
    assert_eq!(wasm[..4], *b"\0asm");
    let map: serde_json::Value = serde_json::from_str(&source_map).unwrap();
    assert_eq!(map["mappings"], "");
}

/// A module whose exported `run` gives `seven(6)` to the imported `log`, `seven` giving its
/// parameter plus 1, optimised at `-O3`; `run`'s call of `log` is at line 5 of `main`, and
/// `seven` is never inlined when `keep` says so.
#[expect(clippy::unwrap_used, reason = "test helper")]
fn calling_module(keep: bool) -> (Vec<u8>, String) {
    binaryen_next::with_module(|module| {
        let main = module.add_source_file(&Name::new("main")?)?;
        let log = Name::new("log")?;
        module.import_function(
            &log,
            &Name::new("host")?,
            &Name::new("log")?,
            &[Type::i64()],
            &[],
        )?;
        let seven = Name::new("seven")?;
        let plus_one = module.binary(
            BinaryOperation::I64Add,
            module.local_get(0, Type::i64()),
            module.i64(1),
        );
        module.add_function(&seven, &[Type::i64()], &[Type::i64()], &[], plus_one)?;
        let seven_of_six = module.call(&seven, [module.i64(6)], &[Type::i64()])?;
        let call = module.call(&log, [seven_of_six], &[])?;
        let call = module.locate(
            call,
            Location {
                file: main,
                line: 5,
                column: 0,
            },
        )?;
        let run = Name::new("run")?;
        module.add_function(&run, &[], &[], &[], call)?;
        module.export_function(&run, &run)?;
        if keep {
            module.never_inline_prefixed(&Name::new("sev")?)?;
        }
        module.optimize(Optimization::O3)?;
        module.to_binary_with_source_map()
    })
    .unwrap()
}

/// The number of functions a binary defines: the count its function section (id 3) starts with.
fn defined_functions(wasm: &[u8]) -> u8 {
    let mut position = 8;
    loop {
        let (id, size) = (wasm[position], usize::from(wasm[position + 1]));
        assert!(
            wasm[position + 1] < 0x80,
            "a test module's sections are small"
        );
        if id == 3 {
            return wasm[position + 2];
        }
        position += 2 + size;
    }
}

#[test]
fn a_function_never_inlined_keeps_its_call() {
    let (inlined, _) = calling_module(false);
    assert_eq!(defined_functions(&inlined), 1);
    let (kept, _) = calling_module(true);
    assert_eq!(defined_functions(&kept), 2);
}

#[test]
fn code_inlined_into_a_located_call_maps_to_the_call() {
    let (wasm, source_map) = calling_module(false);
    let map: serde_json::Value = serde_json::from_str(&source_map).unwrap();
    let segments = decode_mappings(map["mappings"].as_str().unwrap());
    // `seven`, inlined and folded to `i64.const 7` (0x42 0x07), is at line 5 (4 counted from 0).
    let located = segments
        .iter()
        .find(|segment| segment.len() == 4 && wasm[usize::try_from(segment[0]).unwrap()] == 0x42)
        .unwrap_or_else(|| panic!("{segments:?}"));
    assert_eq!(located[1..], [0, 4, 0]);
}

#[test]
fn code_inlined_into_a_located_call_with_no_operand_maps_to_the_call() {
    // `run` is a located call of `emit`, with no operand and no parent; `emit` gives 7 to the
    // imported `log`.
    let (wasm, source_map) = binaryen_next::with_module(|module| {
        let main = module.add_source_file(&Name::new("main")?)?;
        let log = Name::new("log")?;
        module.import_function(
            &log,
            &Name::new("host")?,
            &Name::new("log")?,
            &[Type::i64()],
            &[],
        )?;
        let emit = Name::new("emit")?;
        let log_seven = module.call(&log, [module.i64(7)], &[])?;
        module.add_function(&emit, &[], &[], &[], log_seven)?;
        let call = module.call(&emit, [], &[])?;
        let call = module.locate(
            call,
            Location {
                file: main,
                line: 5,
                column: 0,
            },
        )?;
        let run = Name::new("run")?;
        module.add_function(&run, &[], &[], &[], call)?;
        module.export_function(&run, &run)?;
        module.optimize(Optimization::O3)?;
        module.to_binary_with_source_map()
    })
    .unwrap();
    assert_eq!(defined_functions(&wasm), 1);
    let map: serde_json::Value = serde_json::from_str(&source_map).unwrap();
    let segments = decode_mappings(map["mappings"].as_str().unwrap());
    // `emit`'s `i64.const 7` (0x42 0x07), inlined into `run`, is at line 5 (4 counted from 0).
    let located = segments
        .iter()
        .find(|segment| segment.len() == 4 && wasm[usize::try_from(segment[0]).unwrap()] == 0x42)
        .unwrap_or_else(|| panic!("{segments:?}"));
    assert_eq!(located[1..], [0, 4, 0]);
}

#[test]
fn a_prefix_kept_from_inlining_holds_no_wildcard() {
    binaryen_next::with_module(|module| {
        assert!(matches!(
            module.never_inline_prefixed(&Name::new("a*").unwrap()),
            Err(Error::WildcardInName(_))
        ));
        // `?` is no wildcard of Binaryen's matcher.
        assert!(
            module
                .never_inline_prefixed(&Name::new("a?").unwrap())
                .is_ok()
        );
    });
}

#[test]
fn a_source_file_name_the_json_would_need_to_escape_is_refused() {
    binaryen_next::with_module(|module| {
        for name in ["a\"b", "a\\b", "a\nb", "a\u{7}b"] {
            assert!(
                matches!(
                    module.add_source_file(&Name::new(name).unwrap()),
                    Err(Error::SourceFileName(_))
                ),
                "{name:?}"
            );
        }
        assert_eq!(
            module
                .add_source_file(&Name::new("0.1 é").unwrap())
                .unwrap(),
            0
        );
    });
}

#[test]
fn a_location_names_a_place_in_a_file_added() {
    binaryen_next::with_module(|module| {
        let unknown = Location {
            file: 0,
            line: 1,
            column: 0,
        };
        assert!(matches!(
            module.locate(module.i64(1), unknown),
            Err(Error::UnknownSourceFile(0))
        ));
        let file = module.add_source_file(&Name::new("main").unwrap()).unwrap();
        for (line, column) in [(0, 0), (2_147_483_648, 0), (1, 2_147_483_648)] {
            assert!(matches!(
                module.locate(module.i64(1), Location { file, line, column }),
                Err(Error::LocationOutOfRange { .. })
            ));
        }
        let last = Location {
            file,
            line: 2_147_483_647,
            column: 2_147_483_647,
        };
        assert!(module.locate(module.i64(1), last).is_ok());
    });
}

#[test]
fn the_sections_binaryen_reads_as_its_own_are_reserved() {
    binaryen_next::with_module(|module| {
        for name in ["build_id", "dylink", ".debug_info", ".debug_"] {
            assert!(matches!(
                module.add_custom_section(&Name::new(name).unwrap(), b"any"),
                Err(Error::ReservedSection(found)) if found == name
            ));
        }
    });
}
