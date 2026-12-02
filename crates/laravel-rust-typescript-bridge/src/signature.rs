//! What a handler takes and answers with, read from its signature.
//!
//! A handler is an async function, and Rust knows the type of each of its arguments and of what
//! it returns. [`typed`] records those types' names as a route is registered. A
//! [`Bridge`](crate::Bridge) later finds the TypeScript type of each: the input that a `Valid<T>`
//! validates, the query string that a `Query<T>` reads, and the JSON that a `Json<T>` answers
//! with.

use std::any::type_name;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::sync::{Mutex, PoisonError};

use crate::ir::{Primitive, RouteResponse, RouteSignature, TypeRef};
use crate::ts_trait::{TypeCollector, TypeRegistration, TypeScript, array_type, map_type, registered_types};

// ---------------------------------------------------------------------------
// Recording signatures
// ---------------------------------------------------------------------------

/// The types of a handler's signature, by the names that [`std::any::type_name`] gives them.
///
/// ```
/// use laravel_rust_typescript_bridge::HandlerSignature;
///
/// async fn add(left: u8, right: u8) -> u16 {
///     u16::from(left) + u16::from(right)
/// }
///
/// let signature = HandlerSignature::of(&add);
///
/// assert_eq!(signature.arguments, ["u8", "u8"]);
/// assert_eq!(signature.output, "u16");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandlerSignature {
    /// The handler's path, such as `app::http::handlers::posts::show`.
    pub handler: &'static str,
    /// The type of each argument, in order.
    pub arguments: Vec<&'static str>,
    /// The type that the handler returns, once it's awaited. A handler that returns
    /// `impl IntoResponse` has the type that it really returns.
    pub output: &'static str,
}

impl HandlerSignature {
    /// The signature of an async function or closure.
    pub fn of<H, Arguments>(_handler: &H) -> Self
    where
        H: TypedHandler<Arguments>,
    {
        H::signature()
    }
}

/// An async function or closure whose signature the bridge can read: every one with up to
/// sixteen arguments.
#[diagnostic::on_unimplemented(
    message = "the bridge can't read the signature of `{Self}`",
    label = "not an async function",
    note = "`typed` takes a handler: an async function or closure with up to sixteen arguments"
)]
pub trait TypedHandler<Arguments> {
    /// The handler's signature.
    fn signature() -> HandlerSignature;
}

macro_rules! typed_handler {
    ($($argument:ident),*) => {
        impl<F, Fut, $($argument),*> TypedHandler<($($argument,)*)> for F
        where
            F: FnOnce($($argument),*) -> Fut,
            Fut: Future,
        {
            fn signature() -> HandlerSignature {
                HandlerSignature {
                    handler: type_name::<F>(),
                    arguments: vec![$(type_name::<$argument>()),*],
                    output: type_name::<Fut::Output>(),
                }
            }
        }
    };
}

typed_handler!();
typed_handler!(A1);
typed_handler!(A1, A2);
typed_handler!(A1, A2, A3);
typed_handler!(A1, A2, A3, A4);
typed_handler!(A1, A2, A3, A4, A5);
typed_handler!(A1, A2, A3, A4, A5, A6);
typed_handler!(A1, A2, A3, A4, A5, A6, A7);
typed_handler!(A1, A2, A3, A4, A5, A6, A7, A8);
typed_handler!(A1, A2, A3, A4, A5, A6, A7, A8, A9);
typed_handler!(A1, A2, A3, A4, A5, A6, A7, A8, A9, A10);
typed_handler!(A1, A2, A3, A4, A5, A6, A7, A8, A9, A10, A11);
typed_handler!(A1, A2, A3, A4, A5, A6, A7, A8, A9, A10, A11, A12);
typed_handler!(A1, A2, A3, A4, A5, A6, A7, A8, A9, A10, A11, A12, A13);
typed_handler!(A1, A2, A3, A4, A5, A6, A7, A8, A9, A10, A11, A12, A13, A14);
typed_handler!(A1, A2, A3, A4, A5, A6, A7, A8, A9, A10, A11, A12, A13, A14, A15);
typed_handler!(A1, A2, A3, A4, A5, A6, A7, A8, A9, A10, A11, A12, A13, A14, A15, A16);

/// Reads a handler's signature.
type Read = fn() -> HandlerSignature;

