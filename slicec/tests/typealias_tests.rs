// Copyright (c) ZeroC, Inc.

mod test_helpers;

mod typealias {

    use crate::test_helpers::*;
    use slicec::diagnostics::{Diagnostic, Error};
    use slicec::grammar::*;
    use slicec::slice_file::Span;
    use test_case::test_case;

    #[test_case("struct S {}", "S"; "structs")]
    #[test_case("enum E { Foo }", "E"; "enums")]
    #[test_case("custom C", "C"; "custom types")]
    #[test_case("", "bool"; "primitives")]
    #[test_case("", "Sequence<bool>"; "sequences")]
    #[test_case("", "Dictionary<bool, bool>"; "dictionaries")]
    #[test_case("typealias T = bool", "T"; "type aliases")]
    #[test_case("", "Result<bool, string>"; "result types")]
    fn can_have_type_alias_of(definition: &str, identifier: &str) {
        // Arrange
        let slice = format!(
            "
                module Test
                {definition}
                typealias Alias = {identifier}
            "
        );

        // Act
        let ast = parse_for_ast(slice);

        // Assert
        let type_alias = ast.find_symbol_by_id::<TypeAlias>("Test::Alias").unwrap();
        type_alias.underlying.definition(); // Panics if the type-alias hasn't been initialized correctly.
    }

    #[test]
    fn is_resolvable() {
        // Arrange
        let slice = "
            module Test
            typealias MyInt = varuint32
        ";

        // Act
        let ast = parse_for_ast(slice);

        // Assert
        let type_alias = ast.find_symbol_by_id::<TypeAlias>("Test::MyInt").unwrap();

        assert_eq!(type_alias.identifier(), "MyInt");
        assert!(matches!(
            type_alias.underlying.concrete_type(),
            Types::Primitive(Primitive::VarUInt32),
        ));
    }

    #[test]
    fn is_resolved_as_the_aliased_type_when_used() {
        // Arrange
        let slice = "
            module Test
            typealias MyInt = varuint32
            compact struct S {
                a: MyInt
            }
        ";

        // Act
        let ast = parse_for_ast(slice);

        // Assert
        let field = ast.find_symbol_by_id::<Field>("Test::S::a").unwrap();

        assert_eq!(field.identifier(), "a");
        assert!(matches!(
            field.data_type.concrete_type(),
            Types::Primitive(Primitive::VarUInt32),
        ));
    }

    #[test]
    fn is_preserved_on_type_references_that_use_it() {
        // Arrange
        let slice = "
            module Test
            typealias MyInt = varuint32
            typealias MyDict = Dictionary<varint32, Sequence<uint8>>

            struct S {
                a: MyInt
                b: MyInt?
            }

            interface I {
                op1(p: MyInt) -> MyDict
                op2() -> (r1: MyDict, r2: MyInt)
            }
        ";

        // Act
        let ast = parse_for_ast(slice);

        // Assert
        let int_type_alias = ast.find_symbol_by_id::<TypeAlias>("Test::MyInt").unwrap();
        let string_type_alias = ast.find_symbol_by_id::<TypeAlias>("Test::MyDict").unwrap();
        let field_a = ast.find_symbol_by_id::<Field>("Test::S::a").unwrap();
        let field_b = ast.find_symbol_by_id::<Field>("Test::S::b").unwrap();
        let op1 = ast.find_symbol_by_id::<Operation>("Test::I::op1").unwrap();
        let op2 = ast.find_symbol_by_id::<Operation>("Test::I::op2").unwrap();

        fn get_alias(member: &dyn Member) -> &TypeAlias {
            member.data_type().underlying_alias().unwrap()
        }

        // Ensure the type-references point to the actual type-alias that they used (and not a copy of it).
        assert!(std::ptr::eq(get_alias(field_a), int_type_alias));
        assert!(std::ptr::eq(get_alias(field_b), int_type_alias));
        assert!(std::ptr::eq(get_alias(op1.parameters()[0]), int_type_alias));
        assert!(std::ptr::eq(get_alias(op1.return_members()[0]), string_type_alias));
        assert!(std::ptr::eq(get_alias(op2.return_members()[0]), string_type_alias));
        assert!(std::ptr::eq(get_alias(op2.return_members()[1]), int_type_alias));

        // Ensure that preserving the type-alias doesn't interfere with the rest of the type-reference.
        assert!(!field_a.data_type.is_optional);
        assert!(field_b.data_type.is_optional);
        assert_eq!(field_a.data_type.type_string(), "varuint32");
        assert_eq!(field_b.data_type.type_string(), "varuint32?");
    }

