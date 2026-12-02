# laravel-rust-typescript-bridge

[![CI](https://github.com/n7olkachev/laravel-rust-typescript-bridge/actions/workflows/ci.yml/badge.svg)](https://github.com/n7olkachev/laravel-rust-typescript-bridge/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Laravel for Rust](https://img.shields.io/badge/Laravel%20for%20Rust-0.1-FF4433.svg)](https://laravel.com/rust)

TypeScript types and route helpers for [Laravel for Rust](https://laravel.com/rust), generated from your Rust code.

<p align="center">
  <a href="docs/index.html">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/hero-dark.png" />
      <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/hero-light.png" />
      <img alt="A Laravel model in Rust, beside the TypeScript interface that is generated from it" src="docs/screenshots/hero-dark.png" width="100%" />
    </picture>
  </a>
</p>

> **A one-page tour:** open [`docs/index.html`](docs/index.html) in a browser. The generated code on it, and in the
> screenshots here, is the real output of [`examples/blog.rs`](crates/laravel-rust-typescript-bridge/examples/blog.rs).

> **Status:** `0.1.0`, built against `laravel-rust` 0.1.3. It isn't on crates.io yet, where the crate is still a
> placeholder, so it installs from git.

Your Rust code already says what each model, form, and page's props look like, and where each route is. A frontend that
writes those out again by hand drifts from them. Derive `TypeScript` on a type, run one command, and the frontend gets
the type and a helper for every route:

```rust
#[model]
#[derive(TypeScript)]
pub struct Post {
    pub id: i64,
    pub user_id: i64,
    pub title: String,
    pub status: PostStatus,
    pub published_at: Option<Timestamp>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

#[laravel::input(fills = Post)]
#[validate(authenticated)]
#[derive(TypeScript)]
pub struct UpdatePost {
    #[validate(required, max_length(255))]
    pub title: Sometimes<String>,
    pub status: Sometimes<PostStatus>,
}
```

```ts
// resources/js/generated/types.ts
export interface Post {
    id: number;
    user_id: number;
    title: string;
    status: PostStatus;
    published_at: string | null;
    user?: User;
    user_exists?: boolean;
}

export type PostStatus = 'draft' | 'published' | 'archived';

export interface UpdatePost {
    title?: string;
    status?: PostStatus;
}
```

```tsx
import { show, update } from '@/generated/routes/posts';
import type { Post } from '@/generated';

export default function Edit({ post }: { post: Post }) {
    return (
        <>
            <Link href={show(post)}>{post.title}</Link>
            <Form action={update(post)}>...</Form>
        </>
    );
}
```

A route also knows [what its handler takes and answers with](#what-a-route-takes-and-answers-with), from the
handler's signature:

```rust
pub async fn update(mut post: Post, Valid(input): Valid<UpdatePost>) -> laravel::Result<Json<Post>> { .. }
```

```ts
const saved = await send(update(post), { title: 'Renamed' }); // An `UpdatePost` goes in, and a `Post` comes back.
```

## Installation

```shell
cargo add laravel-rust-typescript-bridge --git https://github.com/n7olkachev/laravel-rust-typescript-bridge
```

Register the provider in `src/app.rs`:

```rust
Application::configure()
    .with_providers(|providers| {
        providers.add(laravel_rust_typescript_bridge::TypeScriptBridgeServiceProvider);
    })
```

Then generate the TypeScript:

```shell
cargo run -- ts:generate
```

It writes `types.ts`, `runtime.ts`, a file per route module under `routes/`, and an `index.ts` that exports them all,
to `resources/js/generated`. The files are meant to be committed. Add the directory to the `ignorePatterns` of `lint`
and `fmt` in `vite.config.ts`, since nobody edits them.

## Types

Derive `TypeScript` on any type that derives `Serialize` or `Deserialize`. The derive reads the type's serde
attributes, so the TypeScript describes the JSON that the type becomes: `rename`, `rename_all`, `skip`, `flatten`,
`default`, `skip_serializing_if`, `transparent`, and the four enum representations (`tag`, `content`, `untagged`, and
serde's default).

A type is exported when it derives `TypeScript` in your `app` crate, along with every type it refers to.

| Rust | TypeScript |
| --- | --- |
| `String`, `char`, `Uuid`, `Ulid`, `Decimal` | `string` |
| `Timestamp`, `ZonedDateTime`, `civil::Date`, and the other date types | `string` |
| `i8` to `i32`, `u8` to `u32`, `f32`, `f64` | `number` |
| `i64`, `u64`, `i128`, `u128` | `number`, or `bigint` or `string` with `TS_BRIDGE_INT64` |
| `bool` | `boolean` |
| `Option<T>` | `T \| null` |
| `Vec<T>`, slices, sets | `T[]` |
| `(A, B)`, `[T; 2]` | `[A, B]`, `[T, T]` |
| `HashMap<String, V>`, `BTreeMap<String, V>` | `Record<string, V>` |
| A map keyed by an enum | `Partial<Record<Status, V>>` |
| `serde_json::Value` | `unknown` |
| `Paginator<T>`, `SimplePaginator<T>`, `CursorPaginator<T>` | An interface of the same name |
| `UploadedFile` | `File` |
| `db::Json<T>`, `Box<T>`, `Arc<T>` | `T` |

### Models

On a `#[model]`, every column is a property. A relation is an optional property, because it's in the JSON only when
the query loaded it, beside the keys that `with_count` and `with_exists` add:

```ts
export interface User {
    id: number;
    name: string;
    posts?: Post[];
    posts_count?: number;
    posts_exists?: boolean;
    roles?: (Role & { join: Membership })[];
}
```

`PasswordHash`, `RememberToken`, and `Encrypted` fields are never exported. A `#[morph]` enum is the union of its
models, and a `#[join_row]` struct is the `join` of a `BelongsToMany` relation.

### Request input

On a `#[laravel::input]` or a `#[laravel::query]`, a property is optional when the request may leave it out: a
`Sometimes<T>`, an `Option<T>`, or a field with a default. A `Sometimes<Option<T>>` is `name?: T | null`, which says
both that it may be absent and that it may clear the column.

<p align="center">
  <img alt="A form input and a query string in Rust, each beside its generated TypeScript interface" src="docs/screenshots/inputs.png" width="100%" />
</p>

### Attributes

On a type:

- `#[ts(rename = "Name")]` names the type.
- `#[ts(namespace = "Admin")]` puts it in `export namespace Admin { .. }`.
- `#[ts(readonly)]` makes every property `readonly`.
- `#[ts(input)]`, `#[ts(query)]`, `#[ts(model)]`, and `#[ts(output)]` say what the type is, when the derive can't tell.
- `#[ts(relations = "basic")]` leaves a model's `_count` and `_exists` keys out, and `"none"` leaves its relations out.
- `#[ts(no_register)]` exports the type only when another type refers to it.

On a field:

- `#[ts(type = "Record<string, unknown>")]` writes the property's type yourself.
- `#[ts(optional)]`, `#[ts(nullable)]`, `#[ts(readonly)]`, `#[ts(rename = "name")]`, and `#[ts(skip)]`.

Two types that would have the same TypeScript name are an error that names both, rather than one silently replacing
the other. Rename one, or give it a namespace.

## Routes

Every route with a handler gets a helper, named after the handler and grouped by its module, so the handler
`app::http::handlers::posts::show` is `show` in `routes/posts.ts`. A page registered with `route.inertia(..)` is named
after its component. Views, closures, fallbacks, redirects, the health check, and the framework's own routes are left
out.

```ts
import { index, show, update } from '@/generated/routes/posts';

show(post);                       // { url: '/posts/1', method: 'get' }
show.url(post);                   // '/posts/1'
update.patch(post);               // { url: '/posts/1', method: 'patch' }
update.form(post);                // { action: '/posts/1?_method=PUT', method: 'post' }
index({ query: { page: 2 } });    // { url: '/posts?page=2', method: 'get' }
```

<p align="center">
  <img alt="Every way to call a route helper, with the URL and method that each call returns" src="docs/screenshots/routes.png" width="100%" />
</p>

A parameter is its value, or an object that has it: a model for `{post}`, or anything with a `slug` for
`{post:slug}`. Optional parameters, wildcards, and domains work as they do in `route!`. A parameter of the wrong name,
a missing parameter, or a method the route doesn't answer is a type error.

The `{ url, method }` that a helper returns is what Inertia's `<Link>`, `<Form>`, `router`, and `useForm` take. A plain
HTML form takes `update.form(post)`, which sends any method but `GET` through `POST` and `_method`.

A whole application's routes are also one object:

```ts
import { routes } from '@/generated';

routes.posts.show(post);
```

### What a route takes and answers with

A handler's signature says what it takes from a request and what it answers with. Add `#[typed]` to the function that
registers your routes, and each route is exported with those types:

```rust
use laravel::prelude::*;
use laravel_rust_typescript_bridge::typed;

#[typed]
pub fn routes(route: &mut Router) {
    route.get("/posts", posts::index);
    route.post("/posts", posts::store);
    route.delete("/posts/{post}", posts::destroy);
}
```

```rust
pub async fn index(Query(filters): Query<PostFilters>) -> laravel::Result<Json<Paginator<Post>>> { .. }

pub async fn store(Valid(input): Valid<StorePost>) -> laravel::Result<Created<Post>> { .. }

pub async fn destroy(post: Post) -> laravel::Result<NoContent> { .. }
```

```ts
// resources/js/generated/routes/posts.ts
const index = defineRoute<never, ['get', 'head'], { query: PostFilters; output: Paginator<Post> }>(..);
const store = defineRoute<never, ['post'], { input: StorePost; output: Post }>(..);
const destroy = defineRoute<destroy$Args, ['delete'], { output: void }>(..);
```

The handlers stay as they are. The bridge reads each signature as its route is registered:

| In the handler's signature | The route's |
| --- | --- |
| A `Valid<T>`, `ValidRequest<T>`, or `Json<T>` argument | `input`, which is `T` |
| A `Query<T>` argument | `query`, which is `T` |
| It returns `Json<T>` or `Created<T>` | `output`, which is `T` |
| It returns `NoContent`, `()`, or a `StatusCode` | `output`, which is `void` |
| It returns a `String` or a `&str` | `output`, which is `string` |
| It returns a `Page`, a `Redirect`, or a view | No `output`. The helper's documentation says which |

`laravel::Result<T>` and a tuple such as `(StatusCode, Json<T>)` are read through, and a handler that returns
`impl IntoResponse` has the type that it really returns. A type appears in a route's types when it derives
`TypeScript`. One that doesn't is `unknown`, and `ts:generate` lists those.

`RouteInput`, `RouteQuery`, and `RouteOutput` give a route's types, from its helper or from what the helper returns:

```tsx
import { useForm } from '@inertiajs/react';
import { store } from '@/generated/routes/posts';
import type { RouteInput, RouteOutput } from '@/generated';

const form = useForm<RouteInput<typeof store>>({ title: '', body: '', status: 'draft' });
form.submit(store());

type Created = RouteOutput<typeof store>; // Post
```

A helper's `query` is typed by the handler's `Query<T>`. The keys that the handler reads are checked, and other keys
are allowed, since a paginator reads `page` on its own:

```ts
index({ query: { status: 'draft', page: 2 } });
index({ query: { status: 'deleted' } }); // A type error: not a status.
```

`send` requests a route with `fetch`, and returns what the route answers with:

```ts
import { index, show, store } from '@/generated/routes/posts';
import { RouteError, send } from '@/generated';

const page = await send(index({ query: { status: 'draft' } })); // Paginator<Post>
const post = await send(show(1)); // Post

try {
    await send(store(), { title: '', body: '', status: 'draft' }); // The input must be a `StorePost`.
} catch (error) {
    if (error instanceof RouteError && error.status === 422) {
        error.errors.title; // ['The title field is required.']
    }
}
```

It sends the input as JSON, as form data when the input holds a file, or in the query string of a `GET` request. It
sends Laravel's CSRF token from the `XSRF-TOKEN` cookie with the application's own requests, and takes the options
of `fetch`, and another `fetch`, as its third argument. No content is `undefined`, and text is a string.

<p align="center">
  <img alt="Calls through the generated helpers, each with the type that tsc infers for it, and two mistakes with the errors that tsc reports" src="docs/screenshots/typed.png" width="100%" />
</p>

`#[typed]` finds the handlers that are passed by name to `get`, `post`, `put`, `patch`, `delete`, `options`, `any`,
`on`, and `fallback`, to a `Resource`'s actions, and to `resource!`. Anywhere else, pass a handler through `typed`:

```rust
route.get("/health", typed(health::show));
```

## Keeping it up to date

In CI, fail the build when the files don't match the Rust code:

```shell
cargo run -- ts:generate --check
```

<p align="center">
  <img alt="The ts:generate command writing five files, and its --check option failing after a model changed" src="docs/screenshots/check.png" width="720" />
</p>

During development, generate whenever the Rust code changes. Add a script beside the other `dev:` scripts in
`package.json`, and run it from `dev` with the others:

```json
"dev:types": "nodemon --watch src --ext rs --delay 300ms --exec \"cargo run --quiet -- ts:generate\""
```

A file is written only when its contents change, so Vite reloads only when something did. To generate without
another process, call `generate_in_local` from `src/main.rs`. It writes the files each time the application starts in
the `local` environment.

## Configuration

Set these in `.env`, or change `TypeScriptBridgeConfig` in `with_config`:

| Variable | Default | |
| --- | --- | --- |
| `TS_BRIDGE_OUT` | `resources/js/generated` | The directory to write to |
| `TS_BRIDGE_LAYOUT` | `modular` | `single` writes one `index.ts` |
| `TS_BRIDGE_CRATES` | `app` | The crates whose types are exported |
| `TS_BRIDGE_TYPES`, `TS_BRIDGE_ROUTES` | `true` | Whether to write each |
| `TS_BRIDGE_ROUTE_TYPES` | `true` | Whether a route's helper carries what its handler takes and answers with |
| `TS_BRIDGE_INCLUDE_PREFIXES` | | Export only the routes under these URIs |
| `TS_BRIDGE_EXCLUDE_PREFIXES` | `/vendor` | Leave out the routes under these URIs |
| `TS_BRIDGE_EXCLUDE_URIS` | `/up` | Leave out these routes |
| `TS_BRIDGE_STRIP_HANDLER_PREFIXES` | | Handler paths to leave off, besides `app::http::handlers::` |
| `TS_BRIDGE_PACKAGES` | | The packages whose types and routes are included |
| `TS_BRIDGE_INT64` | `number` | `bigint` or `string` |
| `TS_BRIDGE_READONLY` | `false` | Make every property `readonly` |
| `TS_BRIDGE_RELATION_AGGREGATES` | `true` | Give relations their `_count` and `_exists` keys |
| `TS_BRIDGE_MANIFEST` | `false` | Also write the types and routes as JSON |
| `TS_BRIDGE_AUTO` | `true` | Whether `generate_in_local` writes when the application starts locally |

## Packages

A package with a frontend of its own, such as an admin panel, generates that frontend's types and routes with a
`Bridge`, and checks them in a test:

```rust
fn bridge(app: &Application) -> Bridge {
    Bridge::new()
        .discover_crate(env!("CARGO_CRATE_NAME"))
        .routes_from_app(app)
        .include_route_prefix("/admin")
        .strip_uri_prefix("/admin")
        .strip_handler_prefix("my_admin::http::handlers::")
        .single_file()
}

#[test]
fn the_frontends_types_are_up_to_date() {
    bridge(&app()).assert_up_to_date("frontend/src/generated");
}
```

An application mounts a package wherever it likes, so the routes are exported without the path they're mounted
under, and the frontend sets it once:

```ts
import { routes, setRouteBase } from './generated';

setRouteBase(bootstrap.base_path);
routes.resources.index('users'); // { url: '/back-office/api/resources/users', method: 'get' }
```

A package whose types or routes an application's own frontend uses offers them with `contribute!`. The application
includes them by naming the package in `TS_BRIDGE_PACKAGES`.

The types and routes are also data. `Bridge::manifest` returns them, and `ts:generate --manifest` writes them to
`bridge-manifest.json`, with each type's fields, each field's validation rules, each route's parameters, and what
each route's handler takes and answers with.

## Development

The test suite type-checks the generated TypeScript with `tsc` and runs it with Node. One test serves a real
application, and has Node send it requests through the generated helpers, to compare what the application answers
with what the generated types say. Run `npm install` once in the repository's root, and use Node 22.18 or later.
Without them, those tests are skipped.

```shell
git clone https://github.com/n7olkachev/laravel-rust-typescript-bridge
cd laravel-rust-typescript-bridge
npm install
cargo test
cargo run --example blog -- /tmp/blog-ts   # The blog in the screenshots, as files to read.
```

## License

MIT. This is an independent package, and isn't affiliated with Laravel.