/// The handlers whose signatures are known, by their paths. A route names its handler by the same
/// path, which is how a bridge finds the route's signature.
///
/// Only the function that reads a signature is kept, so recording costs an application nothing
/// worth measuring as it starts.
static RECORDED: Mutex<BTreeMap<&'static str, Read>> = Mutex::new(BTreeMap::new());

fn record<H, Arguments>()
where
    H: TypedHandler<Arguments>,
{
    RECORDED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(type_name::<H>(), H::signature);
}

/// The signature of the handler with this path, when it was recorded.
pub(crate) fn recorded(handler: &str) -> Option<HandlerSignature> {
    let signature = *RECORDED.lock().unwrap_or_else(PoisonError::into_inner).get(handler)?;
    Some(signature())
}

/// Record a handler's signature, so its route is exported with the types of its input and of its
/// response. It returns the handler as it is.
///
/// The [`#[typed]`](macro@crate::typed) attribute does this for every handler that a function
/// registers. Call `typed` yourself for one handler, or where the attribute doesn't reach:
///
/// ```
/// use laravel::routing::Router;
/// use laravel_rust_typescript_bridge::typed;
/// # async fn show() {}
///
/// fn routes(route: &mut Router) {
///     route.get("/health", typed(show));
/// }
/// ```
pub fn typed<H, Arguments>(handler: H) -> H
where
    H: TypedHandler<Arguments>,
{
    record::<H, Arguments>();
    handler
}

/// What the `#[typed]` attribute's expansion calls.
#[doc(hidden)]
pub mod __private {
    use super::{TypedHandler, record};

    /// Holds a value that may be a handler.
    #[derive(Debug)]
    pub struct Probe<'a, T: ?Sized>(pub &'a T);

    /// Records a handler. Method resolution finds this before [`NoteOther`], which takes one more
    /// reference, so it's chosen whenever the value is a handler.
    pub trait NoteHandler<Arguments> {
        fn __note(&self);
    }

    impl<H, Arguments> NoteHandler<Arguments> for Probe<'_, H>
    where
        H: TypedHandler<Arguments>,
    {
        fn __note(&self) {
            record::<H, Arguments>();
        }
    }

    /// Leaves anything else alone: a middleware, a string, or a function that isn't async.
    pub trait NoteOther {
        fn __note(&self);
    }

    impl<T: ?Sized> NoteOther for &Probe<'_, T> {
        fn __note(&self) {}
    }

    /// Stands for an action that a resource's module doesn't have.
    #[derive(Debug)]
    pub struct Missing;
}

/// Record a value's signature when it's a handler.
#[doc(hidden)]
#[macro_export]
macro_rules! __note {
    ($handler:expr) => {{
        #[allow(unused_imports)]
        use $crate::__private::{NoteHandler as _, NoteOther as _};
        (&$crate::__private::Probe(&$handler)).__note();
    }};
}

/// Record a value's signature when it's a handler, and evaluate to the value.
#[doc(hidden)]
#[macro_export]
macro_rules! __typed {
    ($handler:expr) => {{
        $crate::__note!($handler);
        $handler
    }};
}

/// Record the signatures of the handlers that `resource!` finds in a module: those named after
/// the actions. A glob import hides the constant of each action that the module has, which is how
/// `resource!` itself finds them.
#[doc(hidden)]
#[macro_export]
macro_rules! __note_resource {
    ($($module:tt)+) => {{
        #[allow(non_upper_case_globals, dead_code)]
        const index: $crate::__private::Missing = $crate::__private::Missing;
        #[allow(non_upper_case_globals, dead_code)]
        const create: $crate::__private::Missing = $crate::__private::Missing;
        #[allow(non_upper_case_globals, dead_code)]
        const store: $crate::__private::Missing = $crate::__private::Missing;
        #[allow(non_upper_case_globals, dead_code)]
        const show: $crate::__private::Missing = $crate::__private::Missing;
        #[allow(non_upper_case_globals, dead_code)]
        const edit: $crate::__private::Missing = $crate::__private::Missing;
        #[allow(non_upper_case_globals, dead_code)]
        const update: $crate::__private::Missing = $crate::__private::Missing;
        #[allow(non_upper_case_globals, dead_code)]
        const destroy: $crate::__private::Missing = $crate::__private::Missing;
        {
            #[allow(unused_imports)]
            use $($module)+::*;
            $crate::__note!(index);
            $crate::__note!(create);
            $crate::__note!(store);
            $crate::__note!(show);
            $crate::__note!(edit);
            $crate::__note!(update);
            $crate::__note!(destroy);
        }
    }};
}

