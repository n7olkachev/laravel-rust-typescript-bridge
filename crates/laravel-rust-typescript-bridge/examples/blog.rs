//! A small blog exported to TypeScript: its models, form inputs, page props, and routes.
//!
//! ```shell
//! cargo run --example blog -- /tmp/blog-ts            # a file per route module
//! cargo run --example blog -- /tmp/blog-ts --single   # one index.ts
//! ```

use laravel::Application;
use laravel::config::Env;
use laravel::hash::PasswordHash;
use laravel::model::{BelongsTo, BelongsToMany, HasMany, model};
use laravel::pagination::Paginator;
use laravel::routing::{Resource, Router};
use laravel::time::Timestamp;
use laravel::validation::Sometimes;
use laravel_rust_typescript_bridge::{Bridge, TypeScript};
use serde::{Deserialize, Serialize};

/// Where a post is in its life.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, laravel::Enum, TypeScript)]
#[serde(rename_all = "snake_case")]
pub enum PostStatus {
    Draft,
    Published,
    Archived,
}

/// Someone who writes posts.
#[model]
#[derive(TypeScript)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub email_verified_at: Option<Timestamp>,
    #[serde(skip)]
    pub password: PasswordHash,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    #[has_many]
    pub posts: HasMany<Post>,
}

#[model]
#[derive(TypeScript)]
pub struct Tag {
    pub id: i64,
    pub name: String,
    pub slug: String,
}

#[model]
#[derive(TypeScript)]
pub struct Post {
    pub id: i64,
    pub user_id: i64,
    pub slug: String,
    pub title: String,
    /// The post's body, as Markdown.
    pub body: String,
    pub status: PostStatus,
    pub published_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to_many]
    pub tags: BelongsToMany<Tag>,
}

/// The form that creates a post.
#[laravel::input(fills = Post)]
#[validate(anyone)]
#[derive(TypeScript)]
pub struct StorePost {
    #[validate(required, max_length(255))]
    pub title: String,
    #[validate(required)]
    pub body: String,
    pub status: PostStatus,
    pub published_at: Option<Timestamp>,
}

/// The form that edits a post, which sends only the fields that changed.
#[laravel::input(fills = Post)]
#[validate(anyone)]
#[derive(TypeScript)]
pub struct UpdatePost {
    #[validate(required, max_length(255))]
    pub title: Sometimes<String>,
    pub body: Sometimes<String>,
    pub status: Sometimes<PostStatus>,
    pub published_at: Sometimes<Option<Timestamp>>,
}

/// The posts page's filters, read from the query string.
#[laravel::query]
#[derive(TypeScript)]
pub struct PostFilters {
    #[default]
    pub search: String,
    pub status: Option<PostStatus>,
    #[default = 1]
    pub page: u32,
}

/// The props of the `Posts/Index` page.
#[derive(Serialize, TypeScript)]
pub struct PostsIndexProps {
    pub posts: Paginator<Post>,
    pub can_create: bool,
}

/// The props of the `Posts/Show` page.
#[derive(Serialize, TypeScript)]
pub struct PostsShowProps {
    pub post: Post,
    pub related: Vec<Post>,
}

mod handlers {
    pub mod posts {
        pub async fn index() {}
        pub async fn create() {}
        pub async fn store() {}
        pub async fn show() {}
        pub async fn edit() {}
        pub async fn update() {}
        pub async fn destroy() {}
        pub async fn publish() {}
    }

    pub mod tags {
        pub async fn show() {}
    }

    pub mod archive {
        pub async fn index() {}
    }
}

fn routes(route: &mut Router) {
    use handlers::{archive, posts, tags};

    route.inertia("/", "Home");
    route.resource(
        "posts",
        Resource::new()
            .index(posts::index)
            .create(posts::create)
            .store(posts::store)
            .show(posts::show)
            .edit(posts::edit)
            .update(posts::update)
            .destroy(posts::destroy),
    );
    route.post("/posts/{post}/publish", posts::publish);
    route.get("/tags/{tag:slug}", tags::show);
    route.get("/archive/{year?}/{month?}", archive::index);
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let out = arguments.next().unwrap_or_else(|| "target/blog-ts".to_owned());
    let single = arguments.next().is_some_and(|flag| flag == "--single");

    let app = Application::configure()
        .replace_env(Env::default())
        .with_routing(|routing, _| {
            routing.web(routes);
        })
        .create();

    let mut bridge = Bridge::new()
        .discover_crate(env!("CARGO_CRATE_NAME"))
        .routes_from_app(&app)
        .strip_handler_prefix("blog::handlers::");
    if single {
        bridge = bridge.single_file();
    }

    let report = bridge.write_to(&out)?;
    for file in report.written.iter().chain(&report.unchanged) {
        println!("{out}/{}", file.display());
    }

    Ok(())
}
