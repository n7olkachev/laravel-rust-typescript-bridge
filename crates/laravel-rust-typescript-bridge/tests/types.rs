//! What `#[derive(TypeScript)]` emits for structs and enums, as their serde attributes shape them.

#![allow(dead_code)]

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use laravel::hash::Password;
use laravel::http::UploadedFile;
use laravel::numeric::Decimal;
use laravel::pagination::{Paginator, SimplePaginator};
use laravel::str::{Ulid, Uuid};
use laravel::time::{Timestamp, ZonedDateTime, civil};
use laravel::validation::Sometimes;
use laravel_rust_typescript_bridge::ir::{FieldDef, TypeDef, TypeDefKind, TypeRef, TypeSource};
use laravel_rust_typescript_bridge::{Bridge, BridgeError, Int64Mode, TypeScript};
use serde::{Deserialize, Serialize};

/// The `types.ts` that a bridge emits.
#[track_caller]
fn types(bridge: Bridge) -> String {
    bridge
        .include_routes(false)
        .generate()
        .expect("the types are emitted")
        .get("types.ts")
        .expect("there are types")
        .to_owned()
}

#[track_caller]
fn assert_has(ts: &str, expected: &str) {
    assert!(ts.contains(expected), "expected:\n{expected}\n\nin:\n{ts}");
}

#[track_caller]
fn assert_lacks(ts: &str, unexpected: &str) {
    assert!(!ts.contains(unexpected), "didn't expect:\n{unexpected}\n\nin:\n{ts}");
}

/// A user's public profile.
///
/// Shown on the profile page.
#[derive(Serialize, TypeScript)]
#[serde(rename_all = "camelCase")]
#[ts(no_register)]
struct Profile {
    /// The primary key.
    id: i64,
    display_name: String,
    #[serde(rename = "emailAddress")]
    email: String,
    #[serde(skip)]
    internal_note: String,
    #[serde(skip_serializing)]
    write_only: String,
    #[serde(skip_deserializing)]
    read_only: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    avatar_url: Option<String>,
    #[deprecated(note = "Use `displayName`.")]
    nickname: Option<String>,
    #[ts(type = "Record<string, string | number>")]
    settings: serde_json::Value,
    #[ts(type = "'light' | 'dark'")]
    theme: String,
    #[ts(type = "'admin' | 'editor'")]
    role: Option<String>,
    #[ts(readonly)]
    created_at: Timestamp,
    #[ts(rename = "lastSeen", nullable)]
    last_seen_at: Timestamp,
    #[ts(optional)]
    bio: String,
    #[ts(skip)]
    cache_key: String,
}

#[test]
fn a_struct_follows_its_serde_and_ts_attributes() {
    let ts = types(Bridge::new().register::<Profile>());

    assert_has(
        &ts,
        "/**
 * A user's public profile.
 *
 * Shown on the profile page.
 */
export interface Profile {
    /** The primary key. */
    id: number;
    displayName: string;
    emailAddress: string;
    readOnly: string;
    avatarUrl?: string | null;
    /** @deprecated Use `displayName`. */
    nickname: string | null;
    settings: Record<string, string | number>;
    theme: 'light' | 'dark';
    role: 'admin' | 'editor';
    readonly createdAt: string;
    lastSeen: string | null;
    bio?: string;
}
",
    );
}

#[derive(Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash, laravel::Enum, TypeScript)]
#[serde(rename_all = "snake_case")]
#[ts(no_register)]
enum OrderStatus {
    PendingPayment,
    InFulfillment,
    Delivered,
    #[serde(rename = "cancelled_by_user")]
    Cancelled,
    #[serde(skip)]
    Internal,
}

#[derive(Serialize, TypeScript)]
#[ts(no_register)]
struct Shapes {
    timestamp: Timestamp,
    zoned: ZonedDateTime,
    date: Option<civil::Date>,
    amount: Decimal,
    uuid: Uuid,
    ulid: Ulid,
    tags: Vec<String>,
    pair: (String, i32),
    point: [f64; 2],
    shared: Arc<String>,
    boxed: Box<Option<u8>>,
    scores: HashMap<String, f64>,
    by_id: BTreeMap<i64, bool>,
    by_index: BTreeMap<u8, bool>,
    by_status: BTreeMap<OrderStatus, u32>,
    anything: serde_json::Value,
    maybe_anything: Option<serde_json::Value>,
    nested: Vec<Option<Vec<OrderStatus>>>,
}

