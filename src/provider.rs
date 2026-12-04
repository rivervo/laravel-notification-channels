//! The service provider: `WebPushServiceProvider`, `TelegramServiceProvider`, and
//! `TwilioProvider` in one.

use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

laravel::db::migrations!(fn migrations = "database/migrations");

/// Registers the channels' configuration and, with the `webpush` feature, the
/// `push_subscriptions` migration and the `webpush:vapid` command. The channels themselves are
/// registered with the queue by their `#[notification::channel]` attribute.
///
/// ```ignore
/// Application::configure()
///     .with_providers(|providers| {
///         providers.add(laravel_notification_channels::NotificationChannelsServiceProvider);
///     })
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct NotificationChannelsServiceProvider;

impl ServiceProvider for NotificationChannelsServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        #[cfg(feature = "webpush")]
        {
            app.migrations().add(migrations());
            app.commands().add::<crate::webpush::VapidKeysGenerate>();
        }
        let _ = app;
    }
}
