//! The [`TypeScript`] trait, the [`TypeCollector`] that walks a type's dependencies, automatic
//! discovery of derived types, and the implementations for the standard library's and
//! `laravel-rust`'s types.

use std::borrow::Cow;
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, LinkedList, VecDeque};
use std::marker::PhantomData;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use crate::ir::{FieldDef, Primitive, RelationsEmit, SerdeRenameRule, TypeDef, TypeDefKind, TypeRef, TypeSource};

/// Two Rust types that would be exported under the same TypeScript name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameConflict {
    /// The TypeScript name both types export.
    pub name: String,
    /// The namespace both types are in, if any.
    pub namespace: Option<String>,
    /// The Rust path of the type that was registered first, such as `app::models::User`.
    pub first: String,
    /// The Rust path of the type that was registered second, such as `app::admin::User`.
    pub second: String,
}

/// Collects the named TypeScript definitions that a set of Rust types needs.
///
/// Visiting a type registers its definition and visits the types of its fields, each once, so
/// types that refer to themselves or to each other are safe.
#[derive(Debug, Clone, Default)]
pub struct TypeCollector {
    visited: HashSet<String>,
    defs: BTreeMap<(Option<String>, String), TypeDef>,
    conflicts: Vec<NameConflict>,
}

impl TypeCollector {
    /// A collector with no definitions.
    pub fn new() -> Self {
        Self::default()
    }

    /// Record `key` as visited. Returns `true` the first time `key` is seen.
    pub fn enter(&mut self, key: &str) -> bool {
        self.visited.insert(key.to_owned())
    }

    /// Add a named definition. The first definition of a name wins, and a second Rust type with
    /// the same TypeScript name is recorded as a [conflict](Self::conflicts).
    pub fn insert(&mut self, def: TypeDef) {
        match self.defs.entry((def.namespace.clone(), def.name.clone())) {
            Entry::Vacant(entry) => {
                entry.insert(def);
            }
            Entry::Occupied(entry) => {
                let existing = entry.get();
                if existing.rust_path() != def.rust_path() {
                    let conflict = NameConflict {
                        name: def.name.clone(),
                        namespace: def.namespace.clone(),
                        first: existing.rust_path(),
                        second: def.rust_path(),
                    };
                    if !self.conflicts.contains(&conflict) {
                        self.conflicts.push(conflict);
                    }
                }
            }
        }
    }

    /// Register a type and every named type it refers to.
    pub fn register<T: TypeScript + ?Sized>(&mut self) {
        T::visit_dependencies(self);
    }

    /// Register `Paginator<T>` and `PaginationLink`, the shapes that a `paginate(..)` page
    /// serializes as.
    pub fn register_paginator(&mut self) {
        self.register_pagination_link();
        if self.enter("laravel::pagination::Paginator") {
            self.insert(builtin(
                "Paginator",
                "A page of results, with the total and the links around it, as `paginate(..)` returns.",
                vec![
                    FieldDef::new("current_page", TypeRef::primitive(Primitive::UInt64)),
                    FieldDef::new("data", TypeRef::array(TypeRef::type_param("T"))),
                    FieldDef::new("first_page_url", TypeRef::string()),
                    FieldDef::new("from", TypeRef::nullable(TypeRef::primitive(Primitive::UInt64))),
                    FieldDef::new("last_page", TypeRef::primitive(Primitive::UInt64)),
                    FieldDef::new("last_page_url", TypeRef::string()),
                    FieldDef::new("links", TypeRef::array(TypeRef::named("PaginationLink", vec![]))),
                    FieldDef::new("next_page_url", TypeRef::nullable(TypeRef::string())),
                    FieldDef::new("path", TypeRef::string()),
                    FieldDef::new("per_page", TypeRef::primitive(Primitive::UInt64)),
                    FieldDef::new("prev_page_url", TypeRef::nullable(TypeRef::string())),
                    FieldDef::new("to", TypeRef::nullable(TypeRef::primitive(Primitive::UInt64))),
                    FieldDef::new("total", TypeRef::primitive(Primitive::UInt64)),
                ],
            ));
        }
    }

