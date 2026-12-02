//! Types and routes as data: what `#[derive(TypeScript)]` describes, what a
//! [`Bridge`](crate::Bridge) emits, and what `bridge-manifest.json` holds.
//!
//! Tools read these instead of parsing TypeScript. For example, an admin panel can read a form
//! input's fields and their validation rules, and an API client generator can read the routes.
//! A package can also build a [`TypeDef`] itself, for a type it knows only at runtime, and add it
//! with [`Bridge::register_def`](crate::Bridge::register_def).

use serde::{Deserialize, Serialize};

/// A type that TypeScript or the browser already has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Primitive {
    /// `string`.
    String,
    /// `number`, for the integers and floats that a `number` holds exactly.
    Number,
    /// A signed 64-bit integer, which becomes what [`Int64Mode`](crate::Int64Mode) says.
    Int64,
    /// An unsigned 64-bit integer, which becomes what [`Int64Mode`](crate::Int64Mode) says.
    UInt64,
    /// A signed 128-bit integer, which becomes what [`Int64Mode`](crate::Int64Mode) says.
    Int128,
    /// An unsigned 128-bit integer, which becomes what [`Int64Mode`](crate::Int64Mode) says.
    UInt128,
    /// `boolean`.
    Boolean,
    /// `null`.
    Null,
    /// `unknown`, for any JSON value.
    Unknown,
    /// `never`.
    Never,
    /// The browser's `File`, for an upload.
    File,
}

/// A value that is its own type, such as `'draft'`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Literal {
    /// A string, such as `'draft'`.
    String(String),
    /// An integer, such as `1`.
    Int(i64),
    /// `true` or `false`.
    Bool(bool),
}

/// A type as it's written where it's used: `string`, `User`, `Post[]`, or `Paginator<Post>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TypeRef {
    /// A type that TypeScript already has.
    Primitive {
        /// The type.
        primitive: Primitive,
    },
    /// A value that is its own type.
    Literal {
        /// The value.
        literal: Literal,
    },
    /// A parameter of the generic type being described, such as `T`.
    TypeParam {
        /// The parameter's name.
        name: String,
    },
    /// A type that has a declaration: an interface or a type alias.
    Named {
        /// The type's name.
        name: String,
        /// The namespace the type is declared in, if any.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        namespace: Option<String>,
        /// The type's arguments, as in `Paginator<Post>`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        generics: Vec<TypeRef>,
    },
    /// A list, `T[]`.
    Array {
        /// The type of each element.
        element: Box<TypeRef>,
    },
    /// A list of a fixed length, `[A, B]`.
    Tuple {
        /// The type of each element, in order.
        elements: Vec<TypeRef>,
    },
    /// A map, `Record<K, V>`.
    Record {
        /// The type of the keys.
        key: Box<TypeRef>,
        /// The type of the values.
        value: Box<TypeRef>,
        /// Whether a key may be absent, `Partial<Record<K, V>>`, as in a map keyed by an enum.
        #[serde(default)]
        partial: bool,
    },
    /// A type or `null`, `T | null`.
    Nullable {
        /// The type when it isn't `null`.
        inner: Box<TypeRef>,
    },
    /// One of several types, `A | B`.
    Union {
        /// The types.
        members: Vec<TypeRef>,
    },
    /// Several types at once, `A & B`.
    Intersection {
        /// The types.
        members: Vec<TypeRef>,
    },
    /// An object type written where it's used, `{ a: string }`.
    Object {
        /// The object's properties.
        fields: Vec<FieldDef>,
    },
    /// TypeScript written by hand, from `#[ts(type = "..")]`.
    Raw {
        /// The type, as TypeScript.
        ts: String,
    },
}

impl TypeRef {
    /// A type that TypeScript already has.
    pub fn primitive(primitive: Primitive) -> Self {
        Self::Primitive { primitive }
    }

    /// `string`.
    pub fn string() -> Self {
        Self::primitive(Primitive::String)
    }

    /// `number`.
    pub fn number() -> Self {
        Self::primitive(Primitive::Number)
    }

    /// `boolean`.
    pub fn boolean() -> Self {
        Self::primitive(Primitive::Boolean)
    }

    /// `null`.
    pub fn null() -> Self {
        Self::primitive(Primitive::Null)
    }

