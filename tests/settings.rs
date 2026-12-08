use std::collections::BTreeMap;

use laravel::config::Env;
use laravel::db::Json;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel_rust_settings::{Setting, Settings, SettingsServiceProvider, get, save};
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct GeneralSettings {
    site_name: String,
    site_active: bool,
    tracking_id: Option<String>,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            site_name: "Laravel".into(),
            site_active: true,
            tracking_id: None,
        }
    }
}

impl Settings for GeneralSettings {
    const GROUP: &'static str = "general";
}

fn app() -> Application {
    Application::configure()
        .replace_env(Env::from_iter([
            ("APP_ENV", "testing".to_owned()),
            ("DB_CONNECTION", "primary".to_owned()),
            ("DATABASE_URL", "sqlite::memory:".to_owned()),
            // base64 of 32 x "a", the key the PHP fixtures below were encrypted with.
            (
                "APP_KEY",
                "base64:YWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWE=".to_owned(),
            ),
        ]))
        .with_providers(|providers| {
            providers.add(SettingsServiceProvider);
        })
        .refresh_database()
        .create()
}

#[tokio::test]
async fn missing_rows_read_as_defaults_and_save_round_trips() -> laravel::Result<()> {
    app()
        .scope(async || {
            assert_eq!(get::<GeneralSettings>().await?, GeneralSettings::default());

            let changed = GeneralSettings {
                site_name: "Acme".into(),
                site_active: false,
                tracking_id: Some("G-123".into()),
            };
            save(&changed).await?;
            assert_eq!(get::<GeneralSettings>().await?, changed);
            assert_eq!(Setting::query().get().await?.len(), 3);

            save(&GeneralSettings::default()).await?;
            assert_eq!(get::<GeneralSettings>().await?, GeneralSettings::default());
            assert_eq!(
                Setting::query().get().await?.len(),
                3,
                "upserts, no duplicates"
            );
            Ok::<(), laravel::Error>(())
        })
        .await
}

#[tokio::test]
async fn reads_rows_written_like_spatie_and_keeps_locked_ones() -> laravel::Result<()> {
    app()
        .scope(async || {
            // spatie stores json_encode($value) per property; other groups are ignored.
            create!(Setting {
                group: "general".to_owned(),
                name: "site_name".to_owned(),
                payload: Json(json!("From PHP")),
            })
            .await?;
            create!(Setting {
                group: "other".to_owned(),
                name: "site_active".to_owned(),
                payload: Json(json!(false)),
            })
            .await?;
            let settings = get::<GeneralSettings>().await?;
            assert_eq!(settings.site_name, "From PHP");
            assert!(settings.site_active);

            let mut row = Setting::query()
                .filter(Setting::name.eq("site_name"))
                .first()
                .await?
                .unwrap();
            update!(row { locked: true }).await?;
            save(&GeneralSettings::default()).await?;
            assert_eq!(get::<GeneralSettings>().await?.site_name, "From PHP");
            Ok::<(), laravel::Error>(())
        })
        .await
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct SecretSettings {
    webhook_url: String,
    webhooks: BTreeMap<String, String>,
    visible: BTreeMap<String, String>,
}

impl Settings for SecretSettings {
    const GROUP: &'static str = "secret";
    const ENCRYPTED: &'static [&'static str] = &["webhook_url", "webhooks"];
}

#[tokio::test]
async fn encrypted_properties_are_shared_with_php() -> laravel::Result<()> {
    app()
        .scope(async || {
            // Laravel's encrypt($value) output, made by PHP with the test APP_KEY.
            for (name, payload) in [
                ("webhook_url", "eyJpdiI6InpEZW4yenE1cUNFNGpPejJFSVR3eUE9PSIsInZhbHVlIjoiRGFaZ0V6Z1Y5dWh6Q3JKaEtDcHlhSWt6aVwvQW9WR2pDSGtwNG9RY1FYdWluUzI0UTZuUHR6SnJkbzdTYjhVXC9rS2d5Y0ZoRmF4TFJsRzdRMGZZVDB1UT09IiwibWFjIjoiMmZiMGY0NGJjNjI2M2U3Yjc3ODdmMDcyNTljODEwNWY3NjQxYjEyNDZjOWI5ZjUzZmYwMTk2NmU0N2ZjZmU5ZSIsInRhZyI6IiJ9"),
                ("webhooks", "eyJpdiI6InVienhNbnhuSzJaMTFBOUFcLzBaVEhnPT0iLCJ2YWx1ZSI6Ino3enh0YzBkVlA5djltSFNSc1krdHUzMDMxTmg3S0owRGRvcEhDQldtZ2hDUU10SVo3MmpMQjYwNzVaTENlRTVudmdWbG45TmV3TVg4eWVTR3RqanZ3PT0iLCJtYWMiOiI3NjA5NGIyZTAwZjY3ZjI2MWY3Y2IwN2Q3MGFkMzVjYzhkMTZlODA3YmQxMjRhMGRmNGE4YjZmMjM5Nzc1YTBmIiwidGFnIjoiIn0="),
            ] {
                create!(Setting {
                    group: "secret".to_owned(),
                    name: name.to_owned(),
                    payload: Json(json!(payload)),
                })
                .await?;
            }
            // PHP stores an empty array as [], even for a map.
            create!(Setting {
                group: "secret".to_owned(),
                name: "visible".to_owned(),
                payload: Json(json!([])),
            })
            .await?;

            let mut settings = get::<SecretSettings>().await?;
            assert_eq!(settings.webhook_url, "https://discord.com/api/webhooks/1/secret");
            assert_eq!(settings.webhooks["ERROR"], "https://e");

            settings.webhook_url = "https://new".into();
            save(&settings).await?;
            let row = Setting::query()
                .filter(Setting::name.eq("webhook_url"))
                .first()
                .await?
                .unwrap();
            let stored = row.payload.0.as_str().unwrap().to_owned();
            assert!(!stored.contains("new"), "stored encrypted");
            assert_eq!(
                laravel::crypt::decrypt_string(&stored)?,
                r#"s:11:"https://new";"#
            );
            assert_eq!(get::<SecretSettings>().await?, settings);
            Ok::<(), laravel::Error>(())
        })
        .await
}