    /// Register `PaginationLink`, one of a `Paginator`'s `links`.
    pub fn register_pagination_link(&mut self) {
        if self.enter("laravel::pagination::PaginationLink") {
            let mut link = builtin(
                "PaginationLink",
                "A link to a page, or to the previous or next page, in a `Paginator`'s `links`.",
                vec![
                    FieldDef::new("url", TypeRef::nullable(TypeRef::string())),
                    FieldDef::new("label", TypeRef::string()),
                    FieldDef::new("page", TypeRef::nullable(TypeRef::primitive(Primitive::UInt64))),
                    FieldDef::new("active", TypeRef::boolean()),
                ],
            );
            link.generics.clear();
            self.insert(link);
        }
    }

    /// Register `SimplePaginator<T>`, the shape that a `simple_paginate(..)` page serializes as.
    pub fn register_simple_paginator(&mut self) {
        if self.enter("laravel::pagination::SimplePaginator") {
            self.insert(builtin(
                "SimplePaginator",
                "A page of results without a total, as `simple_paginate(..)` returns.",
                vec![
                    FieldDef::new("current_page", TypeRef::primitive(Primitive::UInt64)),
                    FieldDef::new("current_page_url", TypeRef::string()),
                    FieldDef::new("data", TypeRef::array(TypeRef::type_param("T"))),
                    FieldDef::new("first_page_url", TypeRef::string()),
                    FieldDef::new("from", TypeRef::nullable(TypeRef::primitive(Primitive::UInt64))),
                    FieldDef::new("next_page_url", TypeRef::nullable(TypeRef::string())),
                    FieldDef::new("path", TypeRef::string()),
                    FieldDef::new("per_page", TypeRef::primitive(Primitive::UInt64)),
                    FieldDef::new("prev_page_url", TypeRef::nullable(TypeRef::string())),
                    FieldDef::new("to", TypeRef::nullable(TypeRef::primitive(Primitive::UInt64))),
                ],
            ));
        }
    }

    /// Register `CursorPaginator<T>`, the shape that a `cursor_paginate(..)` page serializes as.
    pub fn register_cursor_paginator(&mut self) {
        if self.enter("laravel::pagination::CursorPaginator") {
            self.insert(builtin(
                "CursorPaginator",
                "A page of results that starts after a cursor, as `cursor_paginate(..)` returns.",
                vec![
                    FieldDef::new("data", TypeRef::array(TypeRef::type_param("T"))),
                    FieldDef::new("path", TypeRef::string()),
                    FieldDef::new("per_page", TypeRef::primitive(Primitive::UInt64)),
                    FieldDef::new("next_cursor", TypeRef::nullable(TypeRef::string())),
                    FieldDef::new("next_page_url", TypeRef::nullable(TypeRef::string())),
                    FieldDef::new("prev_cursor", TypeRef::nullable(TypeRef::string())),
                    FieldDef::new("prev_page_url", TypeRef::nullable(TypeRef::string())),
                ],
            ));
        }
    }

    /// The collected definitions, keyed by namespace and name.
    pub fn defs(&self) -> &BTreeMap<(Option<String>, String), TypeDef> {
        &self.defs
    }

    /// Consume the collector, returning its definitions keyed by namespace and name.
    pub fn into_defs(self) -> BTreeMap<(Option<String>, String), TypeDef> {
        self.defs
    }

    /// The Rust types that were registered under a TypeScript name another type already had.
    pub fn conflicts(&self) -> &[NameConflict] {
        &self.conflicts
    }
}

/// One of Laravel's own generic shapes, such as `Paginator<T>`.
fn builtin(name: &str, docs: &str, fields: Vec<FieldDef>) -> TypeDef {
    TypeDef {
        name: name.to_owned(),
        rust_name: name.to_owned(),
        crate_name: "laravel".to_owned(),
        module_path: "laravel::pagination".to_owned(),
        namespace: None,
        docs: Some(docs.to_owned()),
        generics: vec!["T".to_owned()],
        kind: TypeDefKind::Struct {
            fields,
            flatten: vec![],
        },
        source: TypeSource::Builtin,
        readonly: false,
        rename_all: SerdeRenameRule::None,
        relations_emit: RelationsEmit::None,
    }
}

/// A Rust type that has a TypeScript type.
///
/// Derive it with `#[derive(TypeScript)]`. The derive follows the type's serde attributes, so the
/// TypeScript type describes the JSON that the Rust type serializes as or deserializes from.
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no TypeScript type",
    label = "`TypeScript` isn't implemented for `{Self}`",
    note = "derive `TypeScript` on `{Self}`, or write the field's TypeScript type yourself with `#[ts(type = \"..\")]`"
)]
pub trait TypeScript {
    /// How the type is written where it's used, such as `string`, `User`, or `Paginator<User>`.
    fn ts_ref() -> TypeRef;

