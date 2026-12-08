use laravel::db::AnyTransaction;

/// Same table as spatie/laravel-settings, so a PHP app and a Rust app can share it.
/// Skipped when the table already exists (created by the PHP app).
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if tx.schema().has_table("settings").await? {
        return Ok(());
    }
    tx.schema()
        .create("settings", |table| {
            table.id();
            table.string("group");
            table.string("name");
            table.boolean("locked").default(false);
            table.json("payload");
            table.timestamps();
            table.unique(["group", "name"]);
        })
        .await?;
    Ok(())
}