    #[test]
    fn is_preserved_inside_anonymous_types() {
        // Arrange
        let slice = "
            module Test
            typealias MyInt = varuint32
            typealias MyString = string
            struct S {
                s: Sequence<MyInt>
                d: Dictionary<MyInt, MyString>
                r: Result<MyString, MyInt>
            }
        ";

        // Act
        let ast = parse_for_ast(slice);

        // Assert
        fn get_alias_id(type_ref: &TypeRef) -> &str {
            type_ref.underlying_alias().unwrap().identifier()
        }

        // The anonymous types weren't declared through a type-alias, only the types nested inside of them were.
        let field_s = ast.find_symbol_by_id::<Field>("Test::S::s").unwrap();
        assert!(field_s.data_type.underlying_alias().is_none());
        let Types::Sequence(sequence) = field_s.data_type.concrete_type() else { panic!() };
        assert_eq!(get_alias_id(&sequence.element_type), "MyInt");

        let field_d = ast.find_symbol_by_id::<Field>("Test::S::d").unwrap();
        assert!(field_d.data_type.underlying_alias().is_none());
        let Types::Dictionary(dictionary) = field_d.data_type.concrete_type() else { panic!() };
        assert_eq!(get_alias_id(&dictionary.key_type), "MyInt");
        assert_eq!(get_alias_id(&dictionary.value_type), "MyString");

        let field_r = ast.find_symbol_by_id::<Field>("Test::S::r").unwrap();
        assert!(field_r.data_type.underlying_alias().is_none());
        let Types::ResultType(result_type) = field_r.data_type.concrete_type() else { panic!() };
        assert_eq!(get_alias_id(&result_type.success_type), "MyString");
        assert_eq!(get_alias_id(&result_type.failure_type), "MyInt");
    }

    #[test]
    fn chains_of_type_aliases_are_preserved_one_link_at_a_time() {
        // Arrange
        let slice = "
            module Test
            typealias A = B
            typealias B = C
            typealias C = varuint32
            struct S {
                a: A
            }
        ";

        // Act
        let ast = parse_for_ast(slice);

        // Assert
        let field = ast.find_symbol_by_id::<Field>("Test::S::a").unwrap();

        // The field only stores the type-alias that it directly referenced...
        let alias_a = field.data_type.underlying_alias().unwrap();
        assert_eq!(alias_a.identifier(), "A");

        // ...but that type-alias stores the next one, and so on, until we reach something that isn't a type-alias.
        let alias_b = alias_a.underlying.underlying_alias().unwrap();
        assert_eq!(alias_b.identifier(), "B");
        let alias_c = alias_b.underlying.underlying_alias().unwrap();
        assert_eq!(alias_c.identifier(), "C");
        assert!(alias_c.underlying.underlying_alias().is_none());

        // Every type-reference in the chain is still fully resolved to the concrete type at the end of it.
        for type_ref in [
            &field.data_type,
            &alias_a.underlying,
            &alias_b.underlying,
            &alias_c.underlying,
        ] {
            assert!(matches!(
                type_ref.concrete_type(),
                Types::Primitive(Primitive::VarUInt32)
            ));
        }
    }

    #[test_case("struct Foo {}", "Foo"; "structs")]
    #[test_case("enum Foo { A }", "Foo"; "enums")]
    #[test_case("custom Foo", "Foo"; "custom types")]
    #[test_case("", "bool"; "primitives")]
    #[test_case("", "Sequence<bool>"; "sequences")]
    #[test_case("", "Dictionary<bool, bool>"; "dictionaries")]
    #[test_case("", "Result<bool, string>"; "result types")]
    fn is_not_present_on_type_references_that_do_not_use_one(definition: &str, type_string: &str) {
        // Arrange
        let slice = format!(
            "
                module Test
                {definition}
                typealias Unused = {type_string}
                struct S {{
                    a: {type_string}
                }}
            "
        );

        // Act
        let ast = parse_for_ast(slice);

        // Assert
        let field = ast.find_symbol_by_id::<Field>("Test::S::a").unwrap();
        assert!(field.data_type.underlying_alias().is_none());
    }

    #[test_case("typealias A = A"; "self referential")]
    #[test_case("typealias A = B \n typealias B = A"; "cyclic")]
    #[test_case("typealias A = B \n typealias B = Missing"; "nonexistent")]
    fn is_not_preserved_if_it_cannot_be_resolved(definitions: &str) {
        // Arrange
        let slice = format!(
            "
                module Test
                {definitions}
                struct S {{
                    a: A
                }}
            "
        );

        // Act
        let compilation_state = parse(slice, None);

        // Assert
        assert!(compilation_state.diagnostics.has_errors());

        // A type-alias is only stored alongside the concrete type it resolved to; if there isn't one, we store neither.
        let field = compilation_state.ast.find_symbol_by_id::<Field>("Test::S::a").unwrap();
        assert!(matches!(&field.data_type.definition, TypeRefDefinition::Unpatched(_)));
        assert!(field.data_type.underlying_alias().is_none());
    }

    #[test]
    fn underlying_type_cannot_be_optional() {
        // Arrange
        let slice = "
            module Test
            typealias Test = bool?
        ";

        // Act
        let diagnostics = parse_for_diagnostics(slice);

        // Assert
        let expected = Diagnostic::from_error(Error::TypeAliasOfOptional)
            .set_span(&Span::new((3, 13).into(), (3, 27).into(), "string-0"))
            .add_note(
                "try removing the trailing `?` modifier from its definition",
                Some(&Span::new((3, 30).into(), (3, 35).into(), "string-0")),
            )
            .add_note(
                "instead of aliasing an optional type directly, try making it optional where you use it",
                None,
            );

        check_diagnostics(diagnostics, [expected]);
    }
}
