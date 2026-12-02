//! TypeScript types and route helpers for [Laravel for Rust](https://laravel.com/rust),
//! generated from your Rust code.
//!
//! A Laravel application's frontend repeats what its Rust code already says: the shape of each
//! model, form, and page's props, and the URL of each route. This crate writes that TypeScript
//! for you, so the two can't drift apart.
//!
//! # In an application
//!
//! Derive [`TypeScript`](derive@TypeScript) on the types your frontend uses:
//!
//! ```ignore
//! use laravel::model::{BelongsTo, model};
//! use laravel::validation::Sometimes;
//! use laravel_rust_typescript_bridge::TypeScript;
//!
//! #[model]
//! #[derive(TypeScript)]
//! pub struct Post {
//!     pub id: i64,
//!     pub user_id: i64,
//!     pub title: String,
//!     #[belongs_to]
//!     pub user: BelongsTo<User>,
//! }
//!
//! #[laravel::input(fills = Post)]
//! #[validate(authenticated)]
//! #[derive(TypeScript)]
//! pub struct UpdatePost {
//!     #[validate(required, max_length(255))]
//!     pub title: Sometimes<String>,
//! }
//! ```
//!
//! Add [`TypeScriptBridgeServiceProvider`] to the providers in `src/app.rs`, and run
//! `cargo run -- ts:generate`. It writes the types, and a helper for each route, to
//! `resources/js/generated`:
//!
//! ```ts
//! export interface Post {
//!     id: number;
//!     user_id: number;
//!     title: string;
//!     user?: User;
//! }
//!
//! export interface UpdatePost {
//!     title?: string;
//! }
//! ```
//!
//! ```tsx
//! import { show, update } from '@/generated/routes/posts';
//!
//! <Link href={show(post)}>{post.title}</Link>
//! <Form action={update(post)}>...</Form>
//! ```
//!
//! `ts:generate --check` fails when the files are out of date, for CI. [`generate_in_local`]
//! writes them each time the application starts locally.
//!
//! # What a route takes and answers with
//!
//! A handler's signature says what it takes from a request and what it answers with. Put
//! [`#[typed]`](macro@typed) on the function that registers your routes, and each route's helper
//! carries those types:
//!
//! ```ignore
//! use laravel::prelude::*;
//! use laravel_rust_typescript_bridge::typed;
//!
//! #[typed]
//! pub fn routes(route: &mut Router) {
//!     route.get("/posts", posts::index);
//!     route.post("/posts", posts::store);
//! }
//!
//! pub async fn index(Query(filters): Query<PostFilters>) -> laravel::Result<Json<Paginator<Post>>> { .. }
//!
//! pub async fn store(Valid(input): Valid<StorePost>) -> laravel::Result<Created<Post>> { .. }
//! ```
//!
//! ```ts
//! const page = await send(index({ query: { status: 'draft' } })); // Paginator<Post>
//! const post = await send(store(), { title: 'Hello', status: 'draft' }); // A `StorePost` goes in.
//!
//! type Form = RouteInput<typeof store>; // StorePost
//! ```
//!
//! The handlers stay as they are: the bridge reads each one's signature as its route is
//! registered. [`typed`](fn@typed) does the same for one handler, and
//! [`ir::RouteSignature`] is what a signature is read into.
//!
//! # In a package
//!
//! A package with a frontend of its own builds a [`Bridge`] to generate that frontend's types and
//! routes, and calls [`Bridge::assert_up_to_date`] in a test. A package whose types or routes an
//! application's frontend uses offers them with [`contribute!`].
//!
//! # Features
//!
//! | Feature | Enables |
//! | --- | --- |
//! | `macros` (default) | `#[derive(TypeScript)]` |
//! | `laravel` (default) | Laravel's types, an application's routes, the service provider, and `ts:generate` |
//!
//! Without `laravel`, the crate generates TypeScript for plain serde types, and for routes given
//! to it as data.

#![warn(missing_docs)]

extern crate self as laravel_rust_typescript_bridge;

mod bridge;
mod emit_routes;
mod emit_types;
pub mod ir;
#[cfg(feature = "laravel")]
mod laravel_ext;
mod routes;
mod signature;
mod ts_trait;

#[doc(hidden)]
pub use ::inventory as __inventory;

pub use crate::bridge::{Bridge, BridgeError, CheckReport, GeneratedFiles, OutputLayout, WriteReport};
pub use crate::emit_types::Int64Mode;
#[cfg(feature = "laravel")]
pub use crate::laravel_ext::{
    BridgeContribution, GenerateTypeScriptCommand, TypeScriptBridgeConfig, TypeScriptBridgeServiceProvider,
    generate_in_local,
};
pub use crate::routes::{RouteFilter, parse_placeholders, parse_route};
#[doc(hidden)]
pub use crate::signature::__private;
pub use crate::signature::{HandlerSignature, TypedHandler, typed};
#[doc(hidden)]
pub use crate::ts_trait::TypeRegistration;
pub use crate::ts_trait::{NameConflict, TypeCollector, TypeScript, discover_all, discover_crate, discover_crates};

#[cfg(feature = "macros")]
pub use laravel_rust_typescript_bridge_macros::{TypeScript, typed};
