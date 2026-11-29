//! The operator listener: health, anonymous metrics and the dashboard.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use hyper::Method;
use hyper::http::request::Parts;
use subtle::ConstantTimeEq;

use crate::metrics::{Gauges, Metrics};
use crate::serve::{Handler, Reply};

const DASHBOARD: &str = include_str!("../assets/dashboard.html");

/// The history buckets a `window=<seconds>` query asks for; all history without one.
fn window_buckets(query: Option<&str>) -> usize {
    query
        .into_iter()
        .flat_map(|query| query.split('&'))
        .filter_map(|pair| pair.strip_prefix("window="))
        .find_map(|value| value.parse::<u64>().ok())
        .map_or(crate::metrics::BUCKETS, |seconds| {
            usize::try_from(seconds.div_ceil(crate::metrics::BUCKET_SECONDS))
                .unwrap_or(crate::metrics::BUCKETS)
        })
        .clamp(1, crate::metrics::BUCKETS)
}

/// What the ops listener reads from the running server.
pub trait GaugeSource: Send + Sync + 'static {
    /// Time on the server's monotonic clock.
    fn now(&self) -> Duration;
    /// Point-in-time sizes.
    fn gauges(&self) -> Gauges;
    /// The shared aggregate metrics.
    fn metrics(&self) -> &Arc<Metrics>;
}

/// Serves `/healthz`, `/metrics` and the dashboard.
pub struct OpsApp<S> {
    source: Arc<S>,
    token: Option<String>,
}

impl<S: GaugeSource> OpsApp<S> {
    /// Builds the ops app; with a token, `/metrics` requires `Authorization: Bearer <token>`.
    pub fn new(source: Arc<S>, token: Option<String>) -> Self {
        Self { source, token }
    }

    fn authorized(&self, request: &Parts) -> bool {
        let Some(expected) = &self.token else {
            return true;
        };
        let presented = request
            .headers
            .get(hyper::header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("Bearer "))
            .unwrap_or_default();
        presented.as_bytes().ct_eq(expected.as_bytes()).into()
    }

    fn respond(&self, request: &Parts) -> Reply {
        if request.method != Method::GET {
            let mut reply = Reply::no_store(405);
            reply.headers.push(("allow", "GET".to_owned()));
            return reply;
        }
        match request.uri.path() {
            "/healthz" => Reply {
                status: 200,
                headers: vec![
                    ("content-type", "text/plain; charset=utf-8".to_owned()),
                    ("cache-control", "no-store".to_owned()),
                ],
                body: b"ok\n".to_vec(),
            },
            "/metrics" if !self.authorized(request) => {
                let mut reply = Reply::no_store(401);
                reply.headers.push(("www-authenticate", "Bearer".to_owned()));
                reply
            }
            "/metrics" => {
                let buckets = window_buckets(request.uri.query());
                let snapshot = self
                    .source
                    .metrics()
                    .snapshot(self.source.now(), self.source.gauges(), buckets);
                match serde_json::to_vec(&snapshot) {
                    Ok(body) => Reply {
                        status: 200,
                        headers: vec![
                            ("content-type", "application/json".to_owned()),
                            ("cache-control", "no-store".to_owned()),
                            ("x-content-type-options", "nosniff".to_owned()),
                        ],
                        body,
                    },
                    Err(_) => Reply::no_store(500),
                }
            }
            "/" => Reply {
                status: 200,
                headers: vec![
                    ("content-type", "text/html; charset=utf-8".to_owned()),
                    ("cache-control", "no-store".to_owned()),
                    ("x-content-type-options", "nosniff".to_owned()),
                    ("referrer-policy", "no-referrer".to_owned()),
                    (
                        "content-security-policy",
                        "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'".to_owned(),
                    ),
                ],
                body: DASHBOARD.as_bytes().to_vec(),
            },
            _ => Reply::no_store(404),
        }
    }
}

