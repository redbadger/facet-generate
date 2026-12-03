//! Which members of a Swift struct need the `@Indirect` property wrapper.
//!
//! A Swift struct is a value type. If a struct holds itself by value, directly
//! or through other structs, its size is infinite, and Swift rejects it:
//! "value type 'A' cannot have a stored property that recursively contains
//! it". The `@Indirect` wrapper from the Serde runtime puts the member on the
//! heap, which breaks the cycle.
//!
//! [`Indirection::of`] finds these members one time for a registry. The
//! emitter then asks it for each member that it writes (#309).
//!
//! # Two steps
//!
//! 1. A member that holds its own struct by value needs the wrapper. This is
//!    the rule of 0.22.6, but types now compare by namespace and name.
//! 2. The wrapper of a member from step 1 breaks each cycle through that
//!    member. In the cycles that are left, each member needs the wrapper.
//!
//! For input that built with 0.22.6, step 1 already breaks each cycle. So
//! step 2 adds no member, and the output is the output of 0.22.6. The one
//! difference is a field whose type has the name of its struct but is in
//! another namespace, which no longer gets the wrapper. The Swift JSON plugin
//! keeps the rule of 0.22.6 (it compares simple names), so it agrees with
//! step 1 for all such input. Step 2 adds members only to input that did not
//! build with 0.22.6. The JSON plugin does not see these members until the
//! plugin context carries this result (0.23).

use std::collections::BTreeSet;

use crate::{
    Registry,
    generation::shape::Shape,
    reflection::format::{ContainerFormat, Format, QualifiedTypeName},
};

/// A member of a struct, as the name of the struct and the name of the
/// member.
type Member = (QualifiedTypeName, String);

/// The members of the structs of a registry that need `@Indirect`, in
/// registry spelling.
#[derive(Debug, Clone, Default)]
pub(crate) struct Indirection {
    /// Each member that needs the wrapper.
    members: BTreeSet<Member>,
}

impl Indirection {
    /// Finds the members of the structs in `registry` that need `@Indirect`.
    ///
    /// A struct here is a container with members: a newtype struct (member
    /// `value`), a tuple struct (`field0`, `field1`, and so on) or a struct
    /// with named fields. A member holds a type by value if its format is
    /// that type, or an `Option` or a tuple that holds that type by value.
    /// An array, a set, a map and a fixed-size array hold their elements on
    /// the heap, so they hold no type by value. An enum is always `indirect`
    /// in Swift, and a type that is not in `registry` is not known. So
    /// neither of them continues a cycle.
    ///
    /// Step 1 marks each member that holds its own struct by value. Step 2
    /// ignores the members of step 1, because their wrappers break each cycle
    /// through them. Then it marks each other member that holds a struct by
    /// value that can reach the struct of the member. Types compare by
    /// namespace and name, so a field of type `other::Foo` in the ROOT struct
    /// `Foo` is not a cycle.
    pub(crate) fn of(registry: &Registry) -> Self {
        let mut holds_itself = BTreeSet::new();
        let mut others = Vec::new();
        for (name, container) in registry {
            for (member, format) in Shape::of_container(container).member_refs() {
                let targets = by_value_targets(format, registry);
                let member = (name.clone(), member.into_owned());
                if targets.contains(&name) {
                    holds_itself.insert(member);
                } else {
                    others.push((member, targets));
                }
            }
        }

        let mut members = holds_itself.clone();
        for (member, targets) in others {
            if targets
                .iter()
                .any(|target| reaches(target, &member.0, registry, &holds_itself))
            {
                members.insert(member);
            }
        }
        Self { members }
    }

    /// Whether the member `member` of the struct `container` needs
    /// `@Indirect`. Both names are in registry spelling.
    pub(crate) fn needs_wrapper(&self, container: &QualifiedTypeName, member: &str) -> bool {
        self.members
            .contains(&(container.clone(), member.to_string()))
    }
}

/// The structs of `registry` that `format` holds by value.
fn by_value_targets<'r>(format: &Format, registry: &'r Registry) -> Vec<&'r QualifiedTypeName> {
    let mut targets = Vec::new();
    collect_by_value_targets(format, registry, &mut targets);
    targets
}