    /// `unknown`.
    pub fn unknown() -> Self {
        Self::primitive(Primitive::Unknown)
    }

    /// A string that is its own type, such as `'draft'`.
    pub fn literal(text: impl Into<String>) -> Self {
        Self::Literal {
            literal: Literal::String(text.into()),
        }
    }

    /// A parameter of the generic type being described, such as `T`.
    pub fn type_param(name: impl Into<String>) -> Self {
        Self::TypeParam { name: name.into() }
    }

    /// A declared type outside any namespace, with its arguments.
    pub fn named(name: impl Into<String>, generics: Vec<TypeRef>) -> Self {
        Self::named_in(name, None, generics)
    }

    /// A declared type in a namespace, with its arguments.
    pub fn named_in(name: impl Into<String>, namespace: Option<String>, generics: Vec<TypeRef>) -> Self {
        Self::Named {
            name: name.into(),
            namespace,
            generics,
        }
    }

    /// `T[]`.
    pub fn array(element: TypeRef) -> Self {
        Self::Array {
            element: Box::new(element),
        }
    }

    /// `[A, B]`.
    pub fn tuple(elements: Vec<TypeRef>) -> Self {
        Self::Tuple { elements }
    }

    /// `Record<K, V>`.
    pub fn record(key: TypeRef, value: TypeRef) -> Self {
        Self::Record {
            key: Box::new(key),
            value: Box::new(value),
            partial: false,
        }
    }

    /// `Partial<Record<K, V>>`, for a map that rarely holds every key, such as one keyed by an
    /// enum.
    pub fn partial_record(key: TypeRef, value: TypeRef) -> Self {
        Self::Record {
            key: Box::new(key),
            value: Box::new(value),
            partial: true,
        }
    }

    /// `T | null`. A type that already allows `null`, such as `unknown`, stays as it is.
    pub fn nullable(inner: TypeRef) -> Self {
        match inner {
            already @ (Self::Nullable { .. }
            | Self::Primitive {
                primitive: Primitive::Unknown | Primitive::Null,
            }) => already,
            other => Self::Nullable { inner: Box::new(other) },
        }
    }

    /// `A | B`.
    pub fn union(members: Vec<TypeRef>) -> Self {
        Self::Union { members }
    }

    /// `A & B`.
    pub fn intersection(members: Vec<TypeRef>) -> Self {
        Self::Intersection { members }
    }

    /// `{ a: string }`.
    pub fn object(fields: Vec<FieldDef>) -> Self {
        Self::Object { fields }
    }

    /// TypeScript written by hand.
    pub fn raw(ts: impl Into<String>) -> Self {
        Self::Raw { ts: ts.into() }
    }
}

/// How many related models a model's relation holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationKind {
    /// One model, as `BelongsTo`, `HasOne`, and `MorphTo` hold.
    Single,
    /// A list of models, as `HasMany` holds.
    List,
    /// A list of models through a join table, as `BelongsToMany` holds.
    ManyToMany,
}

/// A serde `rename_all` rule.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SerdeRenameRule {
    /// No rule: names are as they're written.
    #[default]
    None,
    /// `lowercase`.
    Lower,
    /// `UPPERCASE`.
    Upper,
    /// `PascalCase`.
    Pascal,
    /// `camelCase`.
    Camel,
    /// `snake_case`.
    Snake,
    /// `SCREAMING_SNAKE_CASE`.
    ScreamingSnake,
    /// `kebab-case`.
    Kebab,
    /// `SCREAMING-KEBAB-CASE`.
    ScreamingKebab,
}

impl SerdeRenameRule {
    /// Rename a snake_case field name with the rule, as serde does.
    pub fn apply_field(self, name: &str) -> String {
        match self {
            Self::None | Self::Lower | Self::Snake => name.to_owned(),
            Self::Upper | Self::ScreamingSnake => name.to_ascii_uppercase(),
            Self::Pascal => pascal_case(name),
            Self::Camel => {
                let pascal = pascal_case(name);
                let mut characters = pascal.chars();
                match characters.next() {
                    Some(first) => first.to_ascii_lowercase().to_string() + characters.as_str(),
                    None => pascal,
                }
            }
            Self::Kebab => name.replace('_', "-"),
            Self::ScreamingKebab => name.to_ascii_uppercase().replace('_', "-"),
        }
    }
}