    /// The type's own declaration, when it's a named type such as an interface.
    fn ts_def() -> Option<TypeDef> {
        None
    }

    /// Register the type's declaration, and those of every named type it refers to.
    fn visit_dependencies(collector: &mut TypeCollector) {
        if let Some(def) = Self::ts_def() {
            let key = def.rust_path();
            if collector.enter(&key) {
                collector.insert(def);
            }
        }
    }
}

/// A derived type's entry in the registry, which [`discover_crate`] reads, and which finds the
/// types that a handler's signature names.
#[doc(hidden)]
#[derive(Debug)]
pub struct TypeRegistration {
    pub crate_name: &'static str,
    pub module_path: &'static str,
    pub name: &'static str,
    /// Whether discovery registers the type. A type with `#[ts(no_register)]` is still found by
    /// its name.
    pub discover: bool,
    /// The type's name as `std::any::type_name` writes it, with a placeholder for each parameter.
    pub rust_type: fn() -> &'static str,
    /// How the type is written where it's used, with its parameters as they're declared.
    pub ts_ref: fn() -> TypeRef,
    pub register: fn(&mut TypeCollector),
}

inventory::collect!(TypeRegistration);

/// Every derived type in the binary, by its Rust path without its generic arguments, such as
/// `app::models::Post`.
pub(crate) fn registered_types() -> HashMap<&'static str, &'static TypeRegistration> {
    inventory::iter::<TypeRegistration>
        .into_iter()
        .map(|entry| {
            let name = (entry.rust_type)();
            (name.split('<').next().unwrap_or(name), entry)
        })
        .collect()
}

fn discover(collector: &mut TypeCollector, include: impl Fn(&TypeRegistration) -> bool) {
    let mut entries: Vec<&TypeRegistration> = inventory::iter::<TypeRegistration>
        .into_iter()
        .filter(|entry| entry.discover && include(entry))
        .collect();
    entries.sort_unstable_by_key(|entry| (entry.crate_name, entry.module_path, entry.name));
    for entry in entries {
        (entry.register)(collector);
    }
}

/// Register every `#[derive(TypeScript)]` type of one crate, such as `"app"`.
///
/// The name is the crate's name as Rust spells it, with underscores: `env!("CARGO_CRATE_NAME")`.
pub fn discover_crate(crate_name: &str, collector: &mut TypeCollector) {
    discover(collector, |entry| entry.crate_name == crate_name);
}

/// Register every `#[derive(TypeScript)]` type of the given crates.
pub fn discover_crates<S: AsRef<str>>(crate_names: &[S], collector: &mut TypeCollector) {
    let names: HashSet<&str> = crate_names.iter().map(AsRef::as_ref).collect();
    discover(collector, |entry| names.contains(entry.crate_name));
}

/// Register every `#[derive(TypeScript)]` type of every crate in the binary.
pub fn discover_all(collector: &mut TypeCollector) {
    discover(collector, |_| true);
}

// ---------------------------------------------------------------------------
// The standard library
// ---------------------------------------------------------------------------

/// Implements `TypeScript` for types that are one of TypeScript's own, and writes the function
/// `$names`, which returns each type's name as `std::any::type_name` writes it.
macro_rules! impl_primitive {
    ($names:ident: $($ty:ty => $primitive:ident),* $(,)?) => {
        $(
            impl TypeScript for $ty {
                fn ts_ref() -> TypeRef {
                    TypeRef::primitive(Primitive::$primitive)
                }
            }
        )*

        pub(crate) fn $names() -> Vec<(&'static str, Primitive)> {
            vec![$((std::any::type_name::<$ty>(), Primitive::$primitive)),*]
        }
    };
}

