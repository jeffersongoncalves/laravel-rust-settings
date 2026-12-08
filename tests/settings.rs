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
