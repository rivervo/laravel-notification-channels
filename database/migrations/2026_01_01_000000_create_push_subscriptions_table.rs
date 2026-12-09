use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("push_subscriptions", |table| {
            table.big_increments("id");
            table.morphs("subscribable");
            table.string("endpoint").length(1024).charset("ascii").unique();
            table.string("public_key").nullable();
            table.string("auth_token").nullable();
            table.string("content_encoding").nullable();
            table.timestamps();
        })
        .await
}
