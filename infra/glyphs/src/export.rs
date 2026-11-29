use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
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
    failing: AtomicBool,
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
            failing: AtomicBool::new(false),
        }
    }

    fn send(&self, body: &[u8]) -> Result<Response<Bytes>, HttpError> {
        let sent = self
            .agent
            .post(&self.url)
            .header("content-type", "application/x-protobuf")
            .header("authorization", &self.authorization)
            .send(body);
        let status = sent.map(|response| response.status().as_u16());
        let failed = !matches!(status, Ok(200..=299));
        if self.failing.swap(failed, Ordering::Relaxed) != failed {
            match &status {
                _ if !failed => log("metrics export recovered"),
                Ok(code) => log(&format!("metrics export failing: status {code}")),
                Err(_) => log("metrics export failing: no response from the receiver"),
            }
        }
        let code = status.map_err(|_| HttpError::from("no response from the receiver"))?;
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