// ---------------------------------------------------------------------------
// Reading type names
// ---------------------------------------------------------------------------

/// A type, read from the name that [`std::any::type_name`] gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RustType {
    /// A type with a path, and its arguments: `alloc::vec::Vec<u8>`.
    Path {
        /// The path without the arguments.
        path: String,
        /// The generic arguments.
        arguments: Vec<RustType>,
    },
    /// `&T` or `&mut T`.
    Reference(Box<RustType>),
    /// `(A, B)`, or `()`.
    Tuple(Vec<RustType>),
    /// `[T; N]`, or `[T]` without a length.
    Array {
        /// The type of each element.
        element: Box<RustType>,
        /// The array's length, which a slice doesn't have.
        length: Option<usize>,
    },
    /// A type that the bridge doesn't read into, such as `dyn Trait` or a function pointer.
    Other(String),
}

impl RustType {
    /// Read a type's name. A name that the bridge can't read is [`RustType::Other`], never an
    /// error: the name's format isn't one that Rust promises to keep.
    pub(crate) fn parse(name: &str) -> Self {
        let mut parser = Parser { rest: name };
        let ty = parser.ty();
        if parser.rest.trim().is_empty() {
            ty
        } else {
            Self::Other(name.to_owned())
        }
    }
}

/// Writes the type as Rust names it, without the lifetimes.
impl fmt::Display for RustType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let list = |f: &mut fmt::Formatter<'_>, types: &[Self]| {
            for (index, ty) in types.iter().enumerate() {
                if index > 0 {
                    f.write_str(", ")?;
                }
                write!(f, "{ty}")?;
            }
            Ok(())
        };

        match self {
            Self::Path { path, arguments } => {
                f.write_str(path)?;
                if !arguments.is_empty() {
                    f.write_str("<")?;
                    list(f, arguments)?;
                    f.write_str(">")?;
                }
                Ok(())
            }
            Self::Reference(inner) => write!(f, "&{inner}"),
            Self::Tuple(elements) => {
                f.write_str("(")?;
                list(f, elements)?;
                f.write_str(if elements.len() == 1 { ",)" } else { ")" })
            }
            Self::Array {
                element,
                length: Some(length),
            } => write!(f, "[{element}; {length}]"),
            Self::Array { element, length: None } => write!(f, "[{element}]"),
            Self::Other(text) => f.write_str(text),
        }
    }
}

struct Parser<'a> {
    rest: &'a str,
}

