//! `WebPushChannel` and `ReportHandler`.

use base64ct::{Base64UrlUnpadded, Encoding as _};
use laravel::event::Event;
use laravel::http::client;
use laravel::notification;
use web_push_native::jwt_simple::algorithms::ES256KeyPair;
use web_push_native::{Auth, WebPushBuilder, p256};

use super::config::WebPushConfig;
use super::message::WebPushMessage;
use super::subscription::{ContentEncoding, PushRoute, PushSubscription};
use super::vapid;

/// The PHP library's default `TTL`: four weeks.
const DEFAULT_TTL: u32 = 2_419_200;

/// Sends a [`WebPushMessage`] to every push subscription of a notifiable: `WebPushChannel`.
///
/// Each push service's answer becomes a [`NotificationSent`] or [`NotificationFailed`] event, as
/// PHP's `ReportHandler` does, and a subscription that has expired (`404` or `410`) is deleted. A
/// failed push doesn't fail the send.
#[derive(Debug, Clone, Copy)]
pub struct WebPush;

#[notification::channel(name = "webpush")]
impl WebPush {
    async fn send(route: PushRoute, message: WebPushMessage) -> laravel::Result<()> {
        deliver(route, message).await
    }
}

/// A push service accepted the message: `Events\NotificationSent`.
#[derive(Debug, Clone, Event)]
pub struct NotificationSent {
    /// The subscription the message went to.
    pub subscription: PushSubscription,
    /// The message.
    pub message: WebPushMessage,
    /// The push service's status code.
    pub status: u16,
}

/// A push service refused the message, or it couldn't be sent: `Events\NotificationFailed`.
#[derive(Debug, Clone, Event)]
pub struct NotificationFailed {
    /// The subscription the message was for. When [`expired`](Self::expired) is `true`, it has
    /// been deleted.
    pub subscription: PushSubscription,
    /// The message.
    pub message: WebPushMessage,
    /// The push service's status code, or `None` when no response arrived.
    pub status: Option<u16>,
    /// Why the message failed: `MessageSentReport::getReason`.
    pub reason: String,
    /// Whether the subscription has expired (`404` or `410`): `isSubscriptionExpired`.
    pub expired: bool,
}

struct Vapid {
    key_pair: ES256KeyPair,
    subject: String,
}

async fn deliver(route: PushRoute, message: WebPushMessage) -> laravel::Result<()> {
    let subscriptions = PushSubscription::query()
        .filter(PushSubscription::subscribable_type.eq(route.subscribable_type))
        .filter(PushSubscription::subscribable_id.eq(route.subscribable_id))
        .get()
        .await?;
    if subscriptions.is_empty() {
        return Ok(());
    }

    let config = laravel::config().section::<WebPushConfig>().clone();
    let vapid = match (config.vapid_public_key.as_deref(), config.vapid_private_key.as_deref()) {
        (Some(public), Some(private)) if !public.is_empty() && !private.is_empty() => Some(Vapid {
            key_pair: vapid::key_pair(private)?,
            subject: config
                .vapid_subject
                .filter(|subject| !subject.is_empty())
                .unwrap_or_else(|| laravel::config().app.url.clone()),
        }),
        _ => None,
    };
    let payload = serde_json::to_vec(&message.to_array())?;

    for subscription in subscriptions {
        let outcome = push(&subscription_ref(&subscription), &payload, &message, vapid.as_ref()).await;
        report(subscription, &message, outcome).await?;
    }

    Ok(())
}

/// What a push needs from a subscription.
struct Target {
    endpoint: String,
    public_key: Option<String>,
    auth_token: Option<String>,
    content_encoding: Option<ContentEncoding>,
}

fn subscription_ref(subscription: &PushSubscription) -> Target {
    Target {
        endpoint: subscription.endpoint.clone(),
        public_key: subscription.public_key.clone(),
        auth_token: subscription.auth_token.clone(),
        content_encoding: subscription.content_encoding,
    }
}