fn collect_by_value_targets<'r>(
    format: &Format,
    registry: &'r Registry,
    targets: &mut Vec<&'r QualifiedTypeName>,
) {
    match format {
        Format::TypeName(name) => {
            if let Some((name, container)) = registry.get_key_value(name)
                && !matches!(container, ContainerFormat::Enum(..))
            {
                targets.push(name);
            }
        }
        Format::Option(inner) => collect_by_value_targets(inner, registry, targets),
        Format::Tuple(formats) => {
            for format in formats {
                collect_by_value_targets(format, registry, targets);
            }
        }
        _ => {}
    }
}

/// Whether the struct `from` is `to`, or holds `to` by value through its
/// members and the members of the structs that they hold. The walk does not
/// go through the members in `broken`.
fn reaches(
    from: &QualifiedTypeName,
    to: &QualifiedTypeName,
    registry: &Registry,
    broken: &BTreeSet<Member>,
) -> bool {
    let mut seen = BTreeSet::new();
    let mut pending = vec![from];
    while let Some(name) = pending.pop() {
        if name == to {
            return true;
        }
        if !seen.insert(name) {
            continue;
        }
        for (member, format) in Shape::of_container(&registry[name]).member_refs() {
            if !broken.contains(&(name.clone(), member.into_owned())) {
                pending.extend(by_value_targets(format, registry));
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::reflection::format::{Doc, EnumTagging, Named, VariantFormat};

    fn root(name: &str) -> QualifiedTypeName {
        QualifiedTypeName::root(name.to_string())
    }

    fn type_name(name: &QualifiedTypeName) -> Format {
        Format::TypeName(name.clone())
    }

    fn optional(name: &QualifiedTypeName) -> Format {
        Format::Option(Box::new(type_name(name)))
    }

    fn struct_of(fields: &[(&str, Format)]) -> ContainerFormat {
        ContainerFormat::Struct(
            fields
                .iter()
                .map(|(name, format)| Named::new(format, (*name).to_string()))
                .collect(),
            Doc::new(),
        )
    }

    /// The members that need the wrapper, as `Struct.member`.
    fn marked(registry: &Registry) -> Vec<String> {
        Indirection::of(registry)
            .members
            .into_iter()
            .map(|(name, member)| format!("{}.{member}", name.name))
            .collect()
    }

    #[test]
    fn a_struct_that_holds_itself_through_an_option() {
        let node = root("Node");
        let registry = BTreeMap::from([(
            node.clone(),
            struct_of(&[("value", Format::U32), ("next", optional(&node))]),
        )]);
        assert_eq!(marked(&registry), ["Node.next"]);
    }

    #[test]
    fn a_cycle_through_a_second_struct() {
        let (a, b) = (root("A"), root("B"));
        let registry = BTreeMap::from([
            (a.clone(), struct_of(&[("b", optional(&b))])),
            (
                b.clone(),
                struct_of(&[("id", Format::U32), ("a", type_name(&a))]),
            ),
        ]);
        assert_eq!(marked(&registry), ["A.b", "B.a"]);
    }

    #[test]
    fn a_cycle_through_three_structs() {
        let (a, b, c, d) = (root("A"), root("B"), root("C"), root("D"));
        let registry = BTreeMap::from([
            (a.clone(), struct_of(&[("b", type_name(&b))])),
            (
                b.clone(),
                struct_of(&[("c", type_name(&c)), ("d", type_name(&d))]),
            ),
            (c.clone(), struct_of(&[("a", optional(&a))])),
            (d.clone(), struct_of(&[("x", Format::U8)])),
        ]);
        assert_eq!(marked(&registry), ["A.b", "B.c", "C.a"]);
    }

    #[test]
    fn a_cycle_through_a_tuple_and_a_newtype() {
        let (p, n) = (root("P"), root("N"));
        let registry = BTreeMap::from([
            (
                p.clone(),
                ContainerFormat::TupleStruct(
                    vec![Format::U8, Format::Tuple(vec![Format::U8, optional(&n)])],
                    Doc::new(),
                ),
            ),
            (
                n.clone(),
                ContainerFormat::NewTypeStruct(Box::new(type_name(&p)), Doc::new()),
            ),
        ]);
        assert_eq!(marked(&registry), ["N.value", "P.field1"]);
    }

    #[test]
    fn an_enum_a_seq_a_map_and_a_fixed_array_break_a_cycle() {
        let (a, e) = (root("A"), root("E"));
        let variant = Named::new(
            &VariantFormat::NewType(Box::new(type_name(&a))),
            "V".to_string(),
        );
        let registry = BTreeMap::from([
            (
                a.clone(),
                struct_of(&[
                    ("e", type_name(&e)),
                    ("list", Format::Seq(Box::new(type_name(&a)))),
                    ("set", Format::Set(Box::new(type_name(&a)))),
                    (
                        "map",
                        Format::Map {
                            key: Box::new(Format::Str),
                            value: Box::new(type_name(&a)),
                        },
                    ),
                    (
                        "fixed",
                        Format::TupleArray {
                            content: Box::new(type_name(&a)),
                            size: 2,
                        },
                    ),
                ]),
            ),
            (
                e.clone(),
                ContainerFormat::Enum(
                    BTreeMap::from([(0, variant)]),
                    EnumTagging::External,
                    Doc::new(),
                ),
            ),
        ]);
        assert_eq!(marked(&registry), Vec::<String>::new());
    }

    #[test]
    fn the_same_name_in_another_namespace_is_not_a_cycle() {
        let foo = root("Foo");
        let other = QualifiedTypeName::namespaced("other".to_string(), "Foo".to_string());
        let registry = BTreeMap::from([
            (foo.clone(), struct_of(&[("other", type_name(&other))])),
            (other.clone(), struct_of(&[("x", Format::U8)])),
        ]);
        assert_eq!(marked(&registry), Vec::<String>::new());
    }

    #[test]
    fn a_type_that_is_not_in_the_registry_is_not_a_cycle() {
        let (a, elsewhere) = (root("A"), root("Elsewhere"));
        let registry = BTreeMap::from([(a.clone(), struct_of(&[("x", optional(&elsewhere))]))]);
        assert_eq!(marked(&registry), Vec::<String>::new());
    }

    #[test]
    fn a_member_that_only_leads_to_a_cycle_is_not_marked() {
        let (top, node) = (root("Top"), root("Node"));
        let registry = BTreeMap::from([
            (top.clone(), struct_of(&[("node", type_name(&node))])),
            (node.clone(), struct_of(&[("next", optional(&node))])),
        ]);
        assert_eq!(marked(&registry), ["Node.next"]);
    }

    #[test]
    fn the_query_uses_the_struct_and_the_member() {
        let (a, b) = (root("A"), root("B"));
        let registry = BTreeMap::from([
            (
                a.clone(),
                struct_of(&[("b", optional(&b)), ("n", Format::U8)]),
            ),
            (b.clone(), struct_of(&[("a", type_name(&a))])),
        ]);
        let indirection = Indirection::of(&registry);
        assert!(indirection.needs_wrapper(&a, "b"));
        assert!(!indirection.needs_wrapper(&a, "n"));
        assert!(indirection.needs_wrapper(&b, "a"));
        assert!(!indirection.needs_wrapper(&b, "b"));
    }

    #[test]
    fn a_member_that_holds_itself_breaks_the_cycles_through_it() {
        let (node, edge) = (root("Node"), root("Edge"));
        let registry = BTreeMap::from([
            (
                node.clone(),
                struct_of(&[(
                    "link",
                    Format::Tuple(vec![Format::U8, optional(&node), optional(&edge)]),
                )]),
            ),
            (
                edge.clone(),
                struct_of(&[("weight", Format::U32), ("to", type_name(&node))]),
            ),
        ]);
        assert_eq!(marked(&registry), ["Node.link"]);
    }

    #[test]
    fn a_struct_that_holds_itself_can_be_on_a_longer_cycle_too() {
        let (s, t) = (root("S"), root("T"));
        let registry = BTreeMap::from([
            (
                s.clone(),
                struct_of(&[("me", optional(&s)), ("t", type_name(&t))]),
            ),
            (t.clone(), struct_of(&[("s", type_name(&s))])),
        ]);
        assert_eq!(marked(&registry), ["S.me", "S.t", "T.s"]);
    }
}