impl Parser<'_> {
    /// What starts a type that the bridge doesn't read into.
    const OPAQUE: [&'static str; 10] = [
        "dyn ", "impl ", "fn(", "unsafe ", "extern ", "for<", "*const ", "*mut ", "!", "<",
    ];

    fn eat(&mut self, prefix: &str) -> bool {
        match self.rest.strip_prefix(prefix) {
            Some(rest) => {
                self.rest = rest;
                true
            }
            None => false,
        }
    }

    fn ty(&mut self) -> RustType {
        self.rest = self.rest.trim_start();

        if self.eat("&") {
            // A lifetime, though `type_name` leaves them out today.
            if self.rest.starts_with('\'') {
                self.rest = self.rest.split_once(' ').map_or("", |(_, rest)| rest);
            }
            self.eat("mut ");
            return RustType::Reference(Box::new(self.ty()));
        }
        if self.eat("(") {
            return RustType::Tuple(self.list(")"));
        }
        if self.eat("[") {
            let element = Box::new(self.ty());
            self.rest = self.rest.trim_start();
            let length = if self.eat(";") {
                let end = self.rest.find(']').unwrap_or(self.rest.len());
                let length = self.rest[..end].trim().parse().ok();
                self.rest = &self.rest[end..];
                // A length that isn't a number is one the bridge can't read.
                match length {
                    Some(length) => Some(length),
                    None => return RustType::Other(format!("[{element}; _]")),
                }
            } else {
                None
            };
            self.eat("]");
            return RustType::Array { element, length };
        }
        if Self::OPAQUE.iter().any(|prefix| self.rest.starts_with(prefix)) {
            return RustType::Other(self.opaque());
        }

        let end = self
            .rest
            .find(['<', ',', '>', ')', ']', ';', ' '])
            .unwrap_or(self.rest.len());
        let path = self.rest[..end].to_owned();
        self.rest = &self.rest[end..];
        let arguments = if self.eat("<") { self.list(">") } else { Vec::new() };

        // A path that goes on after its arguments names something inside a generic item, such as
        // a closure in a generic function.
        if self.rest.starts_with("::") {
            let rest = self.opaque();
            return RustType::Other(format!("{}{rest}", RustType::Path { path, arguments }));
        }

        RustType::Path { path, arguments }
    }

    /// The types up to `close`, which is consumed too. Lifetimes among them, which Rust writes as
    /// `'_`, are left out.
    fn list(&mut self, close: &str) -> Vec<RustType> {
        let mut types = Vec::new();
        loop {
            self.rest = self.rest.trim_start();
            if self.rest.is_empty() || self.eat(close) {
                return types;
            }
            if self.rest.starts_with('\'') {
                let end = self.rest.find([',', '>', ')']).unwrap_or(self.rest.len());
                self.rest = &self.rest[end..];
                self.eat(",");
                continue;
            }
            let before = self.rest.len();
            types.push(self.ty());
            self.rest = self.rest.trim_start();
            if !self.eat(",") && self.rest.len() == before {
                // Nothing was read, so this isn't a list that the bridge knows how to read.
                self.rest = "\0";
                return types;
            }
        }
    }

    /// The text of the type that starts here, which may hold brackets of its own.
    fn opaque(&mut self) -> String {
        let bytes = self.rest.as_bytes();
        let mut depth = 0usize;
        let mut end = bytes.len();
        let mut index = 0;
        while index < bytes.len() {
            match bytes[index] {
                // The arrow of a function's return type isn't a closing bracket.
                b'-' if bytes.get(index + 1) == Some(&b'>') => index += 1,
                b'<' | b'(' | b'[' => depth += 1,
                b'>' | b')' | b']' if depth > 0 => depth -= 1,
                b'>' | b')' | b']' | b',' | b';' if depth == 0 => {
                    end = index;
                    break;
                }
                _ => {}
            }
            index += 1;
        }

        let text = self.rest[..end].trim_end().to_owned();
        self.rest = &self.rest[end..];
        text
    }
}

/// A type's name without its generic arguments, as [`std::any::type_name`] writes it.
fn base<T: ?Sized>() -> &'static str {
    let name = type_name::<T>();
    name.split('<').next().unwrap_or(name)
}

/// The name of a type of the framework or of Axum, which the framework is built on: the last
/// segment of its path. The modules between may move from one release to the next.
fn framework_type(path: &str) -> Option<&str> {
    let (root, rest) = path.split_once("::")?;
    matches!(root, "laravel" | "axum").then(|| rest.rsplit("::").next().unwrap_or(rest))
}

// ---------------------------------------------------------------------------
// From Rust's types to TypeScript's
// ---------------------------------------------------------------------------

/// How a generic type of the standard library is written in TypeScript.
#[derive(Debug, Clone, Copy)]
enum Shape {
    /// As its argument: `Box<T>` is `T`.
    Same,
    /// As a list of its argument: `Vec<T>` is `T[]`.
    List,
    /// As its argument or `null`: `Option<T>` is `T | null`.
    Nullable,
    /// As a record of its two arguments.
    Map,
}

/// Reads handlers' signatures into the TypeScript types of what the handlers take and answer
/// with, adding each type's declaration to a collector.
pub(crate) struct SignatureReader<'a> {
    collector: &'a mut TypeCollector,
    /// The derived types, by path.
    derived: HashMap<&'static str, &'static TypeRegistration>,
    /// The types that are written the same wherever they are, by name.
    leaves: HashMap<&'static str, TypeRef>,
    /// The standard library's generic types, by path.
    shapes: HashMap<&'static str, Shape>,
    /// The Rust types that a signature named, and that have no TypeScript type.
    unresolved: BTreeSet<String>,
}