enum Outcome {
    Sent(u16),
    Failed { status: Option<u16>, reason: String },
}

async fn push(target: &Target, payload: &[u8], message: &WebPushMessage, vapid: Option<&Vapid>) -> Outcome {
    let request = match encrypt(target, payload, vapid) {
        Ok(request) => request,
        Err(reason) => return Outcome::Failed { status: None, reason },
    };

    let options = message.get_options();
    let mut pending = client::post(&target.endpoint);
    for (name, value) in request.headers() {
        if name == http::header::CONTENT_TYPE || name == http::header::CONTENT_LENGTH || name.as_str() == "ttl" {
            continue;
        }
        if let Ok(value) = value.to_str() {
            pending = pending.header(name.as_str(), value);
        }
    }
    pending = pending.header("TTL", options.ttl.unwrap_or(DEFAULT_TTL).to_string());
    if let Some(urgency) = options.urgency {
        pending = pending.header("Urgency", urgency.as_str());
    }
    if let Some(topic) = &options.topic {
        pending = pending.header("Topic", topic);
    }

    match pending.body(request.into_body(), "application/octet-stream").await {
        Ok(response) if response.successful() => Outcome::Sent(response.status().as_u16()),
        Ok(response) => Outcome::Failed {
            status: Some(response.status().as_u16()),
            reason: format!(
                "{} {}",
                response.status().as_u16(),
                response.status().canonical_reason().unwrap_or_default()
            ),
        },
        Err(error) => Outcome::Failed {
            status: error.response().map(|response| response.status().as_u16()),
            reason: error.to_string(),
        },
    }
}

/// Encrypt the payload for the subscription (RFC 8291, `aes128gcm`) and sign it with VAPID.
fn encrypt(target: &Target, payload: &[u8], vapid: Option<&Vapid>) -> Result<http::Request<Vec<u8>>, String> {
    if target.content_encoding == Some(ContentEncoding::Aesgcm) {
        return Err("the legacy `aesgcm` content encoding isn't supported; the browser must resubscribe".to_owned());
    }
    let endpoint: http::Uri = target
        .endpoint
        .parse()
        .map_err(|error| format!("invalid endpoint: {error}"))?;
    let public_key = target
        .public_key
        .as_deref()
        .ok_or("the subscription has no public key")?;
    let public_key = Base64UrlUnpadded::decode_vec(public_key.trim_end_matches('='))
        .ok()
        .and_then(|bytes| p256::PublicKey::from_sec1_bytes(&bytes).ok())
        .ok_or("the subscription's public key is invalid")?;
    let auth = target
        .auth_token
        .as_deref()
        .and_then(|token| Base64UrlUnpadded::decode_vec(token.trim_end_matches('=')).ok())
        .and_then(|bytes| Auth::try_from(bytes).ok())
        .ok_or("the subscription's auth token is invalid")?;

    let builder = WebPushBuilder::new(endpoint, public_key, auth);
    match vapid {
        Some(vapid) => builder.with_vapid(&vapid.key_pair, &vapid.subject).build(payload),
        None => builder.build(payload),
    }
    .map_err(|error| error.to_string())
}

/// `ReportHandler::handleReport`.
async fn report(subscription: PushSubscription, message: &WebPushMessage, outcome: Outcome) -> laravel::Result<()> {
    match outcome {
        Outcome::Sent(status) => {
            laravel::event::dispatch(NotificationSent {
                subscription,
                message: message.clone(),
                status,
            })
            .await?;
        }
        Outcome::Failed { status, reason } => {
            let expired = matches!(status, Some(404 | 410));
            if expired {
                subscription.clone().delete().await?;
            }
            laravel::event::dispatch(NotificationFailed {
                subscription,
                message: message.clone(),
                status,
                reason,
                expired,
            })
            .await?;
        }
    }
    Ok(())
}