#[test]
fn rust_and_laravel_types_become_the_json_they_serialize_as() {
    let ts = types(Bridge::new().register::<Shapes>());

    assert_has(
        &ts,
        "export interface Shapes {
    timestamp: string;
    zoned: string;
    date: string | null;
    amount: string;
    uuid: string;
    ulid: string;
    tags: string[];
    pair: [string, number];
    point: [number, number];
    shared: string;
    boxed: number | null;
    scores: Record<string, number>;
    by_id: Record<string, boolean>;
    by_index: Record<number, boolean>;
    by_status: Partial<Record<OrderStatus, number>>;
    anything: unknown;
    maybe_anything: unknown;
    nested: (OrderStatus[] | null)[];
}
",
    );
    // A type is emitted because a field refers to it.
    assert_has(
        &ts,
        "export type OrderStatus = 'pending_payment' | 'in_fulfillment' | 'delivered' | 'cancelled_by_user';\n",
    );
}

#[derive(Serialize, TypeScript)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(no_register)]
enum FieldKind {
    /// A line of text.
    Text {
        max_length: Option<u32>,
        placeholder: Option<String>,
    },
    Select {
        options: Vec<String>,
        multiple: bool,
    },
    #[serde(rename_all = "camelCase")]
    DateRange {
        min_date: Option<civil::Date>,
    },
    Boolean,
    Status(StatusField),
}

#[derive(Serialize, TypeScript)]
#[ts(no_register)]
struct StatusField {
    default: OrderStatus,
}

#[derive(Serialize, TypeScript)]
#[serde(
    tag = "kind",
    content = "payload",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(no_register)]
enum Event {
    Ping,
    CountUpdated(u64),
    Moved(i32, i32),
    RowChanged { row_id: i64, new_status: OrderStatus },
}

#[derive(Serialize, TypeScript)]
#[serde(untagged)]
#[ts(no_register)]
enum Id {
    Number(i64),
    Text(String),
    Pair(i64, i64),
    Named { id: i64 },
    Missing,
}

#[derive(Serialize, TypeScript)]
#[ts(no_register)]
enum External {
    Empty,
    Wrapped(String),
    Pair(i32, bool),
    Named {
        label: String,
    },
    #[serde(untagged)]
    Other(String),
}

#[derive(Serialize, TypeScript)]
#[ts(no_register)]
enum Never {}

#[test]
fn enums_follow_their_serde_representation() {
    let ts = types(
        Bridge::new()
            .register::<FieldKind>()
            .register::<Event>()
            .register::<Id>()
            .register::<External>()
            .register::<Never>(),
    );

    // Internally tagged: the tag sits beside the variant's fields.
    assert_has(
        &ts,
        "export type FieldKind =
    | { type: 'text'; max_length: number | null; placeholder: string | null }
    | { type: 'select'; options: string[]; multiple: boolean }
    | { type: 'date_range'; minDate: string | null }
    | { type: 'boolean' }
    | ({ type: 'status' } & StatusField);
",
    );
    // Adjacently tagged: the variant's data is under the content key.
    assert_has(
        &ts,
        "export type Event =
    | { kind: 'ping' }
    | { kind: 'countUpdated'; payload: number }
    | { kind: 'moved'; payload: [number, number] }
    | { kind: 'rowChanged'; payload: { rowId: number; newStatus: OrderStatus } };
",
    );
    // Untagged: the variant's data alone.
    assert_has(
        &ts,
        "export type Id = number | string | [number, number] | { id: number } | null;\n",
    );
    // Externally tagged, which is serde's default: a unit variant is its name.
    // A union that doesn't fit on a line has a member per line.
    assert_has(
        &ts,
        "export type External =
    | 'Empty'
    | { Wrapped: string }
    | { Pair: [number, boolean] }
    | { Named: { label: string } }
    | string;
",
    );
    assert_has(&ts, "export type Never = never;\n");
}

