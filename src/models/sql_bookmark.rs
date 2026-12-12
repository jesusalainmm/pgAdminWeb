use laravel::crypt::Encrypted;
use laravel::model::model;
use laravel::time::Timestamp;

/// Bookmarks a login may keep.
pub const MAX_BOOKMARKS: usize = 200;

/// A script saved by name. It is kept as written, so it can be run again, and encrypted.
#[model]
pub struct SqlBookmark {
    pub id: i64,
    pub owner: String,
    pub name: String,
    pub database_name: String,
    #[serde(skip)]
    pub script: Encrypted<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl SqlBookmark {
    pub async fn of(owner: &str) -> laravel::Result<Vec<SqlBookmark>> {
        SqlBookmark::query()
            .filter(SqlBookmark::owner.eq(owner))
            .order_by(SqlBookmark::name)
            .get()
            .await
            .map(|bookmarks| bookmarks.into_iter().collect())
    }
}
