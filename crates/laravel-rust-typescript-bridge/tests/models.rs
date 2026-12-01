//! What `#[derive(TypeScript)]` emits for Laravel's models: their columns, their relations, and
//! the types that hold their columns.

#![allow(dead_code)]

use laravel::auth::RememberToken;
use laravel::crypt::Encrypted;
use laravel::db;
use laravel::hash::PasswordHash;
use laravel::model::{
    BelongsTo, BelongsToMany, HasMany, HasManyThrough, HasOne, MorphMany, MorphTo, MorphType, join_row, model, morph,
};
use laravel::numeric::Decimal;
use laravel::pagination::{CursorPaginator, Paginator};
use laravel::time::Timestamp;
use laravel::validation::Sometimes;
use laravel_rust_typescript_bridge::ir::{RelationKind, TypeDefKind, TypeSource};
use laravel_rust_typescript_bridge::{Bridge, TypeScript};
use serde::{Deserialize, Serialize};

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, laravel::Enum, TypeScript)]
#[serde(rename_all = "snake_case")]
#[ts(no_register)]
pub enum ArticleStatus {
    Draft,
    Published,
}

/// A JSON column.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, db::Json, TypeScript)]
#[ts(no_register)]
pub struct ArticleMeta {
    pub reading_minutes: u32,
    pub featured: bool,
}

/// Columns that a model holds as one field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, db::Embed, TypeScript)]
#[ts(no_register)]
pub struct Seo {
    pub title: String,
    pub description: Option<String>,
}

/// The join table's own columns.
#[join_row(table = "role_user")]
#[derive(TypeScript)]
#[ts(no_register)]
pub struct Membership {
    pub assigned_by: Option<i64>,
    pub expires_at: Option<Timestamp>,
}

#[model]
#[derive(TypeScript)]
#[ts(no_register)]
pub struct Role {
    pub id: i64,
    pub name: String,
}

#[model]
#[derive(TypeScript)]
#[ts(no_register)]
pub struct Profile {
    pub id: i64,
    pub author_id: i64,
    pub bio: String,
}

/// Someone who writes articles.
#[model]
#[derive(TypeScript)]
#[ts(no_register)]
pub struct Author {
    pub id: i64,
    pub name: String,
    pub email: String,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    #[serde(skip)]
    pub api_token: Option<Encrypted<String>>,
    pub created_at: Timestamp,
    #[has_one]
    pub profile: HasOne<Option<Profile>>,
    #[has_many]
    pub articles: HasMany<Article>,
    #[has_many_through(Author::articles, Article::comments)]
    pub comments: HasManyThrough<Comment>,
    #[belongs_to_many]
    pub roles: BelongsToMany<Role, Membership>,
    #[belongs_to_many(table = "author_role")]
    pub plain_roles: BelongsToMany<Role>,
}

#[model]
#[derive(TypeScript)]
#[ts(no_register)]
pub struct Video {
    pub id: i64,
    pub title: String,
}

/// What a comment may be on.
#[allow(clippy::large_enum_variant)]
#[morph]
#[derive(TypeScript)]
#[ts(no_register)]
pub enum Commentable {
    Article(Article),
    Video(Video),
}

#[model]
#[derive(TypeScript)]
#[ts(no_register)]
pub struct Comment {
    pub id: i64,
    pub article_id: i64,
    pub body: String,
    pub commentable_type: MorphType<Commentable>,
    pub commentable_id: i64,
    #[morph_to]
    pub commentable: MorphTo<Commentable>,
}

#[model]
#[derive(TypeScript)]
#[ts(no_register)]
pub struct Article {
    pub id: i64,
    pub author_id: i64,
    pub editor_id: Option<i64>,
    pub title: String,
    pub status: ArticleStatus,
    pub price: Option<Decimal>,
    pub meta: db::Json<ArticleMeta>,
    #[embed]
    pub seo: Seo,
    pub published_at: Option<Timestamp>,
    #[belongs_to]
    pub author: BelongsTo<Author>,
    #[belongs_to]
    pub editor: BelongsTo<Option<Author>>,
    #[has_many]
    pub comments: HasMany<Comment>,
    #[morph_many(Comment::commentable)]
    pub reactions: MorphMany<Comment>,
}