#[derive(Serialize, TypeScript)]
#[serde(transparent)]
#[ts(no_register)]
struct UserId(i64);

#[derive(Serialize, TypeScript)]
#[serde(transparent)]
#[ts(no_register)]
struct Slug {
    value: String,
}

#[derive(Serialize, TypeScript)]
#[ts(no_register)]
struct Email(String);

#[derive(Serialize, TypeScript)]
#[ts(no_register)]
struct Coordinates(f64, f64);

#[derive(Serialize, TypeScript)]
#[ts(no_register)]
struct Marker;

#[derive(Serialize, TypeScript)]
#[ts(no_register)]
struct Empty {}

#[derive(Serialize, TypeScript)]
#[ts(no_register)]
struct Meta {
    request_id: String,
}

#[derive(Serialize, TypeScript)]
#[ts(no_register)]
struct Envelope {
    #[serde(flatten)]
    meta: Meta,
    #[serde(flatten)]
    id: Id,
    #[serde(flatten)]
    extra: HashMap<String, serde_json::Value>,
    ok: bool,
}

#[derive(Serialize, TypeScript)]
#[ts(no_register)]
struct OnlyFlattened {
    #[serde(flatten)]
    meta: Meta,
}

#[test]
fn structs_that_serialize_as_something_else_are_aliases() {
    let ts = types(
        Bridge::new()
            .register::<UserId>()
            .register::<Slug>()
            .register::<Email>()
            .register::<Coordinates>()
            .register::<Marker>()
            .register::<Empty>()
            .register::<Envelope>()
            .register::<OnlyFlattened>(),
    );

    assert_has(&ts, "export type UserId = number;\n");
    assert_has(&ts, "export type Slug = string;\n");
    assert_has(&ts, "export type Email = string;\n");
    assert_has(&ts, "export type Coordinates = [number, number];\n");
    assert_has(&ts, "export type Marker = null;\n");
    assert_has(&ts, "export type Empty = Record<string, never>;\n");
    // A flattened field's keys sit beside the struct's own.
    assert_has(
        &ts,
        "export type Envelope = Meta & Id & Record<string, unknown> & {
    ok: boolean;
};
",
    );
    assert_has(&ts, "export type OnlyFlattened = Meta;\n");
}

#[derive(Serialize, TypeScript)]
#[ts(no_register)]
struct Page<T, U = ()> {
    items: Vec<T>,
    first: Option<T>,
    extra: U,
    pages: Paginator<T>,
    simple: SimplePaginator<T>,
    children: Vec<Page<T, U>>,
}

#[derive(Serialize, TypeScript)]
#[ts(no_register)]
struct Apple {
    weight: u32,
}

#[derive(Serialize, TypeScript)]
#[ts(no_register)]
struct Pear {
    ripe: bool,
}

#[derive(Serialize, TypeScript)]
#[ts(no_register)]
struct Basket<'a> {
    apples: Page<Apple, &'a str>,
    pears: Page<Pear, Vec<Pear>>,
    label: &'a str,
}

#[test]
fn generic_types_keep_their_parameters_and_visit_each_argument() {
    let ts = types(Bridge::new().register::<Basket<'static>>());

    assert_has(
        &ts,
        "export interface Page<T, U> {
    items: T[];
    first: T | null;
    extra: U;
    pages: Paginator<T>;
    simple: SimplePaginator<T>;
    children: Page<T, U>[];
}
",
    );
    assert_has(
        &ts,
        "export interface Basket {
    apples: Page<Apple, string>;
    pears: Page<Pear, Pear[]>;
    label: string;
}
",
    );
    // Both instantiations' arguments are emitted, and so are Laravel's own shapes.
    assert_has(&ts, "export interface Apple {");
    assert_has(&ts, "export interface Pear {");
    assert_has(&ts, "export interface Paginator<T> {");
    assert_has(&ts, "export interface PaginationLink {");
    assert_has(&ts, "export interface SimplePaginator<T> {");
    // Laravel's shapes come first, then the rest by name.
    let position = |name: &str| ts.find(name).unwrap_or_else(|| panic!("{name} is missing"));
    assert!(position("interface SimplePaginator") < position("interface Apple"));
    assert!(position("interface Apple") < position("interface Basket"));
    assert!(position("interface Basket") < position("interface Page<"));
}

