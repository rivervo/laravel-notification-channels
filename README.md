# Notification channels for Laravel Rust

`laravel-notification-channels` ports four [laravel-notification-channels](https://laravel-notification-channels.com) packages to [Laravel Rust](https://crates.io/crates/laravel-rust): Web Push, Telegram, Twilio, and Firebase Cloud Messaging. Each channel is a Cargo feature, and your notifications build its messages next to their email and text messages.

> [!NOTE]
> This is a community port maintained by [Rivervo](https://github.com/rivervo). It is not an official package of the laravel-notification-channels organization. Each section below names the PHP package and version it follows. All credit for the design goes to the original authors and their contributors.

- [Installation](#installation)
- [Web Push](#web-push)
- [Telegram](#telegram)
- [Twilio](#twilio)
- [Firebase Cloud Messaging](#firebase-cloud-messaging)
- [Testing](#testing)
- [Differences from PHP](#differences-from-php)
- [Not yet ported (planned for a later release)](#not-yet-ported-planned-for-a-later-release)
- [License](#license)

## Installation

```shell
cargo add laravel-notification-channels
```

All four channels are on by default. To compile only the ones you use, turn the defaults off and pick features:

```toml
[dependencies]
laravel-notification-channels = { version = "0.3", default-features = false, features = ["telegram", "twilio"] }
```

| Feature | Channel | Ports |
| --- | --- | --- |
| `webpush` | `webpush::WebPush` | `laravel-notification-channels/webpush` 13.0.1 |
| `telegram` | `telegram::Telegram` | `laravel-notification-channels/telegram` 8.0.0 |
| `twilio` | `twilio::Twilio` | `laravel-notification-channels/twilio` 4.2.0 |
| `fcm` | `fcm::Fcm`, `fcm::FcmTopic` | `laravel-notification-channels/fcm` 6.2.0 |

Register the provider in `src/app.rs`:

```rust
Application::configure()
    .with_providers(|providers| {
        providers.add(laravel_notification_channels::NotificationChannelsServiceProvider);
    })
```

The `webpush` feature stores subscriptions in the database. Its `push_subscriptions` migration runs with your own, so run `cargo run -- migrate`. When nothing else in your application selects a database driver, enable one of the `sqlite`, `postgres`, or `mysql` features.

## Web Push

Follows **`laravel-notification-channels/webpush` 13.0.1**. Payloads are encrypted with `aes128gcm` (RFC 8291) and signed with VAPID (RFC 8292) by the pure-Rust [`web-push-native`](https://crates.io/crates/web-push-native) crate, which only builds the request; the request itself goes through Laravel's HTTP client, so `client::fake()` intercepts it.

### Configuration

Generate the VAPID keys once; the command writes them to `.env`:

```shell
cargo run -- webpush:vapid
cargo run -- webpush:vapid --show   # print them instead
```

```ini
VAPID_PUBLIC_KEY=BNc...
VAPID_PRIVATE_KEY=lQd...
VAPID_SUBJECT=mailto:you@example.com   # defaults to APP_URL
```

### Subscriptions

Implement `HasPushSubscriptions` for the notifiable model, and route the channel to it:

```rust
use laravel::notification::Receives;
use laravel_notification_channels::webpush::{HasPushSubscriptions, PushRoute, WebPush};

impl HasPushSubscriptions for User {}

impl Receives<WebPush> for User {
    fn route(&self) -> Option<PushRoute> {
        Some(self.push_route())
    }
}
```

Save the browser's subscription from your handler, and delete it when the browser unsubscribes:

```rust
user.update_push_subscription(&endpoint, Some(&keys.p256dh), Some(&keys.auth), None).await?;
user.delete_push_subscription(&endpoint).await?;
```

As in PHP, an endpoint that another model owns moves to this one.

### Sending

```rust
use laravel_notification_channels::webpush::{Urgency, WebPush, WebPushMessage};

#[notification]
impl AccountApproved {
    #[via(WebPush)]
    fn webpush(&self, _user: &User) -> WebPushMessage {
        WebPushMessage::new()
            .title("Approved!")
            .icon("/approved-icon.png")
            .body("Your account was approved!")
            .action("View account", "view_account")
            .data(serde_json::json!({ "id": self.account_id }))
            .ttl(3600)
            .urgency(Urgency::High)
    }
}
```

The message has PHP's fields: `title`, `body`, `icon`, `badge`, `image`, `actions`, `data`, `dir`, `lang`, `tag`, `renotify`, `require_interaction`, and `vibrate`. The delivery options (`options()` in PHP) are `ttl`, `urgency`, and `topic`, set together with `options(WebPushOptions { .. })` or one by one. Without a TTL, messages live four weeks, the PHP library's default.

Each push service's answer becomes a `webpush::NotificationSent` or `webpush::NotificationFailed` event. A subscription that answers `404` or `410` has expired and is deleted. A failed push doesn't fail the notification.

## Telegram

Follows **`laravel-notification-channels/telegram` 8.0.0**.

```ini
TELEGRAM_BOT_TOKEN=123456:ABC...
TELEGRAM_API_BASE_URI=https://api.telegram.org   # optional, for a proxy or local Bot API server
```

The route is the chat ID:

```rust
use laravel_notification_channels::telegram::Telegram;

impl Receives<Telegram> for User {
    fn route(&self) -> Option<String> {
        self.telegram_user_id.map(|id| id.to_string())
    }
}
```

A `#[via(Telegram)]` method returns a `TelegramMessage`, `TelegramFile`, `TelegramLocation`, or a string (as `TelegramPayload`, which all of them convert into):

```rust
use laravel_notification_channels::telegram::{TelegramMessage, TelegramPayload};

#[via(Telegram)]
fn telegram(&self, _user: &User) -> TelegramPayload {
    TelegramMessage::create("Hello there!")
        .line("Your invoice has been *PAID*")
        .line("Thank you!")
        .button("View Invoice", &self.url)
        .button_with_callback("Confirm", "confirm_invoice 42")
        .into()
}
```

- **Text**: `content`, `line`, `line_if`, `escaped_line`, `escape_markdown`, `escape_legacy_markdown`, `entities`, `link_preview_options`, and `chunk(limit)` to split long texts (the keyboard goes with the last chunk). The parse mode is legacy `Markdown` unless you call `parse_mode(ParseMode::MarkdownV2 | ParseMode::Html)` or `normal()`.
- **Keyboards**: `button`, `button_with_callback`, `button_with_web_app`, `disabled_button` (two to a row, as in PHP), `inline_button(InlineButton::url(..).columns(1).style(ButtonStyle::Success))` for the columns, style, and icon arguments, `keyboard(text, columns, request_contact, request_location)`, `keyboard_markup`, and `force_reply`.
- **Files**: `TelegramFile::create(caption)` with `photo`, `document`, `audio`, `video`, `animation`, `voice`, `video_note`, `sticker`, or `file(path_or_url_or_id, FileType::..)`. A readable local path is uploaded; a URL or file ID is sent by reference. `file_contents(bytes, type, filename)` uploads bytes, and `file_id` and `url` skip the detection.
- **Locations**: `TelegramLocation::create(latitude, longitude)` with `horizontal_accuracy`, `live_period`, `heading`, and `proximity_alert_radius`.
- **Shared**: `to` (overrides the route), `token` (another bot), `options` (any other Bot API parameter), `disable_notification`, `protect_content`, `message_thread_id`, `reply_parameters`, and `send_when`.

When Telegram answers `429`, the request is retried once after `retry_after` seconds, if that's a minute or less. Other errors fail the send with Telegram's description.

## Twilio

Follows **`laravel-notification-channels/twilio` 4.2.0**, with the same environment variables:

```ini
TWILIO_ACCOUNT_SID=ACxxxxxxxx
TWILIO_AUTH_TOKEN=xxxxxxxx
# or an API key instead of the auth token:
TWILIO_USERNAME=SKxxxxxxxx
TWILIO_PASSWORD=xxxxxxxx
TWILIO_FROM=+15555550123
TWILIO_ALPHA_SENDER=Rivervo         # optional
TWILIO_SMS_SERVICE_SID=MGxxxxxxxx   # optional Messaging Service
TWILIO_SHORTEN_URLS=false           # optional
TWILIO_DEBUG_TO=+15555550199        # optional: send everything here
TWILIO_ENABLED=true
```

```rust
use laravel_notification_channels::twilio::{Twilio, TwilioMessage, TwilioRoute, TwilioSmsMessage};

impl Receives<Twilio> for User {
    fn route(&self) -> Option<TwilioRoute> {
        // `alphanumeric_sender` is PHP's `canReceiveAlphanumericSender`.
        self.phone_number.as_deref().map(|phone| TwilioRoute::new(phone).alphanumeric_sender(true))
    }
}

#[via(Twilio)]
fn twilio(&self, _user: &User) -> TwilioMessage {
    TwilioSmsMessage::create("Your account was approved!").into()
}
```

`TwilioSmsMessage` has PHP's options (`from`, `sender`, `messaging_service_sid`, `status_callback`, `application_sid`, `max_price`, `validity_period`, `schedule_type`, `send_at`, and the rest), `TwilioMmsMessage` adds `media_url`, and `TwilioCallMessage::create(twiml_url)` makes a call with `method`, `fallback_url`, `fallback_method`, and `status_callback`. A string becomes a text message.

Errors with a code in `TwilioConfig::ignored_error_codes` are swallowed. The defaults are PHP's: 21608, 21211, 21614, and 21408; `"*"` swallows all.

## Firebase Cloud Messaging

Follows **`laravel-notification-channels/fcm` 6.2.0**. Messages go out through [`laravel-firebase`](https://crates.io/crates/laravel-firebase), so register `laravel_firebase::FirebaseServiceProvider` too and set `FIREBASE_CREDENTIALS`.

```rust
use laravel_notification_channels::fcm::{Fcm, FcmMessage, FcmNotification};

impl Receives<Fcm> for User {
    fn route(&self) -> Option<Vec<String>> {
        Some(self.fcm_tokens.clone())
    }
}

#[via(Fcm)]
fn fcm(&self, _user: &User) -> FcmMessage {
    FcmMessage::create()
        .notification(FcmNotification::create().title("Account Activated").body("Your account has been activated."))
        .data([("account_id", self.account_id.to_string())])
        .android(serde_json::json!({ "notification": { "color": "#0A0A0A" } }))
        .ios(serde_json::json!({ "payload": { "aps": { "sound": "default" } } }))
}
```

The message is sent to each token, 500 a request. A token FCM refuses doesn't fail the send; it becomes an `fcm::NotificationFailed` event with the token and FCM's error, so you can delete expired tokens. `using_project("other")` sends through another project of `config/firebase.php` (PHP's `usingClient`).

`FcmTopic` sends one message to a topic: the route's topic, or, when the route is empty, the message's `topic`.

## Testing

Every channel sends through Laravel's HTTP client, so `client::fake()` intercepts them in your tests, and `notification::fake()` records the messages your notifications build.

The crate's own suite fakes the push services, the Bot API, Twilio, and FCM; Web Push payloads are decrypted to check the encryption:

```shell
cargo test --features sqlite
```

## Differences from PHP

- **One crate, one provider**: the four packages are features of one crate with one `NotificationChannelsServiceProvider`.
- **Routes**: a channel is skipped when `Receives<..>::route` returns `None`, as with every Laravel Rust channel. PHP's Telegram channel could still send to a message's own `to` without a route, and Twilio fell back to a `phone_number` attribute; here the notifiable returns the route (Telegram's `to` still takes its place).
- **Telegram's message types** are one `TelegramPayload` enum, and **Twilio's** one `TwilioMessage` enum, because a channel takes one message type. Strings convert into both.
- **Web Push subscriptions** are loaded when the message is sent, from the morph name and key in `PushRoute`, so a queued notification sees the subscriptions of that moment, as PHP does.
- **Web Push failures** for a subscription with invalid keys become `NotificationFailed` events; PHP's library throws for them.
- **Twilio `ShortenUrls`**: sent as `ShortenUrls=true` when `TWILIO_SHORTEN_URLS` is on. PHP passes it under a key the Twilio SDK doesn't read, so the PHP package likely never sends it.
- **Twilio `status`** on calls and **`statusCallbackMethod`** on text messages are kept on the message but not sent, as the Twilio SDK drops them.
- **FCM custom fields**: `custom()` sends `android`, `apns`, `webpush`, and `fcm_options`; another key fails the send, because `laravel-firebase` builds the message from those fields. `name` isn't sent, as FCM assigns it.
- **FCM `usingClient`** is `using_project(name)`, because a queued message can't hold a client.
- **Booleans** in Telegram requests are sent as `1`/`0`, as PHP's form encoding does.

## Not yet ported (planned for a later release)

- **Web Push**: `DeclarativeWebPushMessage`, the legacy `aesgcm` content encoding (such subscriptions get a `NotificationFailed` event), `VAPID_PEM_FILE`, automatic payload padding (`WEBPUSH_AUTOMATIC_PADDING`), a custom table or connection (`WEBPUSH_DB_TABLE`, `WEBPUSH_DB_CONNECTION`), and `client_options`.
- **Telegram**: `TelegramPoll`, `TelegramContact`, `TelegramVenue`, `TelegramDice`, `TelegramMediaGroup`, `TelegramRichMessage` and its drafts, `TelegramUpdates`, the `Telegram` client facade for calling the Bot API directly, `view()` templates, `onError` callbacks, the `services.telegram.http` options, and the rarer shared setters (`business_connection_id`, `message_effect_id`, `allow_paid_broadcast`, and the like, available through `options`).
- **Twilio**: `TwilioContentTemplateMessage`.
- **All channels**: Laravel's `NotificationFailed` event for Telegram and Twilio, which Laravel Rust doesn't have yet; returning the providers' responses from the channel.

## License

MIT. See [LICENSE.md](LICENSE.md), which keeps the copyright of the original packages' authors.
