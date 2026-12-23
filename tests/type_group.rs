//! Type groups: what makes types distinct or the same, and the refusals of a group's
//! definitions.

use binaryen_next::{Definition, Error, Field, Nullability, Storage, Type};

fn a_struct_of_one_i64() -> Definition {
    Definition::Struct(vec![Field {
        storage: Storage::Value(Type::i64()),
        mutable: false,
    }])
}

#[test]
fn identical_types_are_distinct_in_one_group_and_the_same_across_groups() {
    let pair = binaryen_next::rec_group(&[a_struct_of_one_i64(), a_struct_of_one_i64()]).unwrap();
    assert_ne!(pair[0], pair[1]);
    let first = binaryen_next::rec_group(&[a_struct_of_one_i64()]).unwrap();
    let second = binaryen_next::rec_group(&[a_struct_of_one_i64()]).unwrap();
    assert_eq!(first, second);
}

#[test]
fn an_empty_group_has_no_types() {
    assert!(binaryen_next::rec_group(&[]).unwrap().is_empty());
}

#[test]
fn a_field_refers_only_inside_its_group() {
    let outside = Definition::Struct(vec![Field {
        storage: Storage::Group {
            index: 1,
            nullability: Nullability::Nullable,
        },
        mutable: false,
    }]);
    assert!(matches!(
        binaryen_next::rec_group(&[outside]),
        Err(Error::OutOfGroup {
            index: 0,
            target: 1,
            len: 1
        })
    ));
}

#[test]
fn a_field_holds_a_value() {
    for value_type in [
        Type::none(),
        Type::unreachable(),
        Type::tuple(&[Type::i64(), Type::i64()]).unwrap(),
    ] {
        let field = Definition::Array(Field {
            storage: Storage::Value(value_type),
            mutable: false,
        });
        assert!(matches!(
            binaryen_next::rec_group(&[field]),
            Err(Error::NotAValueType { .. })
        ));
    }
}