impl_primitive!(
    std_primitives:
    bool => Boolean,
    i8 => Number,
    i16 => Number,
    i32 => Number,
    i64 => Int64,
    isize => Int64,
    i128 => Int128,
    u8 => Number,
    u16 => Number,
    u32 => Number,
    u64 => UInt64,
    usize => UInt64,
    u128 => UInt128,
    f32 => Number,
    f64 => Number,
    char => String,
    str => String,
    String => String,
    () => Null,
    IpAddr => String,
    Ipv4Addr => String,
    Ipv6Addr => String,
    SocketAddr => String,
    SocketAddrV4 => String,
    SocketAddrV6 => String,
    PathBuf => String,
    std::path::Path => String,
    std::num::NonZeroI8 => Number,
    std::num::NonZeroI16 => Number,
    std::num::NonZeroI32 => Number,
    std::num::NonZeroI64 => Int64,
    std::num::NonZeroU8 => Number,
    std::num::NonZeroU16 => Number,
    std::num::NonZeroU32 => Number,
    std::num::NonZeroU64 => UInt64,
    std::num::NonZeroUsize => UInt64,
);

impl TypeScript for Duration {
    fn ts_ref() -> TypeRef {
        TypeRef::object(vec![
            FieldDef::new("secs", TypeRef::primitive(Primitive::UInt64)),
            FieldDef::new("nanos", TypeRef::number()),
        ])
    }
}

impl TypeScript for SystemTime {
    fn ts_ref() -> TypeRef {
        TypeRef::object(vec![
            FieldDef::new("secs_since_epoch", TypeRef::primitive(Primitive::UInt64)),
            FieldDef::new("nanos_since_epoch", TypeRef::number()),
        ])
    }
}