fn pascal_case(snake: &str) -> String {
    let mut pascal = String::with_capacity(snake.len());
    let mut capitalize = true;
    for character in snake.chars() {
        if character == '_' {
            capitalize = true;
        } else if capitalize {
            pascal.push(character.to_ascii_uppercase());
            capitalize = false;
        } else {
            pascal.push(character);
        }
    }
    pascal
}

/// What the Rust code says about a field beyond its type.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldMeta {
    /// The relation that the field holds, when it's a relation of a model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relation: Option<RelationKind>,
    /// The field's name in Rust, before any renaming.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_name: Option<String>,
    /// Whether the field is a `Sometimes<T>`, which a request may leave out.
    #[serde(default)]
    pub is_sometimes: bool,
    /// The note of the field's `#[deprecated]` attribute, which is empty without a note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deprecated: Option<String>,
    /// The field's `#[validate(..)]` rules, as they're written, such as `max_length(255)`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub validation_rules: Vec<String>,
}

/// A property of an interface or an object type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldDef {
    /// The property's key in JSON.
    pub name: String,
    /// The property's type.
    pub ty: TypeRef,
    /// Whether the key may be absent, `name?:`.
    #[serde(default)]
    pub optional: bool,
    /// Whether the property is `readonly`.
    #[serde(default)]
    pub readonly: bool,
    /// The field's documentation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub docs: Option<String>,
    /// What else the Rust code says about the field.
    #[serde(default)]
    pub meta: FieldMeta,
}

impl FieldDef {
    /// A required property.
    pub fn new(name: impl Into<String>, ty: TypeRef) -> Self {
        Self {
            name: name.into(),
            ty,
            optional: false,
            readonly: false,
            docs: None,
            meta: FieldMeta::default(),
        }
    }

    /// Set whether the key may be absent.
    #[must_use]
    pub fn optional(mut self, optional: bool) -> Self {
        self.optional = optional;
        self
    }

    /// Set whether the property is `readonly`.
    #[must_use]
    pub fn readonly(mut self, readonly: bool) -> Self {
        self.readonly = readonly;
        self
    }

    /// Set the property's documentation.
    #[must_use]
    pub fn docs(mut self, docs: impl Into<String>) -> Self {
        self.docs = Some(docs.into());
        self
    }
}

/// What a variant of an enum holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EnumVariantKind {
    /// Nothing, as in `Draft`.
    Unit,
    /// One value, as in `Text(String)`.
    Newtype {
        /// The value's type.
        ty: TypeRef,
    },
    /// Several values, as in `Point(f64, f64)`.
    Tuple {
        /// The values' types, in order.
        elements: Vec<TypeRef>,
    },
    /// Named fields, as in `Select { options: Vec<String> }`.
    Struct {
        /// The fields.
        fields: Vec<FieldDef>,
    },
}

/// A variant of an enum.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnumVariant {
    /// The variant's name in JSON.
    pub name: String,
    /// What the variant holds.
    pub kind: EnumVariantKind,
    /// The variant's documentation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub docs: Option<String>,
    /// Whether the variant alone is `#[serde(untagged)]`.
    #[serde(default)]
    pub untagged: bool,
}

/// How serde writes an enum's variants.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EnumRepr {
    /// serde's default: `"Unit"`, or `{ "Variant": .. }`.
    #[default]
    External,
    /// `#[serde(tag = "type")]`: the tag beside the variant's fields.
    Internal {
        /// The tag's key.
        tag: String,
    },
    /// `#[serde(tag = "type", content = "data")]`: the tag beside the variant's content.
    Adjacent {
        /// The tag's key.
        tag: String,
        /// The content's key.
        content: String,
    },
    /// `#[serde(untagged)]`: the variant's content alone.
    Untagged,
}

/// What a type is in a Laravel application.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TypeSource {
    /// Data that the application serializes, such as a page's props.
    #[default]
    Plain,
    /// A `#[model]`.
    Model,
    /// What a request sends: a `#[laravel::input]`, or a type marked `#[ts(input)]`.
    Input,
    /// What a query string holds: a `#[laravel::query]`, or a type marked `#[ts(query)]`.
    Query,
    /// One of Laravel's own shapes, such as `Paginator<T>`.
    Builtin,
}