/// A model that renames its keys, which its relations' keys follow.
#[model(table = "teams")]
#[derive(TypeScript)]
#[serde(rename_all = "camelCase")]
#[ts(no_register)]
pub struct Team {
    pub id: i64,
    pub display_name: String,
    pub owner_id: i64,
    #[belongs_to(foreign_key = "owner_id")]
    pub team_owner: BelongsTo<Author>,
    #[has_many(foreign_key = "author_id")]
    pub team_articles: HasMany<Article>,
}

#[laravel::input(fills = Article)]
#[validate(anyone)]
#[derive(TypeScript)]
#[ts(no_register)]
pub struct UpdateArticle {
    #[validate(required, max_length(255))]
    pub title: Sometimes<String>,
    pub status: Sometimes<ArticleStatus>,
    pub published_at: Sometimes<Option<Timestamp>>,
}

#[derive(Serialize, TypeScript)]
#[ts(no_register)]
pub struct ArticlesIndexProps {
    pub articles: Paginator<Article>,
    pub feed: CursorPaginator<Article>,
    pub featured: Option<Author>,
}

#[test]
fn a_model_has_its_columns_and_the_relations_a_query_may_load() {
    let bridge = Bridge::new()
        .register::<ArticlesIndexProps>()
        .register::<UpdateArticle>();
    let manifest = bridge.manifest();
    let ts = types(bridge);

    // Secrets and the model's hidden connection never reach TypeScript. A relation is present only
    // when a query loaded it, beside what `with_count` and `with_exists` computed.
    assert_has(
        &ts,
        "/** Someone who writes articles. */
export interface Author {
    id: number;
    name: string;
    email: string;
    created_at: string;
    profile?: Profile | null;
    profile_exists?: boolean;
    articles?: Article[];
    articles_count?: number;
    articles_exists?: boolean;
    comments?: Comment[];
    comments_count?: number;
    comments_exists?: boolean;
    roles?: (Role & { join: Membership })[];
    roles_count?: number;
    roles_exists?: boolean;
    plain_roles?: Role[];
    plain_roles_count?: number;
    plain_roles_exists?: boolean;
}
",
    );
    assert_has(
        &ts,
        "export interface Article {
    id: number;
    author_id: number;
    editor_id: number | null;
    title: string;
    status: ArticleStatus;
    price: string | null;
    meta: ArticleMeta;
    seo: Seo;
    published_at: string | null;
    author?: Author;
    author_exists?: boolean;
    editor?: Author | null;
    editor_exists?: boolean;
    comments?: Comment[];
    comments_count?: number;
    comments_exists?: boolean;
    reactions?: Comment[];
    reactions_count?: number;
    reactions_exists?: boolean;
}
",
    );
    assert_has(
        &ts,
        "export interface Comment {
    id: number;
    article_id: number;
    body: string;
    commentable_type: string;
    commentable_id: number;
    commentable?: Commentable;
    commentable_exists?: boolean;
}
",
    );
    // A `#[morph]` enum serializes as the model it holds.
    assert_has(
        &ts,
        "/** What a comment may be on. */\nexport type Commentable = Article | Video;\n",
    );
    assert_has(
        &ts,
        "/** The join table's own columns. */
export interface Membership {
    assigned_by: number | null;
    expires_at: string | null;
}
",
    );
    assert_has(&ts, "export type ArticleStatus = 'draft' | 'published';\n");
    assert_has(
        &ts,
        "export interface ArticleMeta {\n    reading_minutes: number;\n    featured: boolean;\n}\n",
    );
    assert_has(
        &ts,
        "export interface Seo {\n    title: string;\n    description: string | null;\n}\n",
    );

    // Pages of models, and the input that fills one.
    assert_has(
        &ts,
        "export interface ArticlesIndexProps {
    articles: Paginator<Article>;
    feed: CursorPaginator<Article>;
    featured: Author | null;
}
",
    );
    assert_has(&ts, "export interface CursorPaginator<T> {\n    data: T[];\n");
    assert_has(
        &ts,
        "export interface UpdateArticle {
    title?: string;
    status?: ArticleStatus;
    published_at?: string | null;
}
",
    );

    for secret in ["password", "remember_token", "api_token", "__connection"] {
        assert!(!ts.contains(secret), "`{secret}` leaked into:\n{ts}");
    }

    // The manifest knows which types are models, and which fields are relations.
    let author = manifest.types.iter().find(|def| def.name == "Author").unwrap();
    assert_eq!(author.source, TypeSource::Model);
    assert_eq!(author.rust_path(), "models::Author");
    let TypeDefKind::Struct { fields, .. } = &author.kind else {
        panic!("a struct");
    };
    let relation = |name: &str| fields.iter().find(|field| field.name == name).unwrap().meta.relation;
    assert_eq!(relation("id"), None);
    assert_eq!(relation("profile"), Some(RelationKind::Single));
    assert_eq!(relation("articles"), Some(RelationKind::List));
    assert_eq!(relation("roles"), Some(RelationKind::ManyToMany));
    assert_eq!(
        manifest
            .types
            .iter()
            .find(|def| def.name == "UpdateArticle")
            .unwrap()
            .source,
        TypeSource::Input
    );
}

