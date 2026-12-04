//! The Web Push channel, ported from the PHP package's `ChannelTest`, `HasPushSubscriptionsTest`,
//! `MessageTest`, and `VapidKeysGenerateCommandTest` where they map. Push services are faked
//! with the framework's HTTP client fake; payloads are decrypted to check RFC 8291.

use std::sync::OnceLock;

use base64ct::{Base64UrlUnpadded, Encoding as _};
use laravel::event;
use laravel::http::client;
use laravel::model::{Model as _, create, model};
use laravel::notification::{self, Receives};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel_notification_channels::NotificationChannelsServiceProvider;
use laravel_notification_channels::webpush::{
    ContentEncoding, HasPushSubscriptions, NotificationFailed, NotificationSent, PushRoute, PushSubscription, Urgency,
    VapidKeys, WebPush, WebPushMessage, create_vapid_keys,
};
use serde_json::{Value, json};
use web_push_native::p256::SecretKey;
use web_push_native::p256::elliptic_curve::sec1::ToEncodedPoint as _;

laravel::db::migrations!(fn test_migrations = "tests/database/migrations");

#[model]
pub struct User {
    pub id: i64,
    pub name: String,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl HasPushSubscriptions for User {}

impl Receives<WebPush> for User {
    fn route(&self) -> Option<PushRoute> {
        Some(self.push_route())
    }
}

pub struct TestNotification;

#[laravel::notification]
impl TestNotification {
    #[via(WebPush)]
    fn webpush(&self, _user: &User) -> WebPushMessage {
        WebPushMessage::new()
            .title("Title")
            .body("Body")
            .action("Title", "action")
            .data(json!({ "id": 1 }))
            .ttl(3600)
            .urgency(Urgency::High)
            .topic("invoices")
    }
}

fn vapid() -> &'static VapidKeys {
    static KEYS: OnceLock<VapidKeys> = OnceLock::new();
    KEYS.get_or_init(create_vapid_keys)
}

fn create_app() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("DATABASE_URL", "sqlite::memory:"),
            ("VAPID_PUBLIC_KEY", vapid().public_key.as_str()),
            ("VAPID_PRIVATE_KEY", vapid().private_key.as_str()),
            ("VAPID_SUBJECT", "mailto:test@example.com"),
        ])
        .with_providers(|providers| {
            providers.add(NotificationChannelsServiceProvider);
        })
        .with_migrations(test_migrations())
        .refresh_database()
        .create()
}

/// A browser's subscription keys.
struct Browser {
    secret: SecretKey,
    auth: [u8; 16],
}

impl Browser {
    fn new(seed: u8) -> Self {
        Self {
            secret: SecretKey::from_slice(&[seed; 32]).unwrap(),
            auth: [seed; 16],
        }
    }

    fn public_key(&self) -> String {
        Base64UrlUnpadded::encode_string(self.secret.public_key().as_affine().to_encoded_point(false).as_bytes())
    }

    fn auth_token(&self) -> String {
        Base64UrlUnpadded::encode_string(&self.auth)
    }

    fn decrypt(&self, body: &[u8]) -> Value {
        let auth = web_push_native::Auth::clone_from_slice(&self.auth);
        let plain = web_push_native::decrypt(body.to_vec(), &self.secret, &auth).unwrap();
        serde_json::from_slice(&plain).unwrap()
    }
}

async fn make_user(name: &str) -> User {
    create!(User { name: name }).await.unwrap()
}

#[laravel::test(app = create_app)]
async fn it_creates_updates_and_deletes_subscriptions(_app: Application) -> laravel::Result<()> {
    let user = make_user("Taylor").await;
    let other = make_user("Other").await;

    let subscription = user
        .update_push_subscription("https://push.example.com/1", Some("key"), Some("token"), None)
        .await?;
    assert_eq!(subscription.subscribable_id, user.id);
    assert_eq!(subscription.subscribable_type, User::META.morph);
    assert!(user.owns_push_subscription(&subscription));
    assert!(!other.owns_push_subscription(&subscription));

    // Same owner: updated in place.
    let updated = user
        .update_push_subscription(
            "https://push.example.com/1",
            Some("key2"),
            Some("token2"),
            Some(ContentEncoding::Aes128gcm),
        )
        .await?;
    assert_eq!(updated.id, subscription.id);
    let stored = PushSubscription::find_by_endpoint("https://push.example.com/1")
        .await?
        .unwrap();
    assert_eq!(stored.public_key.as_deref(), Some("key2"));
    assert_eq!(stored.content_encoding, Some(ContentEncoding::Aes128gcm));

    // Another owner takes the endpoint over: the old row is deleted.
    let taken = other
        .update_push_subscription("https://push.example.com/1", Some("key3"), Some("token3"), None)
        .await?;
    assert_ne!(taken.id, subscription.id);
    assert_eq!(user.push_subscriptions().count().await?, 0);
    assert_eq!(other.push_subscriptions().count().await?, 1);

    other.delete_push_subscription("https://push.example.com/1").await?;
    assert_eq!(other.push_subscriptions().count().await?, 0);
    Ok(())
}