impl<S: GaugeSource> Handler for OpsApp<S> {
    fn handle(
        &self,
        request: &Parts,
        _peer: SocketAddr,
    ) -> impl std::future::Future<Output = Reply> + Send {
        std::future::ready(self.respond(request))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use hyper::Request;
    use hyper::http::request::Parts;

    use super::{GaugeSource, OpsApp};
    use crate::metrics::{Gauges, Metrics};

    struct Source(Arc<Metrics>);

    impl GaugeSource for Source {
        fn now(&self) -> Duration {
            Duration::from_secs(100)
        }

        fn gauges(&self) -> Gauges {
            Gauges {
                cache_entries: 3,
                ..Gauges::default()
            }
        }

        fn metrics(&self) -> &Arc<Metrics> {
            &self.0
        }
    }

    fn app(token: Option<&str>) -> OpsApp<Source> {
        OpsApp::new(
            Arc::new(Source(Arc::new(Metrics::new()))),
            token.map(str::to_owned),
        )
    }

    fn parts(method: &str, path: &str, auth: Option<&str>) -> Parts {
        let mut builder = Request::builder().method(method).uri(path);
        if let Some(auth) = auth {
            builder = builder.header("authorization", auth);
        }
        builder.body(()).expect("synthetic request").into_parts().0
    }

    #[test]
    fn health_and_the_static_dashboard_need_no_token() {
        let app = app(Some("0123456789abcdef-secret"));
        assert_eq!(app.respond(&parts("GET", "/healthz", None)).status, 200);
        let page = app.respond(&parts("GET", "/", None));
        assert_eq!(page.status, 200);
        assert!(
            page.header("content-security-policy")
                .is_some_and(|policy| policy.contains("default-src 'none'"))
        );
        assert_eq!(page.header("cache-control"), Some("no-store"));
        assert!(String::from_utf8_lossy(&page.body).contains("<title>"));
    }

    #[test]
    fn metrics_require_the_bearer_token_when_one_is_set() {
        let app = app(Some("0123456789abcdef-secret"));
        for auth in [
            None,
            Some("Bearer wrong"),
            Some("0123456789abcdef-secret"),
            Some("Bearer 0123456789abcdef-secre"),
            Some("bearer 0123456789abcdef-secret"),
        ] {
            let reply = app.respond(&parts("GET", "/metrics", auth));
            assert_eq!(reply.status, 401, "{auth:?}");
            assert_eq!(reply.header("www-authenticate"), Some("Bearer"));
        }
        let ok = app.respond(&parts(
            "GET",
            "/metrics",
            Some("Bearer 0123456789abcdef-secret"),
        ));
        assert_eq!(ok.status, 200);
        let view: serde_json::Value = serde_json::from_slice(&ok.body).expect("json");
        assert_eq!(view["gauges"]["cache_entries"], 3);
        assert_eq!(view["build"]["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(view["build"]["commit"], env!("GLYPHS_BUILD_COMMIT"));
        assert_eq!(view["uptime_seconds"], 100);
    }

    #[test]
    fn the_window_parameter_limits_the_history_returned() {
        assert_eq!(super::window_buckets(None), crate::metrics::BUCKETS);
        assert_eq!(super::window_buckets(Some("window=3600")), 12);
        assert_eq!(super::window_buckets(Some("x=1&window=301")), 2);
        assert_eq!(super::window_buckets(Some("window=0")), 1);
        assert_eq!(
            super::window_buckets(Some("window=99999999999")),
            crate::metrics::BUCKETS
        );
        assert_eq!(
            super::window_buckets(Some("window=abc")),
            crate::metrics::BUCKETS
        );
        let app = app(None);
        let reply = app.respond(&parts("GET", "/metrics?window=600", None));
        let view: serde_json::Value = serde_json::from_slice(&reply.body).expect("json");
        assert!(
            view["series"]["rows"]
                .as_array()
                .is_some_and(|rows| rows.len() <= 2)
        );
    }

    #[test]
    fn without_a_token_metrics_are_open_on_the_loopback_listener() {
        let app = app(None);
        assert_eq!(app.respond(&parts("GET", "/metrics", None)).status, 200);
    }

    #[test]
    fn other_methods_and_paths_are_refused() {
        let app = app(None);
        assert_eq!(app.respond(&parts("POST", "/metrics", None)).status, 405);
        assert_eq!(app.respond(&parts("GET", "/admin", None)).status, 404);
        assert_eq!(
            app.respond(&parts("GET", "/v1/brand.com", None)).status,
            404
        );
    }
}