/// The form that edits a profile.
#[laravel::input]
#[validate(anyone)]
#[derive(TypeScript)]
#[ts(no_register)]
struct EditProfile {
    #[validate(required, max_length(255))]
    name: String,
    #[validate(required.message("Please choose a :attribute."), min_length(8))]
    password: Password,
    #[validate(max_length(1000))]
    bio: Sometimes<Option<String>>,
    nickname: Sometimes<String>,
    website: Option<String>,
    avatar: Option<UploadedFile>,
    #[serde(default)]
    newsletter: bool,
    #[serde(rename(deserialize = "tz", serialize = "time_zone"))]
    timezone: String,
    #[serde(skip_deserializing)]
    computed: String,
    #[serde(skip_serializing)]
    token: String,
}

/// The same form, with the derive written above Laravel's attribute.
#[derive(TypeScript)]
#[ts(no_register)]
#[laravel::input]
#[validate(anyone)]
struct EditProfileAbove {
    name: String,
    bio: Sometimes<Option<String>>,
    website: Option<String>,
}

#[laravel::query]
#[derive(TypeScript)]
#[ts(no_register)]
struct Search {
    #[default]
    q: String,
    #[default = 1]
    page: u32,
    status: Option<OrderStatus>,
    tags: Sometimes<Vec<String>>,
}

/// A query without a default of its own, which only the attribute's order can tell from a struct
/// that's serialized.
#[derive(TypeScript)]
#[ts(no_register)]
#[laravel::query]
struct Filters {
    #[default]
    q: String,
    status: Option<OrderStatus>,
}

/// A struct that's read from a request without Laravel's attributes says so itself.
#[derive(Deserialize, TypeScript)]
#[serde(default)]
#[ts(no_register, input)]
struct Preferences {
    theme: String,
    compact: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme: "light".to_owned(),
            compact: false,
        }
    }
}

#[test]
fn request_inputs_mark_what_a_request_may_leave_out() {
    let bridge = Bridge::new()
        .register::<EditProfile>()
        .register::<EditProfileAbove>()
        .register::<Search>()
        .register::<Filters>()
        .register::<Preferences>();
    let manifest = bridge.manifest();
    let ts = types(bridge);

    // `Sometimes`, `Option`, and defaulted fields may be left out. Names are the ones a request sends.
    assert_has(
        &ts,
        "/** The form that edits a profile. */
export interface EditProfile {
    name: string;
    password: string;
    bio?: string | null;
    nickname?: string;
    website?: string | null;
    avatar?: File | null;
    newsletter?: boolean;
    tz: string;
    token: string;
}
",
    );
    assert_has(
        &ts,
        "export interface EditProfileAbove {
    name: string;
    bio?: string | null;
    website?: string | null;
}
",
    );
    assert_has(
        &ts,
        "export interface Search {
    q?: string;
    page?: number;
    status?: OrderStatus | null;
    tags?: string[];
}
",
    );
    assert_has(
        &ts,
        "export interface Filters {
    q?: string;
    status?: OrderStatus | null;
}
",
    );
    assert_has(
        &ts,
        "export interface Preferences {
    theme?: string;
    compact?: boolean;
}
",
    );

    // The manifest says what each type is, and keeps the validation rules for tools to read.
    let def = |name: &str| manifest.types.iter().find(|def| def.name == name).unwrap();
    assert_eq!(def("EditProfile").source, TypeSource::Input);
    assert_eq!(def("EditProfileAbove").source, TypeSource::Input);
    assert_eq!(def("Search").source, TypeSource::Query);
    assert_eq!(def("Filters").source, TypeSource::Query);
    assert_eq!(def("Preferences").source, TypeSource::Input);
    assert_eq!(def("OrderStatus").source, TypeSource::Plain);

    let TypeDefKind::Struct { fields, .. } = &def("EditProfile").kind else {
        panic!("a struct");
    };
    let rules = |name: &str| {
        &fields
            .iter()
            .find(|field| field.name == name)
            .unwrap()
            .meta
            .validation_rules
    };
    assert_eq!(rules("name"), &["required", "max_length(255)"]);
    assert_eq!(
        rules("password"),
        &["required.message(\"Please choose a :attribute.\")", "min_length(8)"]
    );
    assert!(
        fields
            .iter()
            .find(|field| field.name == "bio")
            .unwrap()
            .meta
            .is_sometimes
    );
}