#[laravel::test(app = create_app)]
async fn it_encrypts_signs_and_sends_to_every_subscription(_app: Application) -> laravel::Result<()> {
    let user = make_user("Taylor").await;
    let browser = Browser::new(7);
    user.update_push_subscription(
        "https://push.example.com/abc",
        Some(&browser.public_key()),
        Some(&browser.auth_token()),
        None,
    )
    .await?;

    let http = client::fake().with("push.example.com/*", client::response().status(201));
    let events = event::fake();

    notification::to(&user).send(TestNotification).await?;

    http.assert_sent_count(1);
    let request = http.sent().into_iter().next().unwrap();
    assert_eq!(request.url(), "https://push.example.com/abc");
    assert_eq!(request.header("content-encoding"), Some("aes128gcm"));
    assert_eq!(request.header("ttl"), Some("3600"));
    assert_eq!(request.header("urgency"), Some("high"));
    assert_eq!(request.header("topic"), Some("invoices"));
    let authorization = request.header("authorization").unwrap();
    assert!(authorization.starts_with("vapid t="));
    assert!(authorization.ends_with(&format!("k={}", vapid().public_key)));
    assert_eq!(
        browser.decrypt(request.body()),
        json!({
            "title": "Title",
            "actions": [{ "title": "Title", "action": "action" }],
            "body": "Body",
            "data": { "id": 1 },
        })
    );
    events.assert_dispatched_times::<NotificationSent>(1);
    Ok(())
}

#[laravel::test(app = create_app)]
async fn it_deletes_expired_subscriptions(_app: Application) -> laravel::Result<()> {
    let user = make_user("Taylor").await;
    let browser = Browser::new(9);
    for endpoint in ["https://push.example.com/gone", "https://push.example.com/busy"] {
        user.update_push_subscription(endpoint, Some(&browser.public_key()), Some(&browser.auth_token()), None)
            .await?;
    }
    let events = event::fake();

    let _http = client::fake()
        .with("push.example.com/gone", 410)
        .with("push.example.com/busy", 500);

    notification::to(&user).send(TestNotification).await?;

    let endpoints: Vec<String> = user
        .push_subscriptions()
        .get()
        .await?
        .into_iter()
        .map(|subscription| subscription.endpoint)
        .collect();
    assert_eq!(endpoints, ["https://push.example.com/busy"]);
    let mut failed: Vec<_> = events
        .dispatched::<NotificationFailed>()
        .into_iter()
        .map(|event| (event.subscription.endpoint.clone(), event.status, event.expired))
        .collect();
    failed.sort();
    assert_eq!(
        failed,
        [
            ("https://push.example.com/busy".to_owned(), Some(500), false),
            ("https://push.example.com/gone".to_owned(), Some(410), true),
        ]
    );
    Ok(())
}

#[laravel::test(app = create_app)]
async fn nothing_is_sent_without_subscriptions(_app: Application) -> laravel::Result<()> {
    let user = make_user("Taylor").await;
    let http = client::fake();
    notification::to(&user).send(TestNotification).await?;
    http.assert_nothing_sent();
    Ok(())
}

#[test]
fn the_message_payload_matches_php() {
    let message = WebPushMessage::new()
        .title("Title")
        .body("Body")
        .icon("/icon.png")
        .badge("/badge.png")
        .image("/image.png")
        .dir("rtl")
        .lang("en")
        .tag("tag")
        .renotify(true)
        .require_interaction(true)
        .vibrate([1, 2])
        .action_with_icon("View", "view", "/view.png");
    assert_eq!(
        Value::Object(message.to_array()),
        json!({
            "title": "Title",
            "actions": [{ "title": "View", "action": "view", "icon": "/view.png" }],
            "badge": "/badge.png",
            "body": "Body",
            "dir": "rtl",
            "icon": "/icon.png",
            "image": "/image.png",
            "lang": "en",
            "renotify": true,
            "requireInteraction": true,
            "tag": "tag",
            "vibrate": [1, 2],
        })
    );
    // `array_filter` drops `false`.
    assert!(
        !WebPushMessage::new()
            .renotify(false)
            .to_array()
            .contains_key("renotify")
    );
}

#[test]
fn it_generates_vapid_keys() {
    let keys = create_vapid_keys();
    assert_eq!(Base64UrlUnpadded::decode_vec(&keys.public_key).unwrap().len(), 65);
    assert_eq!(Base64UrlUnpadded::decode_vec(&keys.private_key).unwrap().len(), 32);
}

#[laravel::test(app = create_app)]
async fn the_vapid_command_shows_keys(app: Application) {
    app.command("webpush:vapid --show")
        .await
        .assert_successful()
        .assert_output_contains("VAPID_PUBLIC_KEY=")
        .assert_output_contains("VAPID_PRIVATE_KEY=");
}