/// Which of a model's relation keys are emitted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationsEmit {
    /// What the bridge's `relation_aggregates` option says.
    #[default]
    Default,
    /// Each relation, with the keys that `with_count` and `with_exists` add.
    WithAggregates,
    /// Each relation alone.
    Basic,
    /// No relations: the model's columns alone.
    None,
}

/// What a declared type is made of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TypeDefKind {
    /// A struct with named fields, which becomes an interface.
    Struct {
        /// The struct's own fields.
        fields: Vec<FieldDef>,
        /// The types of the fields that are `#[serde(flatten)]`, whose keys join the struct's own.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        flatten: Vec<TypeRef>,
    },
    /// A tuple struct with several fields, which serializes as a list.
    TupleStruct {
        /// The fields' types, in order.
        elements: Vec<TypeRef>,
    },
    /// A struct that serializes as its one field.
    Newtype {
        /// The field's type.
        inner: TypeRef,
    },
    /// An enum.
    Enum {
        /// The enum's variants.
        variants: Vec<EnumVariant>,
        /// How serde writes the variants.
        repr: EnumRepr,
    },
    /// Another name for a type.
    Alias {
        /// The type.
        target: TypeRef,
    },
}

/// A type that has a declaration of its own in the generated TypeScript.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypeDef {
    /// The type's name in TypeScript.
    pub name: String,
    /// The type's name in Rust, which differs after a rename.
    #[serde(default)]
    pub rust_name: String,
    /// The crate that defines the type, as Rust spells it.
    #[serde(default)]
    pub crate_name: String,
    /// The module that defines the type, such as `app::models`.
    #[serde(default)]
    pub module_path: String,
    /// The TypeScript namespace the type is declared in, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub namespace: Option<String>,
    /// The type's documentation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub docs: Option<String>,
    /// The names of the type's parameters, such as `T`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub generics: Vec<String>,
    /// What the type is made of.
    pub kind: TypeDefKind,
    /// What the type is in a Laravel application.
    #[serde(default)]
    pub source: TypeSource,
    /// Whether every property is `readonly`.
    #[serde(default)]
    pub readonly: bool,
    /// The rule that renames the type's fields when it's serialized, which a model's relation
    /// keys follow.
    #[serde(default)]
    pub rename_all: SerdeRenameRule,
    /// Which relation keys are emitted, when the type is a model.
    #[serde(default)]
    pub relations_emit: RelationsEmit,
}

impl TypeDef {
    /// A declaration with a name and what it's made of. Its other fields start empty, and are
    /// public to set.
    pub fn new(name: impl Into<String>, kind: TypeDefKind) -> Self {
        let name = name.into();
        Self {
            rust_name: name.clone(),
            name,
            crate_name: String::new(),
            module_path: String::new(),
            namespace: None,
            docs: None,
            generics: Vec::new(),
            kind,
            source: TypeSource::Plain,
            readonly: false,
            rename_all: SerdeRenameRule::None,
            relations_emit: RelationsEmit::Default,
        }
    }

    /// An interface with the given properties.
    pub fn interface(name: impl Into<String>, fields: Vec<FieldDef>) -> Self {
        Self::new(
            name,
            TypeDefKind::Struct {
                fields,
                flatten: Vec::new(),
            },
        )
    }

    /// The Rust type's path, such as `app::models::User`. Two definitions with one TypeScript name
    /// and different paths are a conflict.
    pub fn rust_path(&self) -> String {
        let name = if self.rust_name.is_empty() {
            &self.name
        } else {
            &self.rust_name
        };
        if self.module_path.is_empty() {
            name.clone()
        } else {
            format!("{}::{name}", self.module_path)
        }
    }
}

/// An HTTP method that a route answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HttpMethod {
    /// `GET`.
    Get,
    /// `HEAD`.
    Head,
    /// `POST`.
    Post,
    /// `PUT`.
    Put,
    /// `PATCH`.
    Patch,
    /// `DELETE`.
    Delete,
    /// `OPTIONS`.
    Options,
    /// Every method, as `route.any(..)` registers.
    Any,
}

