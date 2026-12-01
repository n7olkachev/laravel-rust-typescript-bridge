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
`bridge-manifest.json`, with each type's fields, each field's validation rules, and each route's parameters.

## Development

The test suite type-checks the generated TypeScript with `tsc` and runs it with Node. Run `npm install` once in the
repository's root, and use Node 22.18 or later. Without them, those tests are skipped.

```shell
git clone https://github.com/n7olkachev/laravel-rust-typescript-bridge
cd laravel-rust-typescript-bridge
npm install
cargo test
cargo run --example blog -- /tmp/blog-ts   # The blog in the screenshots, as files to read.
```

## License

MIT. This is an independent package, and isn't affiliated with Laravel.