mod shop {
    use super::*;

    #[derive(Serialize, TypeScript)]
    #[ts(no_register)]
    pub struct Item {
        pub sku: String,
    }

    #[derive(Serialize, TypeScript)]
    #[ts(no_register, rename = "ShopOrder")]
    pub struct Order {
        pub items: Vec<Item>,
    }
}

mod warehouse {
    use super::*;

    #[derive(Serialize, TypeScript)]
    #[ts(no_register)]
    pub struct Item {
        pub shelf: u32,
    }

    #[derive(Serialize, TypeScript)]
    #[ts(no_register, namespace = "Warehouse")]
    pub struct Pallet {
        pub items: Vec<StockItem>,
        pub next: Option<Box<Pallet>>,
    }

    /// The warehouse's own `Item`, in the warehouse's namespace.
    #[derive(Serialize, TypeScript)]
    #[ts(no_register, namespace = "Warehouse", rename = "Item")]
    pub struct StockItem {
        pub shelf: u32,
        pub pallet: Option<Box<Pallet>>,
        /// The shop's `Item`, which the namespace's own `Item` hides.
        pub listing: Option<super::shop::Item>,
        pub order: super::shop::Order,
    }
}

#[test]
fn two_types_cant_share_a_name() {
    let error = Bridge::new()
        .register::<shop::Item>()
        .register::<warehouse::Item>()
        .generate()
        .unwrap_err();

    let BridgeError::DuplicateTypeNames(conflicts) = &error else {
        panic!("expected a name conflict, not {error}");
    };
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].name, "Item");
    assert_eq!(conflicts[0].first, "types::shop::Item");
    assert_eq!(conflicts[0].second, "types::warehouse::Item");
    let message = error.to_string();
    assert!(
        message.contains("`types::shop::Item` and `types::warehouse::Item` both export"),
        "{message}"
    );
    assert!(message.contains("#[ts(rename"), "{message}");

    // Registering a type twice, or reaching it twice, isn't a conflict.
    let ts = types(
        Bridge::new()
            .register::<shop::Order>()
            .register::<shop::Item>()
            .register::<shop::Order>(),
    );
    assert_has(&ts, "export interface ShopOrder {\n    items: Item[];\n}\n");
}

#[test]
fn a_namespace_holds_types_that_would_share_a_name() {
    let ts = types(Bridge::new().register::<warehouse::Pallet>());

    // Outside the namespace, `Item` is the shop's.
    assert_has(&ts, "export interface Item {\n    sku: string;\n}\n");
    assert_has(&ts, "export interface ShopOrder {\n    items: Item[];\n}\n");
    // Inside, `Item` is the namespace's own, so it reaches the shop's by an alias.
    assert_has(&ts, "\ntype Root$Item = Item;\n");
    assert_has(
        &ts,
        "export namespace Warehouse {
    /** The warehouse's own `Item`, in the warehouse's namespace. */
    export interface Item {
        shelf: number;
        pallet: Pallet | null;
        /** The shop's `Item`, which the namespace's own `Item` hides. */
        listing: Root$Item | null;
        order: ShopOrder;
    }

    export interface Pallet {
        items: Item[];
        next: Pallet | null;
    }
}
",
    );
}

#[derive(Serialize, TypeScript)]
#[ts(no_register)]
struct Dashboard {
    latest: warehouse::Pallet,
    counts: BTreeMap<String, u64>,
    big: i128,
}

#[test]
fn a_type_outside_a_namespace_names_it() {
    let ts = types(Bridge::new().register::<Dashboard>());

    assert_has(&ts, "    latest: Warehouse.Pallet;\n");
    assert_has(&ts, "export namespace Warehouse {");
}