impl<'a> SignatureReader<'a> {
    pub(crate) fn new(collector: &'a mut TypeCollector) -> Self {
        use std::borrow::Cow;
        use std::cell::{Cell, RefCell};
        use std::collections::{HashSet, LinkedList, VecDeque};
        use std::rc::Rc;
        use std::sync::{Arc, RwLock};

        let mut leaves: HashMap<&'static str, TypeRef> = crate::ts_trait::std_primitives()
            .into_iter()
            .map(|(name, primitive)| (name, TypeRef::primitive(primitive)))
            .collect();
        #[cfg(feature = "laravel")]
        leaves.extend(
            crate::ts_trait::laravel_impls::laravel_primitives()
                .into_iter()
                .map(|(name, primitive)| (name, TypeRef::primitive(primitive))),
        );
        leaves.extend([
            leaf::<std::time::Duration>(),
            leaf::<std::time::SystemTime>(),
            leaf::<serde_json::Value>(),
            leaf::<serde_json::Number>(),
            leaf::<serde_json::Map<String, serde_json::Value>>(),
        ]);

        let shapes = HashMap::from([
            (base::<Option<()>>(), Shape::Nullable),
            (base::<Vec<()>>(), Shape::List),
            (base::<VecDeque<()>>(), Shape::List),
            (base::<LinkedList<()>>(), Shape::List),
            (base::<HashSet<()>>(), Shape::List),
            (base::<BTreeSet<()>>(), Shape::List),
            (base::<Box<()>>(), Shape::Same),
            (base::<Arc<()>>(), Shape::Same),
            (base::<Rc<()>>(), Shape::Same),
            (base::<Cow<'static, str>>(), Shape::Same),
            (base::<Cell<()>>(), Shape::Same),
            (base::<RefCell<()>>(), Shape::Same),
            (base::<Mutex<()>>(), Shape::Same),
            (base::<RwLock<()>>(), Shape::Same),
            (base::<HashMap<(), ()>>(), Shape::Map),
            (base::<BTreeMap<(), ()>>(), Shape::Map),
        ]);

        Self {
            collector,
            derived: registered_types(),
            leaves,
            shapes,
            unresolved: BTreeSet::new(),
        }
    }

    /// The Rust types that the signatures read so far named, and that have no TypeScript type.
    pub(crate) fn into_unresolved(self) -> BTreeSet<String> {
        self.unresolved
    }

    /// What a handler takes and answers with.
    pub(crate) fn read(&mut self, signature: &HandlerSignature) -> RouteSignature {
        let mut route = RouteSignature::default();

        for argument in &signature.arguments {
            let RustType::Path { path, arguments } = RustType::parse(argument) else {
                continue;
            };
            let [inner] = &arguments[..] else {
                continue;
            };
            match framework_type(&path) {
                Some("Valid" | "ValidRequest" | "Json" | "Form") => route.input = Some(self.resolve(inner)),
                Some("Query") => route.query = Some(self.resolve(inner)),
                _ => {}
            }
        }
        route.response = self.response(&RustType::parse(signature.output));

        route
    }

    /// What a handler's return type answers with.
    fn response(&mut self, ty: &RustType) -> RouteResponse {
        match ty {
            RustType::Reference(inner) => self.response(inner),
            // The last part of a tuple is the response's body, after a status and headers.
            RustType::Tuple(parts) => parts.last().map_or(RouteResponse::Empty, |body| self.response(body)),
            RustType::Path { path, arguments } => {
                if path == base::<Result<(), ()>>() {
                    return arguments.first().map_or(RouteResponse::Unknown, |ok| self.response(ok));
                }
                if path == base::<String>() || path == base::<str>() {
                    return RouteResponse::Text;
                }
                if path == base::<std::borrow::Cow<'static, str>>() {
                    return arguments
                        .first()
                        .map_or(RouteResponse::Unknown, |inner| self.response(inner));
                }

                match (framework_type(path), &arguments[..]) {
                    (Some("Json" | "Created"), [body]) => RouteResponse::Json { ty: self.resolve(body) },
                    (Some("NoContent"), []) => RouteResponse::Empty,
                    (Some("Page"), []) if path.contains("::inertia::") => RouteResponse::Page,
                    (Some("Redirect"), []) => RouteResponse::Redirect,
                    (Some("View" | "Html"), _) => RouteResponse::Html,
                    (Some(_), _) => RouteResponse::Unknown,
                    // A status alone has no body.
                    (None, []) if path == "http::status::StatusCode" => RouteResponse::Empty,
                    // A type of the application's own that is a response serializes as itself.
                    (None, _) if self.derived.contains_key(path.as_str()) => {
                        RouteResponse::Json { ty: self.resolve(ty) }
                    }
                    (None, _) => RouteResponse::Unknown,
                }
            }
            RustType::Array { .. } | RustType::Other(_) => RouteResponse::Unknown,
        }
    }