impl HttpMethod {
    /// Read a method's name in any letter case, or `ANY`.
    pub fn parse(method: &str) -> Option<Self> {
        match method.to_ascii_uppercase().as_str() {
            "GET" => Some(Self::Get),
            "HEAD" => Some(Self::Head),
            "POST" => Some(Self::Post),
            "PUT" => Some(Self::Put),
            "PATCH" => Some(Self::Patch),
            "DELETE" => Some(Self::Delete),
            "OPTIONS" => Some(Self::Options),
            "ANY" => Some(Self::Any),
            _ => None,
        }
    }

    /// The method in lowercase, as the route helpers name it.
    pub const fn as_lower(self) -> &'static str {
        match self {
            Self::Get => "get",
            Self::Head => "head",
            Self::Post => "post",
            Self::Put => "put",
            Self::Patch => "patch",
            Self::Delete => "delete",
            Self::Options => "options",
            Self::Any => "any",
        }
    }

    /// The method in uppercase, as HTTP writes it.
    pub const fn as_upper(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Head => "HEAD",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
            Self::Options => "OPTIONS",
            Self::Any => "ANY",
        }
    }
}

/// A parameter of a route's URI or domain, such as `{post}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteParamDef {
    /// The parameter's name.
    pub name: String,
    /// The field that finds the parameter's model, when the URI names one, as `{post:slug}` does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_field: Option<String>,
    /// Whether the parameter may be left out, as `{page?}` may.
    #[serde(default)]
    pub optional: bool,
    /// Whether the parameter spans path segments, as `{*path}` does.
    #[serde(default)]
    pub wildcard: bool,
    /// Whether the parameter is part of the route's domain rather than its URI.
    #[serde(default)]
    pub is_domain: bool,
}

/// What handles a route.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RouteTargetKind {
    /// A handler function.
    Handler {
        /// The handler's path, such as `app::http::handlers::posts::show`.
        path: String,
    },
    /// An Inertia page registered with `route.inertia(..)`.
    Inertia {
        /// The page's component, such as `Posts/Index`.
        component: String,
    },
    /// A view registered with `route.view(..)`.
    View {
        /// The view's name.
        name: String,
    },
    /// A redirect to another URL.
    Redirect,
    /// A fallback, which answers the requests that no route matches.
    Fallback,
    /// A closure, which has no path of its own.
    Closure,
}

/// What a route's handler answers with.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RouteResponse {
    /// JSON, as `Json<T>` and `Created<T>` answer with.
    Json {
        /// The type that's serialized.
        ty: TypeRef,
    },
    /// Nothing, as `NoContent` answers with.
    Empty,
    /// Text, as a `String` answers with.
    Text,
    /// An Inertia page.
    Page,
    /// A redirect.
    Redirect,
    /// HTML, as a view answers with.
    Html,
    /// Something that the handler's signature doesn't describe, such as a `Response`.
    #[default]
    Unknown,
}

/// What a route's handler takes from a request and answers with, as its signature says.
///
/// The bridge reads it from the handlers that a `#[typed]` function registers, and from those
/// passed to [`typed`](crate::typed()).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteSignature {
    /// The type of the request's input, which the handler takes as a `Valid<T>`, a
    /// `ValidRequest<T>`, or a `Json<T>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<TypeRef>,
    /// The type of the query string, which the handler takes as a `Query<T>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<TypeRef>,
    /// What the handler answers with.
    #[serde(default)]
    pub response: RouteResponse,
}

/// A route of the application.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteDef {
    /// The methods the route answers.
    pub methods: Vec<HttpMethod>,
    /// The URI pattern, such as `/posts/{post}`.
    pub uri: String,
    /// The domain pattern, such as `{account}.example.com`, for a route on a domain of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    /// The handler as `route:list` shows it: a function's path, or a description such as
    /// `inertia Posts/Index`.
    pub handler: String,
    /// What handles the route.
    pub target: RouteTargetKind,
    /// The names of the route's middleware, outermost first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub middleware: Vec<String>,
    /// The parameters of the domain, then of the URI, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<RouteParamDef>,
    /// What the handler takes and answers with, when the bridge has read its signature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<RouteSignature>,
}

/// Everything a [`Bridge`](crate::Bridge) emits, as data.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeManifest {
    /// The declared types, by namespace and name.
    pub types: Vec<TypeDef>,
    /// The exported routes, by module and name.
    pub routes: Vec<RouteDef>,
}
