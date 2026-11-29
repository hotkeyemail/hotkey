use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use opentelemetry::KeyValue;
use opentelemetry::metrics::{Meter, MeterProvider};
use opentelemetry_http::{Bytes, HttpClient, HttpError, Request, Response};
use opentelemetry_otlp::{MetricExporter, Protocol, RetryPolicy, WithExportConfig, WithHttpConfig};
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::metrics::{PeriodicReader, SdkMeterProvider, Temporality};

use crate::build_info::BUILD;
use crate::metrics::{Counter, Gauges, Metrics, latency_bounds_seconds};
use crate::ops::GaugeSource;

pub const INTERVAL: Duration = Duration::from_secs(60);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(3);
const RESPONSE_LIMIT: u64 = 64 * 1024;
#[derive(Clone, Copy, Eq, PartialEq)]
enum Delivery {
    Accepted,
    Incomplete,
    Status(u16),
    NoResponse,
}

impl Delivery {
    fn same_kind(self, other: Self) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }

    fn line(self) -> String {
        match self {
            Self::Accepted => "metrics export recovered".to_owned(),
            Self::Incomplete => {
                "metrics export incomplete: the receiver rejected data, warned or sent an unreadable reply"
                    .to_owned()
            }
            Self::Status(code) => format!("metrics export failing: status {code}"),
            Self::NoResponse => "metrics export failing: no response from the receiver".to_owned(),
        }
    }
}

const COUNTERS: [(Counter, &str, &str, &str); 5] = [
    (Counter::Requests, "glyphs.requests", "{request}", "outcome"),
    (
        Counter::Sources,
        "glyphs.request.sources",
        "{request}",
        "source",
    ),
    (
        Counter::CacheLookups,
        "glyphs.cache.lookups",
        "{lookup}",
        "cache",
    ),
    (Counter::Failures, "glyphs.failures", "{failure}", "failure"),
    (
        Counter::ClientRequests,
        "glyphs.client.requests",
        "{request}",
        "client",
    ),
];

type GaugeReader = fn(Gauges) -> usize;

const GAUGES: [(&str, &str, GaugeReader); 4] = [
    ("glyphs.cache.entries", "{entry}", |gauges| {
        gauges.cache_entries
    }),
    ("glyphs.cache.size", "By", |gauges| gauges.cache_bytes),
    ("glyphs.lookups.active", "{lookup}", |gauges| {
        gauges.lookups_in_flight
    }),
    ("glyphs.rate_limit.clients", "{client}", |gauges| {
        gauges.clients_tracked
    }),
];

enum Value<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
    Fixed,
}

fn varint(data: &mut &[u8]) -> Option<u64> {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let (&byte, rest) = data.split_first()?;
        *data = rest;
        if shift == 63 && byte > 1 {
            return None;
        }
        value |= u64::from(byte & 0x7f) << shift;
        if byte < 0x80 {
            return Some(value);
        }
    }
    None
}

fn take<'a>(data: &mut &'a [u8], length: usize) -> Option<&'a [u8]> {
    let (head, rest) = data.split_at_checked(length)?;
    *data = rest;
    Some(head)
}

fn field<'a>(data: &mut &'a [u8]) -> Option<(u64, Value<'a>)> {
    let key = varint(data)?;
    if key >> 3 == 0 {
        return None;
    }
    let value = match key & 7 {
        0 => Value::Varint(varint(data)?),
        1 => take(data, 8).map(|_| Value::Fixed)?,
        2 => {
            let length = usize::try_from(varint(data)?).ok()?;
            Value::Bytes(take(data, length)?)
        }
        5 => take(data, 4).map(|_| Value::Fixed)?,
        _ => return None,
    };
    Some((key >> 3, value))
}

fn accepts_everything(mut reply: &[u8]) -> Option<bool> {
    let (mut rejected, mut warned) = (0, false);
    while !reply.is_empty() {
        if let (1, Value::Bytes(mut partial_success)) = field(&mut reply)? {
            while !partial_success.is_empty() {
                match field(&mut partial_success)? {
                    (1, Value::Varint(count)) => rejected = count,
                    (2, Value::Bytes(message)) => warned = !message.is_empty(),
                    _ => {}
                }
            }
        }
    }
    Some(rejected == 0 && !warned)
}