    /// The TypeScript type of a Rust type. A part that has none is `unknown`.
    pub(crate) fn resolve(&mut self, ty: &RustType) -> TypeRef {
        if let Some(leaf) = self.leaves.get(ty.to_string().as_str()) {
            return leaf.clone();
        }

        match ty {
            RustType::Reference(inner) => self.resolve(inner),
            RustType::Tuple(elements) => TypeRef::tuple(elements.iter().map(|element| self.resolve(element)).collect()),
            RustType::Array {
                element,
                length: Some(length),
            } => array_type(self.resolve(element), *length),
            RustType::Array { element, length: None } => TypeRef::array(self.resolve(element)),
            RustType::Path { path, arguments } => self.resolve_path(path, arguments),
            RustType::Other(_) => TypeRef::unknown(),
        }
    }

    fn resolve_path(&mut self, path: &str, arguments: &[RustType]) -> TypeRef {
        if let Some(shape) = self.shapes.get(path).copied() {
            // An allocator or a hasher may follow the arguments that matter.
            return match (shape, arguments) {
                (Shape::Same, [inner, ..]) => self.resolve(inner),
                (Shape::List, [element, ..]) => TypeRef::array(self.resolve(element)),
                (Shape::Nullable, [inner]) => TypeRef::nullable(self.resolve(inner)),
                (Shape::Map, [key, value, ..]) => map_type(self.resolve(key), self.resolve(value)),
                _ => TypeRef::unknown(),
            };
        }

        // The framework's own types, which are named rather than imported: some exist only with
        // a database driver.
        match (framework_type(path), arguments) {
            (Some("Sometimes" | "Json"), [inner]) => return self.resolve(inner),
            (Some(name @ ("Paginator" | "SimplePaginator" | "CursorPaginator")), [item]) => {
                match name {
                    "Paginator" => self.collector.register_paginator(),
                    "SimplePaginator" => self.collector.register_simple_paginator(),
                    _ => self.collector.register_cursor_paginator(),
                }
                return TypeRef::named(name, vec![self.resolve(item)]);
            }
            _ => {}
        }

        let Some(registration) = self.derived.get(path).copied() else {
            self.unresolved.insert(path.to_owned());
            return TypeRef::unknown();
        };
        (registration.register)(self.collector);
        let arguments: Vec<TypeRef> = arguments.iter().map(|argument| self.resolve(argument)).collect();

        match (registration.ts_ref)() {
            TypeRef::Named {
                name,
                namespace,
                generics,
            } => TypeRef::Named {
                name,
                namespace,
                // A parameter that the name doesn't show, such as a constant, isn't known.
                generics: if generics.len() == arguments.len() {
                    arguments
                } else {
                    vec![TypeRef::unknown(); generics.len()]
                },
            },
            other => other,
        }
    }
}

/// A type that's written the same wherever it is, by its name.
fn leaf<T: TypeScript + ?Sized>() -> (&'static str, TypeRef) {
    (type_name::<T>(), T::ts_ref())
}