#[derive(Serialize, TypeScript)]
#[ts(no_register, readonly)]
struct Frozen {
    id: u64,
    inner: Vec<Coordinates>,
}

#[test]
fn large_integers_and_readonly_follow_the_bridges_options() {
    let bridge = || Bridge::new().register::<Dashboard>().register::<Frozen>();

    let ts = types(bridge());
    assert_has(&ts, "    counts: Record<string, number>;\n    big: number;\n");
    assert_has(
        &ts,
        "export interface Frozen {\n    readonly id: number;\n    readonly inner: Coordinates[];\n}\n",
    );
    assert_has(&ts, "export interface Item {\n    sku: string;\n}\n");

    let ts = types(bridge().int64_mode(Int64Mode::BigInt));
    assert_has(&ts, "    counts: Record<string, bigint>;\n    big: bigint;\n");
    assert_has(&ts, "    readonly id: bigint;\n");
    // Paginators count with 64-bit integers too.
    let ts = types(Bridge::new().register::<Page<Apple>>().int64_mode(Int64Mode::String));
    assert_has(&ts, "    total: string;\n");
    assert_has(&ts, "    weight: number;\n");

    let ts = types(bridge().readonly(true));
    assert_has(&ts, "export interface Item {\n    readonly sku: string;\n}\n");
    assert_has(&ts, "    readonly latest: Warehouse.Pallet;\n");
}

/// Discovered because nothing says otherwise.
#[derive(Serialize, TypeScript)]
struct Discovered {
    wrapped: DiscoveredWrapper<u8>,
}

#[derive(Serialize, TypeScript)]
struct DiscoveredWrapper<T> {
    value: T,
}

#[derive(Serialize, TypeScript)]
#[ts(export = false)]
struct NotDiscovered {
    hidden: bool,
}

#[test]
fn a_crates_derived_types_are_discovered() {
    let ts = types(Bridge::new().discover_crate(env!("CARGO_CRATE_NAME")));

    assert_has(
        &ts,
        "/** Discovered because nothing says otherwise. */\nexport interface Discovered {\n    wrapped: DiscoveredWrapper<number>;\n}\n",
    );
    assert_has(&ts, "export interface DiscoveredWrapper<T> {\n    value: T;\n}\n");
    assert_lacks(&ts, "NotDiscovered");
    assert_lacks(&ts, "Profile");

    // Another crate's types aren't this crate's.
    let files = Bridge::new()
        .discover_crate("app")
        .include_routes(false)
        .generate()
        .unwrap();
    assert!(files.is_empty());
}

#[test]
fn a_definition_can_be_built_as_data() {
    // A package that knows its types only at runtime, such as an admin panel's resources, builds them.
    let mut record = TypeDef::interface(
        "PostRecord",
        vec![
            FieldDef::new("id", TypeRef::number()),
            FieldDef::new(
                "status",
                TypeRef::union(vec![TypeRef::literal("draft"), TypeRef::literal("it's live")]),
            ),
            FieldDef::new("published-at", TypeRef::nullable(TypeRef::string()))
                .optional(true)
                .docs("When it went live."),
            FieldDef::new("author", TypeRef::named("Profile", vec![])).readonly(true),
        ],
    );
    record.docs = Some("A row of the posts table.".to_owned());

    let ts = types(Bridge::new().register_def(record).register::<Profile>());

    assert_has(
        &ts,
        "/** A row of the posts table. */
export interface PostRecord {
    id: number;
    status: 'draft' | 'it\\'s live';
    /** When it went live. */
    'published-at'?: string | null;
    readonly author: Profile;
}
",
    );

    // Two definitions built for one name are a conflict, as two Rust types are.
    let mut other = TypeDef::interface("PostRecord", vec![]);
    other.module_path = "admin::resources".to_owned();
    let bridge = Bridge::new()
        .register_def(TypeDef::interface("PostRecord", vec![]))
        .register_def(other);
    assert_eq!(bridge.conflicts().len(), 1);
    assert_eq!(bridge.conflicts()[0].second, "admin::resources::PostRecord");
}