#[derive(Clone)]
pub struct ExportSettings {
    pub url: String,
    pub token: String,
    pub interval: Duration,
}

impl fmt::Debug for ExportSettings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ExportSettings")
            .field("interval", &self.interval)
            .finish_non_exhaustive()
    }
}

struct Transport {
    agent: ureq::Agent,
    url: String,
    authorization: String,
    delivery: Mutex<Delivery>,
}

impl fmt::Debug for Transport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Transport").finish_non_exhaustive()
    }
}

impl Transport {
    fn new(url: String, token: &str) -> Self {
        let config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .proxy(None)
            .tls_config(
                ureq::tls::TlsConfig::builder()
                    .provider(ureq::tls::TlsProvider::NativeTls)
                    .build(),
            )
            .user_agent(format!("HotkeyGlyphs/{}", BUILD.version))
            .timeout_global(Some(REQUEST_TIMEOUT))
            .max_response_header_size(16 * 1024)
            .build();
        Self {
            agent: ureq::Agent::new_with_config(config),
            url,
            authorization: format!("Bearer {token}"),
            delivery: Mutex::new(Delivery::Accepted),
        }
    }

    fn deliver(&self, body: &[u8]) -> (Delivery, Option<u16>) {
        let sent = self
            .agent
            .post(&self.url)
            .header("content-type", "application/x-protobuf")
            .header("authorization", &self.authorization)
            .send(body);
        let Ok(mut response) = sent else {
            return (Delivery::NoResponse, None);
        };
        let code = response.status().as_u16();
        if !response.status().is_success() {
            return (Delivery::Status(code), Some(code));
        }
        match response
            .body_mut()
            .with_config()
            .limit(RESPONSE_LIMIT)
            .read_to_vec()
        {
            Ok(reply) if accepts_everything(&reply) == Some(true) => {
                (Delivery::Accepted, Some(code))
            }
            Ok(_) => (Delivery::Incomplete, Some(code)),
            Err(_) => (Delivery::NoResponse, None),
        }
    }

    fn send(&self, body: &[u8]) -> Result<Response<Bytes>, HttpError> {
        let (delivery, code) = self.deliver(body);
        let previous = std::mem::replace(
            &mut *self.delivery.lock().unwrap_or_else(PoisonError::into_inner),
            delivery,
        );
        if !previous.same_kind(delivery) {
            log(&delivery.line());
        }
        let code = code.ok_or_else(|| HttpError::from("no response from the receiver"))?;
        Ok(Response::builder().status(code).body(Bytes::new())?)
    }
}

impl HttpClient for Transport {
    fn send_bytes<'client, 'future>(
        &'client self,
        request: Request<Bytes>,
    ) -> Pin<Box<dyn Future<Output = Result<Response<Bytes>, HttpError>> + Send + 'future>>
    where
        'client: 'future,
        Self: 'future,
    {
        Box::pin(async move { self.send(request.body()) })
    }
}

fn log(line: &str) {
    eprintln!("glyphs: {line}");
}

fn resource() -> Resource {
    Resource::builder_empty()
        .with_service_name("glyphs")
        .with_attributes([
            KeyValue::new("service.version", BUILD.version),
            KeyValue::new("glyphs.build.commit", BUILD.commit),
        ])
        .build()
}

fn observe_counters(meter: &Meter, metrics: &Arc<Metrics>) {
    for (counter, name, unit, attribute) in COUNTERS {
        let metrics = Arc::clone(metrics);
        meter
            .u64_observable_counter(name)
            .with_unit(unit)
            .with_callback(move |observer| {
                for (value, count) in metrics.counter_totals(counter) {
                    observer.observe(count, &[KeyValue::new(attribute, value)]);
                }
            })
            .build();
    }
}