/// Whether a type is `unknown`, which says nothing about what a route takes.
pub(crate) fn is_unknown(ty: &TypeRef) -> bool {
    matches!(
        ty,
        TypeRef::Primitive {
            primitive: Primitive::Unknown
        }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(path: &str, arguments: Vec<RustType>) -> RustType {
        RustType::Path {
            path: path.to_owned(),
            arguments,
        }
    }

    #[test]
    fn a_types_name_is_read_as_rust_writes_it() {
        assert_eq!(RustType::parse("u8"), path("u8", vec![]));
        assert_eq!(
            RustType::parse("alloc::vec::Vec<app::models::Post>"),
            path("alloc::vec::Vec", vec![path("app::models::Post", vec![])]),
        );
        assert_eq!(
            RustType::parse("core::result::Result<laravel::http::json::Json<app::Post>, laravel::error::Error>"),
            path(
                "core::result::Result",
                vec![
                    path("laravel::http::json::Json", vec![path("app::Post", vec![])]),
                    path("laravel::error::Error", vec![]),
                ],
            ),
        );
        assert_eq!(
            RustType::parse("alloc::borrow::Cow<'_, str>"),
            path("alloc::borrow::Cow", vec![path("str", vec![])]),
        );
        assert_eq!(RustType::parse("app::View<'_>"), path("app::View", vec![]));
        assert_eq!(
            RustType::parse("&'static mut u8"),
            RustType::Reference(Box::new(path("u8", vec![]))),
        );
        assert_eq!(RustType::parse("()"), RustType::Tuple(vec![]));
        assert_eq!(
            RustType::parse("(http::status::StatusCode, &str)"),
            RustType::Tuple(vec![
                path("http::status::StatusCode", vec![]),
                RustType::Reference(Box::new(path("str", vec![]))),
            ]),
        );
        assert_eq!(
            RustType::parse("[u8; 4]"),
            RustType::Array {
                element: Box::new(path("u8", vec![])),
                length: Some(4),
            },
        );
        assert_eq!(
            RustType::parse("&[app::Post]"),
            RustType::Reference(Box::new(RustType::Array {
                element: Box::new(path("app::Post", vec![])),
                length: None,
            })),
        );
    }

    #[test]
    fn a_name_the_bridge_cant_read_is_kept_as_it_is() {
        for name in [
            "dyn core::error::Error + core::marker::Send",
            "fn(u8) -> alloc::vec::Vec<u8>",
            "app::routes::list<app::Post>::{{closure}}",
            "<app::Posts as app::Resource>::Output",
            "*const u8",
            "!",
        ] {
            assert_eq!(RustType::parse(name), RustType::Other(name.to_owned()), "{name}");
        }

        // Text after a type's end means the whole name isn't one the bridge reads.
        assert_eq!(RustType::parse("u8, u8"), RustType::Other("u8, u8".to_owned()));
        assert_eq!(RustType::parse("(u8>"), RustType::Other("(u8>".to_owned()));

        // An unreadable type inside a readable one stays inside it.
        assert_eq!(
            RustType::parse("(alloc::boxed::Box<dyn Fn(u8) -> u8>, u8)"),
            RustType::Tuple(vec![
                path(
                    "alloc::boxed::Box",
                    vec![RustType::Other("dyn Fn(u8) -> u8".to_owned())]
                ),
                path("u8", vec![]),
            ]),
        );
    }

    #[test]
    fn a_type_is_written_back_as_rust_names_it() {
        fn round_trip<T: ?Sized>() {
            let name = type_name::<T>();
            assert_eq!(RustType::parse(name).to_string(), name);
        }

        round_trip::<u8>();
        round_trip::<()>();
        round_trip::<(u8,)>();
        round_trip::<(u8, String)>();
        round_trip::<&str>();
        round_trip::<[u8; 4]>();
        round_trip::<&[Option<u8>]>();
        round_trip::<Result<Vec<Option<String>>, std::io::Error>>();
        round_trip::<HashMap<String, Vec<(u8, bool)>>>();
        round_trip::<Box<dyn std::error::Error + Send + Sync>>();
        round_trip::<fn(u8) -> Vec<u8>>();
    }

    /// The reader resolves a type's name to what the type's own `TypeScript` implementation says.
    #[test]
    fn a_name_resolves_to_the_types_own_typescript() {
        fn assert_same<T: TypeScript + ?Sized>(reader: &mut SignatureReader<'_>) {
            let name = type_name::<T>();
            assert_eq!(reader.resolve(&RustType::parse(name)), T::ts_ref(), "{name}");
        }

        let mut collector = TypeCollector::new();
        let mut reader = SignatureReader::new(&mut collector);

        assert_same::<bool>(&mut reader);
        assert_same::<u8>(&mut reader);
        assert_same::<i64>(&mut reader);
        assert_same::<u128>(&mut reader);
        assert_same::<f64>(&mut reader);
        assert_same::<char>(&mut reader);
        assert_same::<str>(&mut reader);
        assert_same::<&str>(&mut reader);
        assert_same::<String>(&mut reader);
        assert_same::<()>(&mut reader);
        assert_same::<std::net::IpAddr>(&mut reader);
        assert_same::<std::path::PathBuf>(&mut reader);
        assert_same::<std::num::NonZeroU64>(&mut reader);
        assert_same::<std::time::Duration>(&mut reader);
        assert_same::<std::time::SystemTime>(&mut reader);
        assert_same::<serde_json::Value>(&mut reader);
        assert_same::<serde_json::Number>(&mut reader);
        assert_same::<serde_json::Map<String, serde_json::Value>>(&mut reader);

        assert_same::<Option<String>>(&mut reader);
        assert_same::<Option<Option<u8>>>(&mut reader);
        assert_same::<Option<serde_json::Value>>(&mut reader);
        assert_same::<Vec<u8>>(&mut reader);
        assert_same::<&[String]>(&mut reader);
        assert_same::<std::collections::VecDeque<u8>>(&mut reader);
        assert_same::<std::collections::LinkedList<u8>>(&mut reader);
        assert_same::<std::collections::HashSet<String>>(&mut reader);
        assert_same::<std::collections::BTreeSet<String>>(&mut reader);
        assert_same::<[u8; 2]>(&mut reader);
        assert_same::<[u8; 32]>(&mut reader);
        assert_same::<(u8, String)>(&mut reader);
        assert_same::<(u8,)>(&mut reader);
        assert_same::<Box<str>>(&mut reader);
        assert_same::<std::sync::Arc<Vec<u8>>>(&mut reader);
        assert_same::<std::rc::Rc<u8>>(&mut reader);
        assert_same::<std::borrow::Cow<'static, str>>(&mut reader);
        assert_same::<std::cell::Cell<u8>>(&mut reader);
        assert_same::<std::cell::RefCell<u8>>(&mut reader);
        assert_same::<Mutex<u8>>(&mut reader);
        assert_same::<std::sync::RwLock<u8>>(&mut reader);
        assert_same::<HashMap<String, u8>>(&mut reader);
        assert_same::<HashMap<u64, Vec<String>>>(&mut reader);
        assert_same::<BTreeMap<i32, Option<bool>>>(&mut reader);
    }

    #[cfg(feature = "laravel")]
    #[test]
    fn a_name_resolves_to_what_laravels_types_are() {
        use laravel::pagination::{Paginator, SimplePaginator};
        use laravel::validation::Sometimes;

        fn assert_same<T: TypeScript + ?Sized>(reader: &mut SignatureReader<'_>) {
            let name = type_name::<T>();
            assert_eq!(reader.resolve(&RustType::parse(name)), T::ts_ref(), "{name}");
        }

        let mut collector = TypeCollector::new();
        let mut reader = SignatureReader::new(&mut collector);

        assert_same::<laravel::time::Timestamp>(&mut reader);
        assert_same::<laravel::time::ZonedDateTime>(&mut reader);
        assert_same::<laravel::time::civil::Date>(&mut reader);
        assert_same::<laravel::time::civil::Time>(&mut reader);
        assert_same::<laravel::time::civil::DateTime>(&mut reader);
        assert_same::<laravel::time::Span>(&mut reader);
        assert_same::<laravel::time::SignedDuration>(&mut reader);
        assert_same::<laravel::numeric::Decimal>(&mut reader);
        assert_same::<laravel::str::Uuid>(&mut reader);
        assert_same::<laravel::str::Ulid>(&mut reader);
        assert_same::<laravel::http::UploadedFile>(&mut reader);
        assert_same::<Sometimes<Option<laravel::time::Timestamp>>>(&mut reader);
        assert_same::<Paginator<Vec<Option<laravel::str::Uuid>>>>(&mut reader);
        assert_same::<SimplePaginator<String>>(&mut reader);
        assert_same::<HashMap<laravel::str::Uuid, Paginator<u8>>>(&mut reader);

        // The paginators' own declarations come with them.
        assert_eq!(
            reader.resolve(&RustType::parse("laravel::pagination::cursor::CursorPaginator<u8>")),
            TypeRef::named("CursorPaginator", vec![TypeRef::number()]),
        );
        let names: Vec<&str> = collector.defs().keys().map(|(_, name)| name.as_str()).collect();
        assert_eq!(
            names,
            ["CursorPaginator", "PaginationLink", "Paginator", "SimplePaginator"]
        );
    }

    #[test]
    fn a_type_without_typescript_is_unknown_and_is_remembered() {
        let mut collector = TypeCollector::new();
        let mut reader = SignatureReader::new(&mut collector);

        assert_eq!(
            reader.resolve(&RustType::parse("app::models::Post")),
            TypeRef::unknown()
        );
        assert_eq!(
            reader.resolve(&RustType::parse(
                "alloc::vec::Vec<core::option::Option<chrono::NaiveDate>>"
            )),
            TypeRef::array(TypeRef::unknown()),
        );
        // What the bridge can't read is `unknown` too, and isn't a type that could derive anything.
        assert_eq!(
            reader.resolve(&RustType::parse("alloc::boxed::Box<dyn core::error::Error>")),
            TypeRef::unknown(),
        );

        let unresolved: Vec<String> = reader.into_unresolved().into_iter().collect();
        assert_eq!(unresolved, ["app::models::Post", "chrono::NaiveDate"]);
    }
}