/// A wrapper that serializes as the type it holds.
macro_rules! impl_transparent {
    ($($(#[$attribute:meta])* [$($generics:tt)*] $ty:ty => $inner:ty),* $(,)?) => {
        $(
            $(#[$attribute])*
            impl<$($generics)*> TypeScript for $ty {
                fn ts_ref() -> TypeRef {
                    <$inner as TypeScript>::ts_ref()
                }

                fn visit_dependencies(collector: &mut TypeCollector) {
                    <$inner as TypeScript>::visit_dependencies(collector);
                }
            }
        )*
    };
}

impl_transparent!(
    [T: TypeScript + ?Sized] &T => T,
    [T: TypeScript + ?Sized] &mut T => T,
    [T: TypeScript + ?Sized] Box<T> => T,
    [T: TypeScript + ?Sized] Arc<T> => T,
    [T: TypeScript + ?Sized] Rc<T> => T,
    [T: TypeScript + ToOwned + ?Sized] Cow<'_, T> => T,
    [T: TypeScript] std::cell::Cell<T> => T,
    [T: TypeScript] std::cell::RefCell<T> => T,
    [T: TypeScript] std::sync::Mutex<T> => T,
    [T: TypeScript] std::sync::RwLock<T> => T,
);

impl<T: ?Sized> TypeScript for PhantomData<T> {
    fn ts_ref() -> TypeRef {
        TypeRef::null()
    }
}

impl<T: TypeScript> TypeScript for Option<T> {
    fn ts_ref() -> TypeRef {
        TypeRef::nullable(T::ts_ref())
    }

    fn visit_dependencies(collector: &mut TypeCollector) {
        T::visit_dependencies(collector);
    }
}

/// A sequence, which serializes as a JSON array.
macro_rules! impl_list {
    ($([$($generics:tt)*] $ty:ty),* $(,)?) => {
        $(
            impl<$($generics)*> TypeScript for $ty {
                fn ts_ref() -> TypeRef {
                    TypeRef::array(T::ts_ref())
                }

                fn visit_dependencies(collector: &mut TypeCollector) {
                    T::visit_dependencies(collector);
                }
            }
        )*
    };
}

impl_list!(
    [T: TypeScript] [T],
    [T: TypeScript] Vec<T>,
    [T: TypeScript] VecDeque<T>,
    [T: TypeScript] LinkedList<T>,
    [T: TypeScript, S] HashSet<T, S>,
    [T: TypeScript] BTreeSet<T>,
);

/// A short array is a tuple of its length, and a long one is a list.
pub(crate) fn array_type(element: TypeRef, length: usize) -> TypeRef {
    if length <= 8 {
        TypeRef::tuple(vec![element; length])
    } else {
        TypeRef::array(element)
    }
}

impl<T: TypeScript, const N: usize> TypeScript for [T; N] {
    fn ts_ref() -> TypeRef {
        array_type(T::ts_ref(), N)
    }

    fn visit_dependencies(collector: &mut TypeCollector) {
        T::visit_dependencies(collector);
    }
}

impl<K: TypeScript, V: TypeScript, S> TypeScript for HashMap<K, V, S> {
    fn ts_ref() -> TypeRef {
        map_type(K::ts_ref(), V::ts_ref())
    }

    fn visit_dependencies(collector: &mut TypeCollector) {
        K::visit_dependencies(collector);
        V::visit_dependencies(collector);
    }
}

impl<K: TypeScript, V: TypeScript> TypeScript for BTreeMap<K, V> {
    fn ts_ref() -> TypeRef {
        map_type(K::ts_ref(), V::ts_ref())
    }

    fn visit_dependencies(collector: &mut TypeCollector) {
        K::visit_dependencies(collector);
        V::visit_dependencies(collector);
    }
}

/// A map serializes as a JSON object, whose keys are strings.
///
/// A 64-bit integer key is a `string`, because it can't be a `bigint` and may not fit a `number`.
/// A map keyed by a named type, such as an enum, is a `Partial<Record<K, V>>`, because it rarely
/// holds a value for every key.
pub(crate) fn map_type(key: TypeRef, value: TypeRef) -> TypeRef {
    match key {
        TypeRef::Primitive {
            primitive: Primitive::Int64 | Primitive::UInt64 | Primitive::Int128 | Primitive::UInt128,
        } => TypeRef::record(TypeRef::string(), value),
        key @ TypeRef::Primitive { .. } => TypeRef::record(key, value),
        key => TypeRef::partial_record(key, value),
    }
}

macro_rules! impl_tuples {
    ($($($name:ident),+);* $(;)?) => {
        $(
            impl<$($name: TypeScript),+> TypeScript for ($($name,)+) {
                fn ts_ref() -> TypeRef {
                    TypeRef::tuple(vec![$($name::ts_ref()),+])
                }

                fn visit_dependencies(collector: &mut TypeCollector) {
                    $($name::visit_dependencies(collector);)+
                }
            }
        )*
    };
}

impl_tuples!(
    A;
    A, B;
    A, B, C;
    A, B, C, D;
    A, B, C, D, E;
    A, B, C, D, E, F;
    A, B, C, D, E, F, G;
    A, B, C, D, E, F, G, H;
);

// ---------------------------------------------------------------------------
// serde_json
// ---------------------------------------------------------------------------

impl TypeScript for serde_json::Value {
    fn ts_ref() -> TypeRef {
        TypeRef::unknown()
    }
}

impl TypeScript for serde_json::Number {
    fn ts_ref() -> TypeRef {
        TypeRef::number()
    }
}

impl TypeScript for serde_json::Map<String, serde_json::Value> {
    fn ts_ref() -> TypeRef {
        TypeRef::record(TypeRef::string(), TypeRef::unknown())
    }
}

// ---------------------------------------------------------------------------
// Laravel
// ---------------------------------------------------------------------------

#[cfg(feature = "laravel")]
pub(crate) mod laravel_impls {
    use super::*;

    // Dates, decimals, and identifiers all serialize as strings.
    impl_primitive!(
        laravel_primitives:
        laravel::time::Timestamp => String,
        laravel::time::ZonedDateTime => String,
        laravel::time::civil::Date => String,
        laravel::time::civil::Time => String,
        laravel::time::civil::DateTime => String,
        laravel::time::Span => String,
        laravel::time::SignedDuration => String,
        laravel::numeric::Decimal => String,
        laravel::str::Uuid => String,
        laravel::str::Ulid => String,
        laravel::hash::Password => String,
        laravel::http::UploadedFile => File,
    );

    impl_transparent!(
        /// A field that a request may leave out. The derive also marks the field optional.
        [T: TypeScript] laravel::validation::Sometimes<T> => T,
    );

    impl<T: TypeScript> TypeScript for laravel::pagination::Paginator<T> {
        fn ts_ref() -> TypeRef {
            TypeRef::named("Paginator", vec![T::ts_ref()])
        }

        fn visit_dependencies(collector: &mut TypeCollector) {
            collector.register_paginator();
            T::visit_dependencies(collector);
        }
    }

    impl<T: TypeScript> TypeScript for laravel::pagination::SimplePaginator<T> {
        fn ts_ref() -> TypeRef {
            TypeRef::named("SimplePaginator", vec![T::ts_ref()])
        }

        fn visit_dependencies(collector: &mut TypeCollector) {
            collector.register_simple_paginator();
            T::visit_dependencies(collector);
        }
    }
}