fn observe_gauges(meter: &Meter, source: &Arc<dyn GaugeSource>) {
    for (name, unit, read) in GAUGES {
        let source = Arc::clone(source);
        meter
            .u64_observable_gauge(name)
            .with_unit(unit)
            .with_callback(move |observer| {
                let value = u64::try_from(read(source.gauges())).unwrap_or(u64::MAX);
                observer.observe(value, &[]);
            })
            .build();
    }
}

pub struct Exporter {
    provider: SdkMeterProvider,
}

impl Exporter {
    pub fn start(settings: ExportSettings, source: &Arc<dyn GaugeSource>) -> Option<Self> {
        let exporter = MetricExporter::builder()
            .with_http()
            .with_http_client(Transport::new(settings.url.clone(), &settings.token))
            .with_protocol(Protocol::HttpBinary)
            .with_endpoint(settings.url)
            .with_timeout(REQUEST_TIMEOUT)
            .with_retry_policy(RetryPolicy::disabled())
            .with_temporality(Temporality::Cumulative)
            .build();
        let Ok(exporter) = exporter else {
            log("metrics export disabled: the exporter could not start");
            return None;
        };
        let provider = SdkMeterProvider::builder()
            .with_resource(resource())
            .with_reader(
                PeriodicReader::builder(exporter)
                    .with_interval(settings.interval)
                    .build(),
            )
            .build();
        let meter = provider.meter("glyphs");
        observe_counters(&meter, source.metrics());
        observe_gauges(&meter, source);
        let duration = meter
            .f64_histogram("glyphs.request.duration")
            .with_unit("s")
            .with_boundaries(latency_bounds_seconds())
            .build();
        source
            .metrics()
            .observe_latency(move |latency| duration.record(latency.as_secs_f64(), &[]));
        Some(Self { provider })
    }

    pub async fn stop(self) {
        let (done, finished) = tokio::sync::oneshot::channel();
        let flush = std::thread::Builder::new().spawn(move || {
            let _ = done.send(self.provider.shutdown().is_ok());
        });
        let flushed = flush.is_ok()
            && matches!(
                tokio::time::timeout(SHUTDOWN_TIMEOUT, finished).await,
                Ok(Ok(true))
            );
        if !flushed {
            log("final metrics export did not complete");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::accepts_everything;

    #[test]
    fn replies_that_report_nothing_are_full_success() {
        for reply in [
            &b""[..],
            b"\x0a\x00",
            b"\x0a\x02\x08\x00",
            b"\x0a\x02\x12\x00",
            b"\x0a\x04\x12\x00\x08\x00",
            b"\x0a\x00\x0a\x00",
            b"\x0a\x02\x18\x07",
            b"\x10\x01",
            b"\x19\x00\x00\x00\x00\x00\x00\x00\x00",
            b"\x25\x00\x00\x00\x00",
        ] {
            assert_eq!(accepts_everything(reply), Some(true), "{reply:?}");
        }
    }

    #[test]
    fn rejected_points_and_warnings_are_not_full_success() {
        for reply in [
            &b"\x0a\x0b\x08\x80\x80\x80\x80\x80\x80\x80\x80\x80\x01"[..],
            b"\x0a\x02\x08\x03",
            b"\x0a\x03\x08\x80\x01",
            b"\x0a\x03\x12\x01w",
            b"\x0a\x02\x08\x03\x0a\x00",
        ] {
            assert_eq!(accepts_everything(reply), Some(false), "{reply:?}");
        }
    }

    #[test]
    fn malformed_replies_are_unreadable() {
        for reply in [
            &b"\x0a"[..],
            b"\x0a\x05\x08",
            b"\x0a\x02\x08\x80",
            b"\x0b",
            b"\x00\x00",
            b"\x02\x00",
            b"\x0a\x02\x00\x00",
            b"\x08\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\x01",
            b"\x0a\x0b\x08\x80\x80\x80\x80\x80\x80\x80\x80\x80\x02",
            b"<html>",
        ] {
            assert_eq!(accepts_everything(reply), None, "{reply:?}");
        }
    }
}
