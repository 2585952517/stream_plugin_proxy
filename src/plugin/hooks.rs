use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum HookType {
    EarlyRequestFilter = 0,
    RequestFilter,
    RequestBodyFilter,
    UpstreamRequestFilter,
    ProxyUpstreamFilter,
    UpstreamResponseFilter,
    UpstreamResponseBodyFilter,
    ResponseFilter,
    ResponseBodyFilter,
    ResponseTrailerFilter,
    Logging,
}

impl HookType {
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "early_request_filter" => Some(HookType::EarlyRequestFilter),
            "request_filter" => Some(HookType::RequestFilter),
            "request_body_filter" => Some(HookType::RequestBodyFilter),
            "upstream_request_filter" => Some(HookType::UpstreamRequestFilter),
            "proxy_upstream_filter" => Some(HookType::ProxyUpstreamFilter),
            "upstream_response_filter" => Some(HookType::UpstreamResponseFilter),
            "upstream_response_body_filter" => Some(HookType::UpstreamResponseBodyFilter),
            "response_filter" => Some(HookType::ResponseFilter),
            "response_body_filter" => Some(HookType::ResponseBodyFilter),
            "response_trailer_filter" => Some(HookType::ResponseTrailerFilter),
            "logging" => Some(HookType::Logging),
            _ => None,
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            HookType::EarlyRequestFilter => "early_request_filter",
            HookType::RequestFilter => "request_filter",
            HookType::RequestBodyFilter => "request_body_filter",
            HookType::UpstreamRequestFilter => "upstream_request_filter",
            HookType::ProxyUpstreamFilter => "proxy_upstream_filter",
            HookType::UpstreamResponseFilter => "upstream_response_filter",
            HookType::UpstreamResponseBodyFilter => "upstream_response_body_filter",
            HookType::ResponseFilter => "response_filter",
            HookType::ResponseBodyFilter => "response_body_filter",
            HookType::ResponseTrailerFilter => "response_trailer_filter",
            HookType::Logging => "logging",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookResult {
    Continue,
    Skip,
}

impl HookResult {
    pub fn from_i32(val: i32) -> Self {
        match val {
            0 => HookResult::Continue,
            _ => HookResult::Skip,
        }
    }
}