#[test]
fn a_models_relation_keys_follow_its_rename_rule() {
    let ts = types(Bridge::new().register::<Team>());

    assert_has(
        &ts,
        "export interface Team {
    id: number;
    displayName: string;
    ownerId: number;
    teamOwner?: Author;
    teamOwnerExists?: boolean;
    teamArticles?: Article[];
    teamArticlesCount?: number;
    teamArticlesExists?: boolean;
}
",
    );
}

/// A model whose TypeScript leaves its relations' computed keys out.
#[model(table = "authors")]
#[derive(TypeScript)]
#[ts(no_register, rename = "AuthorSummary", relations = "basic")]
pub struct BasicAuthor {
    pub id: i64,
    #[has_many(foreign_key = "author_id")]
    pub articles: HasMany<Article>,
}

/// A model whose TypeScript is its columns alone.
#[model(table = "authors")]
#[derive(TypeScript)]
#[ts(no_register, rename = "AuthorRow", relations = "none")]
pub struct ColumnsOnlyAuthor {
    pub id: i64,
    #[has_many(foreign_key = "author_id")]
    pub articles: HasMany<Article>,
}

/// A model that always has its relations' computed keys.
#[model(table = "authors")]
#[derive(TypeScript)]
#[ts(no_register, rename = "AuthorStats", relations = "with_aggregates")]
pub struct CountedAuthor {
    pub id: i64,
    #[has_many(foreign_key = "author_id")]
    pub articles: HasMany<Article>,
}

#[test]
fn relation_keys_can_be_left_out_for_every_model_or_for_one() {
    let bridge = || {
        Bridge::new()
            .register::<Author>()
            .register::<BasicAuthor>()
            .register::<ColumnsOnlyAuthor>()
            .register::<CountedAuthor>()
    };

    let ts = types(bridge());
    assert_has(
        &ts,
        "export interface AuthorSummary {\n    id: number;\n    articles?: Article[];\n}\n",
    );
    assert_has(&ts, "export interface AuthorRow {\n    id: number;\n}\n");
    assert_has(
        &ts,
        "    articles?: Article[];\n    articles_count?: number;\n    articles_exists?: boolean;\n    comments?:",
    );

    // Without the computed keys, a model that asks for them still has them.
    let ts = types(bridge().relation_aggregates(false));
    assert_has(
        &ts,
        "    profile?: Profile | null;\n    articles?: Article[];\n    comments?: Comment[];\n",
    );
    assert_has(
        &ts,
        "export interface AuthorStats {
    id: number;
    articles?: Article[];
    articles_count?: number;
    articles_exists?: boolean;
}
",
    );
}
