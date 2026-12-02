//! A small blog exported to TypeScript: its models, form inputs, page props, and routes, each
//! with the types of what its handler takes and answers with.
//!
//! ```shell
//! cargo run --example blog -- /tmp/blog-ts            # a file per route module
//! cargo run --example blog -- /tmp/blog-ts --single   # one index.ts
//! ```

use laravel::Application;
use laravel::auth::{Authenticatable, RememberToken};
use laravel::config::Env;
use laravel::hash::PasswordHash;
use laravel::http::{Created, NoContent};
use laravel::inertia::{self, Page, props};
use laravel::model::{BelongsTo, BelongsToMany, HasMany, create, model, update};
use laravel::pagination::Paginator;
use laravel::prelude::*;
use laravel::routing::resource;
use laravel::time::Timestamp;
use laravel::validation::Sometimes;
use laravel_rust_typescript_bridge::{Bridge, TypeScript, typed};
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
#[derive(Authenticatable, TypeScript)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub email_verified_at: Option<Timestamp>,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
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
#[validate(authenticated)]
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
#[validate(authenticated)]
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
    use super::*;

    /// The blog's pages, which Inertia renders, and the forms that they submit.
    pub mod posts {
        use super::*;

        pub async fn index(Query(filters): Query<PostFilters>) -> laravel::Result<Page> {
            let mut posts = Post::query().filter(Post::title.contains(&filters.search));
            if let Some(status) = filters.status {
                posts = posts.filter(Post::status.eq(status));
            }
            let posts = posts.order_by(Post::created_at.desc()).paginate(15).await?;

            Ok(inertia::render(
                "Posts/Index",
                PostsIndexProps {
                    posts,
                    can_create: true,
                },
            ))
        }

        pub async fn create() -> Page {
            inertia::render("Posts/Create", ())
        }

        pub async fn store(
            Authenticated(user): Authenticated<User>,
            Valid(input): Valid<StorePost>,
        ) -> laravel::Result<Redirect> {
            let slug = input.title.slug();
            let post = create!(Post {
                user: &user,
                slug,
                ..input
            })
            .await?;

            Ok(redirect!(show, &post))
        }

        pub async fn show(post: Post) -> laravel::Result<Page> {
            let related = Post::query()
                .filter(Post::user_id.eq(post.user_id) & Post::id.ne(post.id))
                .limit(3)
                .get()
                .await?;

            Ok(inertia::render("Posts/Show", PostsShowProps { post, related }))
        }

        pub async fn edit(post: Post) -> Page {
            inertia::render("Posts/Edit", props! { post })
        }

        pub async fn update(mut post: Post, Valid(input): Valid<UpdatePost>) -> laravel::Result<Redirect> {
            update!(post { ..input }).await?;

            Ok(redirect!(show, &post))
        }

        pub async fn destroy(post: Post) -> laravel::Result<Redirect> {
            post.delete().await?;

            Ok(redirect!(index))
        }

        pub async fn publish(mut post: Post) -> laravel::Result<Redirect> {
            update!(post {
                status: PostStatus::Published,
                published_at: laravel::now(),
            })
            .await?;

            Ok(Redirect::back())
        }
    }

    pub mod tags {
        use super::*;

        pub async fn show(tag: Tag) -> Page {
            inertia::render("Tags/Show", props! { tag })
        }
    }

    pub mod archive {
        use super::*;

        pub async fn index() -> Page {
            inertia::render("Archive", ())
        }
    }

    /// The same posts as JSON, for a client that isn't a page of the blog.
    pub mod api {
        use super::*;

        pub mod posts {
            use super::*;

            pub async fn index(Query(filters): Query<PostFilters>) -> laravel::Result<Json<Paginator<Post>>> {
                let posts = Post::query()
                    .filter(Post::title.contains(&filters.search))
                    .order_by(Post::created_at.desc())
                    .paginate(15)
                    .await?;

                Ok(Json(posts))
            }

            pub async fn show(post: Post) -> Json<Post> {
                Json(post)
            }

            pub async fn store(
                Authenticated(user): Authenticated<User>,
                Valid(input): Valid<StorePost>,
            ) -> laravel::Result<Created<Post>> {
                let slug = input.title.slug();
                let post = create!(Post {
                    user: &user,
                    slug,
                    ..input
                })
                .await?;

                Ok(Created(post))
            }

            pub async fn update(mut post: Post, Valid(input): Valid<UpdatePost>) -> laravel::Result<Json<Post>> {
                update!(post { ..input }).await?;

                Ok(Json(post))
            }

            pub async fn destroy(post: Post) -> laravel::Result<NoContent> {
                post.delete().await?;

                Ok(NoContent)
            }
        }
    }
}

/// The pages. `#[typed]` reads the signature of each handler that the function registers.
#[typed]
fn web(route: &mut Router) {
    use handlers::{archive, posts, tags};

    route.inertia("/", "Home");
    resource!(posts);
    route.post("/posts/{post}/publish", posts::publish);
    route.get("/tags/{tag:slug}", tags::show);
    route.get("/archive/{year?}/{month?}", archive::index);
}

/// The API, under `/api`.
#[typed]
fn api(route: &mut Router) {
    use handlers::api::posts;

    resource!(posts::{index, show, store, update, destroy});
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let out = arguments.next().unwrap_or_else(|| "target/blog-ts".to_owned());
    let single = arguments.next().is_some_and(|flag| flag == "--single");

    let app = Application::configure()
        .replace_env(Env::default())
        .with_routing(|routing, _| {
            routing.web(web).api(api);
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
