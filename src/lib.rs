//! Strongly typed settings stored in the database, for Laravel for Rust.
//!
//! Inspired by [spatie/laravel-settings](https://github.com/spatie/laravel-settings) and
//! table-compatible with it: one row per property in `settings(group, name, locked, payload)`,
//! the payload being the JSON-encoded value. A PHP app and a Rust app can share the table.
//!
//! A settings struct is a plain serde struct with a `Default` and a [`Settings::GROUP`]:
//! [`get`] starts from the defaults and overlays the stored rows, [`save`] writes one row per
//! field. Missing rows read as the default, so no settings migration is needed to seed them.

mod php;

use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::db::Json;
use laravel::foundation::ServiceProvider;
use laravel::model::{create, model, update};
use laravel::time::Timestamp;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

/// A group of settings: every field is one `settings` row of `GROUP`.
pub trait Settings: Serialize + DeserializeOwned + Default + Send + Sync + 'static {
    /// The `group` column, like spatie's `Settings::group()`.
    const GROUP: &'static str;

    /// Properties stored encrypted, like spatie's `Settings::encrypted()`: the payload is
    /// Laravel's `encrypt($value)` (APP_KEY, PHP-serialized value), readable by both apps.
    const ENCRYPTED: &'static [&'static str] = &[];
}

/// One stored property. `locked` properties keep their stored value on [`save`].
#[model(table = "settings")]
pub struct Setting {
    pub id: i64,
    pub group: String,
    pub name: String,
    #[default]
    pub locked: bool,
    pub payload: Json<Value>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

fn rows(group: &'static str) -> impl Future<Output = laravel::Result<Vec<Setting>>> {
    Setting::query().filter(Setting::group.eq(group)).get()
}

fn fields<T: Settings>(value: &T) -> laravel::Result<Map<String, Value>> {
    match serde_json::to_value(value)? {
        Value::Object(map) => Ok(map),
        _ => Err(laravel::Error::msg(
            "settings must serialize to a JSON object",
        )),
    }
}

/// The `T::GROUP` settings: `T::default()` overlaid with the stored rows.
///
/// # Errors
///
/// When the query fails or a stored payload doesn't fit the field type.
pub async fn get<T: Settings>() -> laravel::Result<T> {
    let mut map = fields(&T::default())?;
    for row in rows(T::GROUP).await? {
        let mut value = decoded::<T>(&row)?;
        // PHP encodes an empty map as `[]`.
        if value == Value::Array(vec![]) && map.get(&row.name).is_some_and(Value::is_object) {
            value = Value::Object(Map::new());
        }
        map.insert(row.name, value);
    }
    Ok(serde_json::from_value(Value::Object(map))?)
}

/// The row's value, decrypted when the property is in [`Settings::ENCRYPTED`].
fn decoded<T: Settings>(row: &Setting) -> laravel::Result<Value> {
    match &row.payload.0 {
        Value::String(encrypted) if T::ENCRYPTED.contains(&row.name.as_str()) => {
            php::unserialize(&laravel::crypt::decrypt_string(encrypted)?).ok_or_else(|| {
                laravel::Error::msg(format!("{}: invalid encrypted value", row.name))
            })
        }
        value => Ok(value.clone()),
    }
}

/// Store every field of `value` as a row of `T::GROUP` (locked rows are left alone).
///
/// # Errors
///
/// When a query or an encryption fails.
pub async fn save<T: Settings>(value: &T) -> laravel::Result<()> {
    let mut stored = rows(T::GROUP).await?;
    for (name, value) in fields(value)? {
        let payload = if T::ENCRYPTED.contains(&name.as_str()) {
            Value::String(laravel::crypt::encrypt_string(&php::serialize(&value))?)
        } else {
            value.clone()
        };
        match stored.iter_mut().find(|row| row.name == name) {
            Some(row) if row.locked => {}
            Some(row) if decoded::<T>(row).is_ok_and(|current| current == value) => {}
            Some(row) => {
                update!(row {
                    payload: Json(payload)
                })
                .await?;
            }
            None => {
                create!(Setting {
                    group: T::GROUP.to_owned(),
                    name,
                    payload: Json(payload),
                })
                .await?;
            }
        }
    }
    Ok(())
}

/// Registers the `settings` table migration.
pub struct SettingsServiceProvider;

impl ServiceProvider for SettingsServiceProvider {
    fn config(&self, _config: &mut Config, _env: &Env) {}

    fn register(&self, app: &mut Registrar) {
        app.migrations().add(migrations());
    }
}

laravel::db::migrations!(fn migrations = "database/migrations");
