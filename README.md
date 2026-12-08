![Laravel Rust Settings](banners/laravel-rust-settings.png)

# Laravel Rust Settings

[![Release](https://img.shields.io/github/v/release/jeffersongoncalves/laravel-rust-settings?style=flat-square)](https://github.com/jeffersongoncalves/laravel-rust-settings/releases)
[![Tests](https://img.shields.io/github/actions/workflow/status/jeffersongoncalves/laravel-rust-settings/tests.yml?branch=main&label=tests&style=flat-square)](https://github.com/jeffersongoncalves/laravel-rust-settings/actions/workflows/tests.yml)
[![License](https://img.shields.io/github/license/jeffersongoncalves/laravel-rust-settings?style=flat-square)](LICENSE.md)

Strongly typed settings stored in the database for [Laravel for Rust](https://laravel.com/rust). A settings group is a plain serde struct with a `Default`. Read it with `get`, change it, store it with `save`.

Inspired by [spatie/laravel-settings](https://github.com/spatie/laravel-settings) and **table-compatible with it**: same `settings` table, one row per property, the payload being the JSON-encoded value. A PHP app using spatie/laravel-settings and a Rust app using this crate can share the same database.

> Laravel for Rust is in beta (0.x). This crate follows it and may break with it until 1.0.

## How it differs from spatie/laravel-settings

- **Defaults live in `Default`, not in settings migrations.** A property without a row reads as its default, so there is nothing to seed. `save` writes the rows.
- **No settings repositories or casts.** Field types are whatever serde handles.
- **Locked properties** (`locked = true`) are read normally and left alone by `save`, like in spatie. Lock or unlock them on the `Setting` model.

## Installation

```toml
[dependencies]
jeffersongoncalves-laravel-rust-settings = "0.1"
serde = { version = "1", features = ["derive"] }
```

The crate enables `laravel-rust`'s `database` feature. Your app picks the driver (`database-sqlite`, `database-mysql` or `database-postgres`).

```rust
use laravel_rust_settings::SettingsServiceProvider;

Application::configure()
    .with_providers(|providers| {
        providers.add(SettingsServiceProvider);
    })
```

The provider registers the `settings` table migration: it runs with `cargo run -- migrate`, and does nothing when a PHP app already created the table.

## Usage

```rust
use laravel_rust_settings::{Settings, get, save};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub struct GeneralSettings {
    pub site_name: String,
    pub site_active: bool,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self { site_name: "Laravel".into(), site_active: true }
    }
}

impl Settings for GeneralSettings {
    const GROUP: &'static str = "general";
}

let mut settings = get::<GeneralSettings>().await?; // defaults + stored rows
settings.site_name = "Acme".into();
save(&settings).await?; // one row per field, upserted
```

`Setting` is the model behind the table (`group`, `name`, `locked`, `payload`), for admin screens or to lock a property:

```rust
use laravel_rust_settings::Setting;

Setting::query().filter(Setting::group.eq("general")).get().await?;
```

### Encrypted properties

List them in `ENCRYPTED`, like spatie's `encrypted()`. They are stored as Laravel's `encrypt($value)` output (`APP_KEY`, PHP-serialized value), so a PHP app with the same `APP_KEY` reads them too, and the other way round.

```rust
impl Settings for DiscordSettings {
    const GROUP: &'static str = "discord";
    const ENCRYPTED: &'static [&'static str] = &["webhook_url"];
}
```

PHP writes an empty array as `[]`: it reads as an empty map for map fields.

## Errors

`get` fails when the query fails, a stored payload doesn't fit its field type or an encrypted one can't be decrypted. `save` fails when a query or an encryption fails.

## Testing

```bash
cargo test
```

The tests use `refresh_database` with SQLite. On Windows, sqlx can't rebuild the per-test database URL from a drive-letter path. Run the tests in CI or in Linux/WSL instead.

## License

The MIT License (MIT). See [LICENSE](LICENSE.md).
